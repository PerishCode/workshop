import Foundation
import Observation

@Observable @MainActor
public final class WorkshopContainer {
    public let client: DaemonClient
    public let navigation: NavigationStore
    public let sidebar: SidebarStore
    public let session: SessionStreamStore
    public let channels: ChannelsStore
    public let telemetry: TelemetryStore
    public let dockbar: DockbarStore
    public let eventStream: EventStream
    public let guiBridge: GuiBridgeClient
    public let payloadEngine: PayloadEngine
    public let markdownEngine: MarkdownEngine
    public let anchors: AnchorRegistry

    public var connectionState = "Disconnected"
    public var lastError: String?
    public private(set) var cursor = EventCursor()

    public var eventCursor: Int64 { cursor.seq }

    private var streamTask: Task<Void, Never>?

    public init(
        client: DaemonClient = DaemonClient(),
        anchors: AnchorRegistry = .shared,
        guiBridgeHost: GuiBridgeHost = GuiBridgeHost(),
        payloadEngine: PayloadEngine = PayloadEngine(),
        markdownEngine: MarkdownEngine = MarkdownEngine()
    ) {
        self.client = client
        self.anchors = anchors
        self.payloadEngine = payloadEngine
        self.markdownEngine = markdownEngine
        self.navigation = NavigationStore()
        self.sidebar = SidebarStore(client: client)
        self.session = SessionStreamStore(client: client, payloadEngine: payloadEngine)
        self.channels = ChannelsStore(client: client)
        self.telemetry = TelemetryStore(client: client)
        self.dockbar = DockbarStore(client: client)
        self.eventStream = EventStream(endpoint: client.endpoint)
        self.guiBridge = GuiBridgeClient(endpoint: client.endpoint, anchors: anchors, host: guiBridgeHost)
        wireCallbacks()
    }

    public func start() async {
        guiBridge.start()
        await refresh()
        streamTask?.cancel()
        setConnectionState("Connected")
        let stream = EventStream(endpoint: client.endpoint, initialSeq: cursor.seq, bootId: cursor.bootId)
        streamTask = Task { [weak self] in
            guard let self else { return }
            for await event in stream.decodedStream(bootstrapFrom: client) {
                guard !Task.isCancelled else { return }
                apply(decoded: event)
            }
        }
    }

    public func stop() {
        streamTask?.cancel()
        streamTask = nil
        guiBridge.stop()
        session.stop()
        setConnectionState("Disconnected")
    }

    public func reconnect() async {
        stop()
        await start()
    }

    public func refresh() async {
        if let health = try? await client.health() {
            syncCursor(from: health)
        }
        await sidebar.loadGroups()
        await dockbar.loadInteractions()
        if let id = sidebar.selectedGroupId {
            await session.loadGroupAwait(id)
        }
        lastError = sidebar.lastError ?? dockbar.lastError ?? session.lastError
        if lastError != nil {
            setConnectionState("Error")
        }
    }

    public func syncCursor(from health: DaemonHealth) {
        cursor.apply(health: health)
    }

    public func apply(event: EventEnvelope) {
        guard event.seq > cursor.seq else { return }
        let decoded = EventCodec.decodePayload(event)
        apply(decoded: decoded, immediate: true)
    }

    public func apply(decoded: DecodedEvent, immediate: Bool = false) {
        let seq = decoded.seq
        guard seq > cursor.seq else { return }
        cursor.seq = seq
        switch decoded {
        case .post(_, let groupId, let post):
            if !session.applyPost(groupId: groupId, post: post), let groupId {
                sidebar.incrementUnread(for: groupId)
            }
        case .turnDelta(_, let groupId, let leaseId, let delta):
            session.applyTurnDelta(groupId: groupId, leaseId: leaseId, delta: delta, immediate: immediate)
        case .turnChanged(_, let leaseId, let state):
            session.applyTurnChanged(leaseId: leaseId, state: state)
        case .interaction(_, let interaction):
            dockbar.applyInteraction(interaction)
        case .group(_, let group):
            sidebar.applyGroup(group)
            session.applyGroupUpdate(group)
        case .channel(_, let channel):
            channels.replaceChannel(channel)
        case .ignored:
            break
        }
    }

    private func wireCallbacks() {
        session.groupLookup = { [weak self] id in
            self?.sidebar.group(id: id)
        }
        sidebar.onSelectGroup = { [weak self] id in
            guard let self else { return }
            if navigation.mode != .groups { navigation.mode = .groups }
            navigation.activeRoute = .group(id)
            session.loadGroup(id)
        }
        navigation.onOpenGroup = { [weak self] groupId, agentId in
            guard let self else { return }
            sidebar.clearUnread(for: groupId)
            sidebar.selectedGroupId = groupId
            session.focusSession(groupId: groupId, agentId: agentId)
        }
        navigation.onOpenChannel = { [weak self] channelId in
            guard let self else { return }
            Task { [weak self] in
                await self?.openChannel(channelId)
            }
        }
        navigation.onOpenTelemetry = { [weak self] in
            guard let self else { return }
            Task { [weak self] in
                await self?.telemetry.loadIfNeeded()
            }
        }
        dockbar.onJump = { [weak self] target in
            guard let self else { return }
            navigation.mode = .groups
            navigation.activeRoute = .group(target.groupId, agentId: target.agentId)
            sidebar.clearUnread(for: target.groupId)
            sidebar.selectedGroupId = target.groupId
            session.focusSession(groupId: target.groupId, agentId: target.agentId)
        }
        channels.onOpenDispatchGroup = { [weak self] groupId in
            guard let self else { return }
            navigation.mode = .groups
            navigation.activeRoute = .group(groupId)
            sidebar.clearUnread(for: groupId)
            sidebar.selectedGroupId = groupId
            session.focusSession(groupId: groupId, agentId: nil)
        }
        guiBridge.configure(container: self, anchors: anchors)
    }

    private func openChannel(_ channelId: String?) async {
        if channels.channels.isEmpty { await channels.loadChannels() }
        if let channelId { await channels.selectChannel(channelId) }
    }

    private func setConnectionState(_ next: String) {
        if connectionState != next { connectionState = next }
    }
}
