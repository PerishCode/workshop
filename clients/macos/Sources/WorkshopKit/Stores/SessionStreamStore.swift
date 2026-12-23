import Foundation
import Observation

@Observable @MainActor
public final class SessionStreamStore {
    public var activeGroupId: String?
    public var activeGroup: GroupRecord?
    public var agents: [AgentRecord] = []
    public var selectedAgentId: String?
    public var posts: [PostRecord] = []
    public var tasks: [TaskRecord] = []
    public var liveTurns: [String: String] = [:]
    public var composerMode = "board"
    public var composerFocusToken = 0
    public var isLoadingDetail = false
    public var lastError: String?
    public var groupTasks: [TaskRecord] = []

    public var groupLookup: ((String) -> GroupRecord?)?

    public var streamingAgentCount: Int {
        agents.filter { !$0.isRetired && ($0.turnState == "streaming" || $0.turnState == "started") }.count
    }

    public var visibleAgents: [AgentRecord] {
        let combined = groupTasks + tasks
        var result = AgentVisibility.visibleAgents(agents, leaderId: activeGroup?.leaderAgentId, tasks: combined)
        if let selectedAgentId, let selected = agents.first(where: { $0.id == selectedAgentId }),
            !result.contains(selected)
        {
            result.append(selected)
        }
        return result
    }

    private let client: DaemonClient
    private let payloadEngine: PayloadEngine
    private var fetchTask: Task<Void, Never>?
    private var turnFlushTask: Task<Void, Never>?
    private var deltaBuffer: [String: String] = [:]
    private var requestToken = 0

    private static let maxLiveChars = 16_384
    private static let maxLiveLeases = 16
    private static let maxCachedPosts = 200
    private static let terminalTurnStates: Set<String> = ["completed", "failed", "cancelled", "stopped", "done"]

    public init(client: DaemonClient, payloadEngine: PayloadEngine = PayloadEngine()) {
        self.client = client
        self.payloadEngine = payloadEngine
    }

    public func loadGroup(_ id: String) {
        let token = prepareSwitch(id)
        fetchTask = Task { [weak self] in
            await self?.fetchDetail(id: id, token: token)
        }
    }

    public func loadGroupAwait(_ id: String) async {
        let token = prepareSwitch(id)
        await fetchDetail(id: id, token: token)
    }

    public func cancelPendingLoad() {
        fetchTask?.cancel()
        fetchTask = nil
    }

    public func stop() {
        fetchTask?.cancel()
        fetchTask = nil
        turnFlushTask?.cancel()
        turnFlushTask = nil
        deltaBuffer.removeAll()
        isLoadingDetail = false
    }

    public func selectAgent(_ id: String?) {
        if selectedAgentId != id { selectedAgentId = id }
    }

    public func focusSession(groupId: String, agentId: String?) {
        loadGroup(groupId)
        if let agentId {
            selectedAgentId = agentId
            composerMode = "agent"
        }
        composerFocusToken += 1
    }

    public func sendPost(_ text: String, wake: Bool = false) async {
        guard let groupId = activeGroupId else { return }
        do {
            let post = try await client.postBoard(groupId: groupId, body: text, wake: wake)
            _ = applyPost(groupId: groupId, post: post)
            if lastError != nil { lastError = nil }
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func sendAgentPrompt(_ text: String, steer: Bool = false) async {
        guard let groupId = activeGroupId, let agentId = selectedAgentId else { return }
        do {
            try await client.promptAgent(groupId: groupId, agentId: agentId, text: text, steer: steer)
            if lastError != nil { lastError = nil }
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func applyPost(groupId: String?, post: PostRecord) -> Bool {
        guard let groupId else { return true }
        guard activeGroupId == groupId else { return false }
        guard !posts.contains(where: { $0.id == post.id }) else { return true }
        posts.append(post)
        if posts.count > Self.maxCachedPosts {
            posts.removeFirst(posts.count - Self.maxCachedPosts)
        }
        return true
    }

    public func applyTurnDelta(groupId: String?, leaseId: String, delta: String, immediate: Bool = false) {
        if let groupId, let activeGroupId, groupId != activeGroupId { return }
        if immediate {
            appendTurn(leaseId: leaseId, delta: delta, into: &liveTurns)
            return
        }
        appendTurn(leaseId: leaseId, delta: delta, into: &deltaBuffer)
        guard turnFlushTask == nil else { return }
        turnFlushTask = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(100))
            self?.flushTurnDeltas()
        }
    }

    public func applyTurnChanged(leaseId: String?, state: String?) {
        guard let leaseId, let state, Self.terminalTurnStates.contains(state) else { return }
        deltaBuffer.removeValue(forKey: leaseId)
        if liveTurns[leaseId] != nil { liveTurns.removeValue(forKey: leaseId) }
    }

    public func applyGroupUpdate(_ group: GroupRecord) {
        if activeGroupId == group.id {
            activeGroup = group
        }
    }

    private func prepareSwitch(_ id: String) -> Int {
        fetchTask?.cancel()
        fetchTask = nil
        requestToken += 1
        let changed = activeGroupId != id
        if changed {
            activeGroupId = id
            selectedAgentId = nil
            liveTurns.removeAll()
            deltaBuffer.removeAll()
            agents = []
            posts = []
            tasks = []
            groupTasks = []
        }
        if changed || activeGroup?.id != id {
            activeGroup = groupLookup?(id) ?? GroupRecord(id: id, title: id)
        }
        if !isLoadingDetail { isLoadingDetail = true }
        return requestToken
    }

    private func fetchDetail(id: String, token: Int) async {
        do {
            let data = try await client.groupDetailData(id: id, full: false)
            guard !Task.isCancelled, token == requestToken else { return }
            let detail = try await payloadEngine.decodeGroupDetail(from: data)
            guard !Task.isCancelled, token == requestToken else { return }
            activeGroup = detail.group
            let preserved = selectedAgentId.flatMap { id in
                agents.first { $0.id == id && $0.isRetired }
            }
            var nextAgents = detail.agents
            if let preserved, !nextAgents.contains(where: { $0.id == preserved.id }) {
                nextAgents.append(preserved)
            }
            agents = nextAgents
            posts = detail.posts
            tasks = detail.turns
            groupTasks = detail.tasks
            if lastError != nil { lastError = nil }
        } catch {
            if error is CancellationError || (error as? URLError)?.code == .cancelled { return }
            guard token == requestToken else { return }
            lastError = error.localizedDescription
        }
        if token == requestToken && isLoadingDetail { isLoadingDetail = false }
    }

    private func flushTurnDeltas() {
        turnFlushTask = nil
        guard !deltaBuffer.isEmpty else { return }
        var next = liveTurns
        for (leaseId, delta) in deltaBuffer {
            appendTurn(leaseId: leaseId, delta: delta, into: &next)
        }
        deltaBuffer.removeAll(keepingCapacity: true)
        if next != liveTurns { liveTurns = next }
    }

    private func appendTurn(leaseId: String, delta: String, into map: inout [String: String]) {
        if map[leaseId] == nil && map.count >= Self.maxLiveLeases, let oldest = map.keys.sorted().first {
            map.removeValue(forKey: oldest)
        }
        var combined = (map[leaseId] ?? "") + delta
        if combined.count > Self.maxLiveChars {
            combined = String(combined.suffix(Self.maxLiveChars))
        }
        map[leaseId] = combined
    }
}
