import Combine
import Foundation

@MainActor
public final class WorkbenchStore: ObservableObject {
    @Published public var groups: [GroupSummary] = []
    @Published public var selectedGroupId: String?
    @Published public var selectedAgentId: String?
    @Published public var detail: GroupDetail?
    @Published public var groupLoading = false
    @Published public var interactions: [InteractionRecord] = []
    @Published public var liveTurns: [String: String] = [:]
    @Published public var connectionState = "Disconnected"
    @Published public var unread: [String: Int] = [:]
    @Published public var lastError: String?
    @Published public var feedbackStatus: String?
    @Published public var activeFeedbackAnchor: FeedbackAnchor?
    @Published public var composerMode = "board"
    @Published public var composerFocusToken = 0
    @Published public var activeMaterial: MaterialRecord?
    @Published public var materialLoading = false
    @Published public var materialError: String?
    @Published public var showingMaterial = false
    @Published public var workspaceMode: WorkspaceMode = .groups
    @Published public var channels: [ChannelRecord] = []
    @Published public var selectedChannelId: String?
    @Published public var channelThreads: [ChannelThreadSummary] = []
    @Published public var selectedThreadKey: String?
    @Published public var channelFilter: ChannelThreadFilter = .all
    @Published public var threadsNextCursor: String?
    @Published public var threadsHasMore = false
    @Published public var loadingThreads = false
    @Published public var channelTimelineItems: [ChannelTimelineItem] = []
    @Published public var channelSecurityEvents: [ChannelSecurityEvent] = []
    @Published public var channelDispatches: [ChannelDispatchLink] = []
    @Published public var timelineNextCursor: String?
    @Published public var timelineHasMore = false
    @Published public var loadingTimeline = false
    @Published public var channelViewMode: ChannelViewMode = .rendered
    @Published public var showEphemeralStatus = false
    @Published public var itemViewOverrides: [String: ChannelViewMode] = [:]
    @Published public var expandedFoldIds: Set<String> = []
    @Published public var selectedChannelItemId: String?
    @Published public var channelRules: [ChannelRule] = []
    @Published public var mutedChatIds: Set<String> = []
    let client: DaemonClient
    private var streamTask: Task<Void, Never>?
    private var groupDetailTask: Task<Void, Never>?
    private var turnFlushTask: Task<Void, Never>?
    private var deltaBuffer: [String: String] = [:]
    private var groupRequestToken = 0
    private var bootId: String?
    private var lastSeq: Int64 = 0
    public var eventCursor: Int64 { lastSeq }
    private static let maxLiveChars = 16_384
    private static let maxLiveLeases = 16
    private static let maxCachedPosts = 200
    private static let terminalTurnStates: Set<String> = ["completed", "failed", "cancelled", "stopped", "done"]

    public init(client: DaemonClient = DaemonClient()) {
        self.client = client
    }

    public func start() async {
        await refresh()
        streamTask?.cancel()
        setConnectionState("Connected")
        let startSeq = lastSeq
        streamTask = Task { [weak self] in
            guard let self else { return }
            for await event in EventStream(endpoint: client.endpoint, initialSeq: startSeq).decodedStream() {
                guard !Task.isCancelled else { return }
                apply(decoded: event)
            }
        }
    }

    public func syncCursor(from health: DaemonHealth) {
        let nextSeq = max(0, health.eventSeq ?? 0)
        let rebooted = bootId != nil && health.bootId != nil && bootId != health.bootId
        if let id = health.bootId { bootId = id }
        if rebooted && nextSeq < lastSeq {
            lastSeq = nextSeq
        } else {
            lastSeq = max(lastSeq, nextSeq)
        }
    }

    public var streamingAgentCount: Int {
        detail?.agents.filter { !$0.isRetired && ($0.turnState == "streaming" || $0.turnState == "started") }.count ?? 0
    }

    public func stop() {
        streamTask?.cancel()
        streamTask = nil
        groupDetailTask?.cancel()
        groupDetailTask = nil
        turnFlushTask?.cancel()
        turnFlushTask = nil
        deltaBuffer.removeAll()
        groupLoading = false
        setConnectionState("Disconnected")
    }

    public func refresh() async {
        do {
            if let health = try? await client.health() { syncCursor(from: health) }
            let nextGroups = try await client.listGroups()
            if groups != nextGroups { groups = nextGroups }
            if selectedGroupId == nil, let first = groups.first?.id {
                selectedGroupId = first
            }
            let nextInteractions = try await client.listInteractions().filter(\.isPending)
            if interactions.map(\.id) != nextInteractions.map(\.id)
                || interactions.map(\.status) != nextInteractions.map(\.status)
            {
                interactions = nextInteractions
            }
            if let id = selectedGroupId {
                let token = beginGroupRequest()
                await loadGroupDetail(id: id, token: token)
            }
            if lastError != nil { lastError = nil }
        } catch {
            if error is CancellationError || (error as? URLError)?.code == .cancelled { return }
            lastError = error.localizedDescription
            setConnectionState("Error")
        }
    }

    public func activateGroup(_ id: String) {
        let token = prepareGroupSwitch(id)
        groupDetailTask = Task { [weak self] in
            await self?.loadGroupDetail(id: id, token: token)
        }
    }

    public func selectGroup(_ id: String) async {
        let token = prepareGroupSwitch(id)
        await loadGroupDetail(id: id, token: token)
    }

    public func select(_ id: String) {
        activateGroup(id)
    }

    public func resolve(_ interaction: InteractionRecord) {
        Task { await resolveInteraction(interaction, payload: [:]) }
    }

    public func selectAgent(_ id: String) {
        if selectedAgentId != id { selectedAgentId = id }
    }

    public func sendBoardPost(_ body: String, wake: Bool = false) async {
        guard let groupId = selectedGroupId else { return }
        do {
            _ = try await client.postBoard(groupId: groupId, body: body, wake: wake)
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func sendAgentPrompt(_ text: String, steer: Bool = false) async {
        guard let groupId = selectedGroupId, let agentId = selectedAgentId else { return }
        do {
            try await client.promptAgent(groupId: groupId, agentId: agentId, text: text, steer: steer)
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func resolveInteraction(_ interaction: InteractionRecord, payload: [String: JSONValue], note: String? = nil)
        async
    {
        interactions.removeAll { $0.id == interaction.id }
        do {
            _ = try await client.resolveInteraction(id: interaction.id, payload: payload, note: note)
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func deferInteraction(_ interaction: InteractionRecord, note: String? = nil) async {
        do {
            let result = try await client.deferInteraction(id: interaction.id, note: note)
            interactions.removeAll { $0.id == interaction.id }
            await selectGroup(result.jumpTarget.groupId)
            selectedAgentId = result.jumpTarget.agentId
            composerMode = "agent"
            composerFocusToken += 1
            lastError = nil
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func openMaterial(id: String, interactionId: String) async {
        showingMaterial = true
        materialLoading = true
        materialError = nil
        activeMaterial = nil
        do {
            activeMaterial = try await client.fetchMaterial(id: id, interactionId: interactionId)
        } catch {
            materialError = error.localizedDescription
        }
        materialLoading = false
    }

    public func closeMaterial() {
        showingMaterial = false
        activeMaterial = nil
        materialError = nil
        materialLoading = false
    }

    public func sendFeedback(anchor: FeedbackAnchor, comment: String, targetAgentId: String? = nil) async {
        do {
            _ = try await client.sendFeedback(anchor: anchor, comment: comment, targetAgentId: targetAgentId)
            feedbackStatus = "Sent"
        } catch {
            feedbackStatus = error.localizedDescription
        }
    }

    public func reconnect() async {
        stop()
        await start()
    }

    public func apply(event: EventEnvelope) {
        guard event.seq > lastSeq else { return }
        let decoded = EventCodec.decodePayload(event)
        apply(decoded: decoded, immediate: true)
    }

    public func apply(decoded: DecodedEvent, immediate: Bool = false) {
        let seq = eventSeq(decoded)
        guard seq > lastSeq else { return }
        lastSeq = seq
        switch decoded {
        case .post(_, let groupId, let post):
            applyPost(groupId: groupId, post: post)
        case .turnDelta(_, let groupId, let leaseId, let delta):
            applyTurnDelta(groupId: groupId, leaseId: leaseId, delta: delta, immediate: immediate)
        case .turnChanged(_, let leaseId, let state):
            applyTurnChanged(leaseId: leaseId, state: state)
        case .interaction(_, let interaction):
            applyInteraction(interaction)
        case .group(_, let group):
            applyGroup(group)
        case .channel(_, let channel):
            replaceChannel(channel)
        case .ignored:
            break
        }
    }

    private func beginGroupRequest() -> Int {
        groupDetailTask?.cancel()
        groupDetailTask = nil
        groupRequestToken += 1
        return groupRequestToken
    }

    private func prepareGroupSwitch(_ id: String) -> Int {
        let token = beginGroupRequest()
        if workspaceMode != .groups { workspaceMode = .groups }
        if unread[id, default: 0] != 0 { unread[id] = 0 }
        let changedGroup = selectedGroupId != id
        if changedGroup {
            selectedGroupId = id
            selectedAgentId = nil
            liveTurns.removeAll()
            deltaBuffer.removeAll()
        }
        if changedGroup || detail?.group.id != id {
            let summary = groups.first { $0.id == id } ?? GroupSummary(id: id, title: id)
            detail = GroupDetail(group: summary)
        }
        if !groupLoading { groupLoading = true }
        return token
    }

    private func loadGroupDetail(id: String, token: Int) async {
        do {
            let loaded = try await client.groupDetail(id: id)
            guard !Task.isCancelled, token == groupRequestToken else { return }
            if detail != loaded { detail = loaded }
            if lastError != nil { lastError = nil }
        } catch {
            if error is CancellationError || (error as? URLError)?.code == .cancelled { return }
            guard token == groupRequestToken else { return }
            lastError = error.localizedDescription
        }
        if token == groupRequestToken && groupLoading { groupLoading = false }
    }

    private func applyPost(groupId: String?, post: BoardPost) {
        guard let groupId else { return }
        if detail?.group.id == groupId {
            guard detail?.posts.contains(where: { $0.id == post.id }) != true else { return }
            detail?.posts.append(post)
            if let count = detail?.posts.count, count > Self.maxCachedPosts {
                detail?.posts.removeFirst(count - Self.maxCachedPosts)
            }
        } else {
            unread[groupId, default: 0] += 1
        }
    }

    private func applyTurnDelta(groupId: String?, leaseId: String, delta: String, immediate: Bool) {
        if let groupId, let selectedGroupId, groupId != selectedGroupId { return }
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

    private func applyTurnChanged(leaseId: String?, state: String?) {
        guard let leaseId, let state, Self.terminalTurnStates.contains(state) else { return }
        deltaBuffer.removeValue(forKey: leaseId)
        if liveTurns[leaseId] != nil { liveTurns.removeValue(forKey: leaseId) }
    }

    private func applyInteraction(_ interaction: InteractionRecord) {
        guard let index = interactions.firstIndex(where: { $0.id == interaction.id }) else {
            if interaction.isPending { interactions.append(interaction) }
            return
        }
        if !interaction.isPending {
            interactions.remove(at: index)
            return
        }
        if interactions[index].status != interaction.status || interactions[index].title != interaction.title {
            interactions[index] = interaction
        }
    }

    private func applyGroup(_ group: GroupSummary) {
        if let index = groups.firstIndex(where: { $0.id == group.id }) {
            if groups[index] != group { groups[index] = group }
        } else {
            groups.append(group)
        }
    }

    private func setConnectionState(_ next: String) {
        if connectionState != next { connectionState = next }
    }

    private func eventSeq(_ event: DecodedEvent) -> Int64 {
        switch event {
        case .post(let seq, _, _), .turnDelta(let seq, _, _, _), .turnChanged(let seq, _, _),
            .interaction(let seq, _), .group(let seq, _), .channel(let seq, _), .ignored(let seq):
            return seq
        }
    }
}
