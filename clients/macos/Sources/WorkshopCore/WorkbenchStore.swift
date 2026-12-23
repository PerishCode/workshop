import Combine
import Foundation

@MainActor
public final class WorkbenchStore: ObservableObject {
    @Published public var groups: [GroupSummary] = []
    @Published public var selectedGroupId: String?
    @Published public var selectedAgentId: String?
    @Published public var detail: GroupDetail?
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
    private var lastSeq: Int64 = 0

    public init(client: DaemonClient = DaemonClient()) {
        self.client = client
    }

    public func start() async {
        await refresh()
        streamTask?.cancel()
        connectionState = "Connected"
        streamTask = Task { [weak self] in
            guard let self else { return }
            for await event in EventStream(endpoint: client.endpoint) {
                guard !Task.isCancelled else { return }
                apply(event: event)
            }
        }
    }

    public var streamingAgentCount: Int {
        detail?.agents.filter { !$0.isRetired && ($0.turnState == "streaming" || $0.turnState == "started") }.count ?? 0
    }

    public func stop() {
        streamTask?.cancel()
        streamTask = nil
        connectionState = "Disconnected"
    }

    public func refresh() async {
        do {
            groups = try await client.listGroups()
            if selectedGroupId == nil {
                selectedGroupId = groups.first?.id
            }
            interactions = try await client.listInteractions().filter(\.isPending)
            if let selectedGroupId {
                detail = try await client.groupDetail(id: selectedGroupId)
            }
            lastError = nil
        } catch {
            lastError = error.localizedDescription
            connectionState = "Error"
        }
    }

    public func selectGroup(_ id: String) async {
        selectedGroupId = id
        unread[id] = 0
        do {
            detail = try await client.groupDetail(id: id)
        } catch {
            lastError = error.localizedDescription
        }
    }

    public func select(_ id: String) {
        Task { await selectGroup(id) }
    }

    public func resolve(_ interaction: InteractionRecord) {
        Task { await resolveInteraction(interaction, payload: [:]) }
    }

    public func selectAgent(_ id: String) {
        selectedAgentId = id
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
        lastSeq = event.seq
        switch event.payload.type {
        case "post_created":
            guard let post = decode(BoardPost.self, from: event.payload.data), let groupId = event.groupId else {
                return
            }
            if detail?.group.id == groupId {
                detail?.posts.append(post)
            } else {
                unread[groupId, default: 0] += 1
            }
        case "turn_delta":
            guard case .string(let id) = event.payload.data["lease_id"],
                case .string(let delta) = event.payload.data["delta"]
            else { return }
            liveTurns[id, default: ""] += delta
        case "interaction_changed":
            guard let interaction = decode(InteractionRecord.self, from: event.payload.data) else { return }
            interactions.removeAll { $0.id == interaction.id }
            if interaction.isPending {
                interactions.append(interaction)
            }
        case "group_changed":
            guard let group = decode(GroupSummary.self, from: event.payload.data) else { return }
            groups.removeAll { $0.id == group.id }
            groups.append(group)
        case "channel_changed":
            guard let channel = decode(ChannelRecord.self, from: event.payload.data) else { return }
            replaceChannel(channel)
        case "agent_changed", "turn_changed":
            break
        default:
            break
        }
    }

    private func decode<T: Decodable>(_ type: T.Type, from value: [String: JSONValue]) -> T? {
        try? JSONDecoder().decode(type, from: (try? JSONEncoder().encode(JSONValue.object(value))) ?? Data())
    }
}
