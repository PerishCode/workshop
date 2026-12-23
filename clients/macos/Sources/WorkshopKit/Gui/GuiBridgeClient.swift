import Foundation

public struct GuiBridgeHost: Sendable {
    public let windows: @MainActor () -> [GuiWindow]
    public let inspectViews: @MainActor (String?) -> GuiTreeSnapshot?
    public let captureScreenshot: @MainActor (GuiCommand) throws -> GuiScreenshot
    public let relaunch: @MainActor () -> Void

    public init(
        windows: @escaping @MainActor () -> [GuiWindow] = { [] },
        inspectViews: @escaping @MainActor (String?) -> GuiTreeSnapshot? = { _ in nil },
        captureScreenshot: @escaping @MainActor (GuiCommand) throws -> GuiScreenshot = { _ in
            throw NSError(domain: "GuiBridge", code: 7, userInfo: [NSLocalizedDescriptionKey: "window unavailable"])
        },
        relaunch: @escaping @MainActor () -> Void = {}
    ) {
        self.windows = windows
        self.inspectViews = inspectViews
        self.captureScreenshot = captureScreenshot
        self.relaunch = relaunch
    }
}

@MainActor public final class GuiBridgeClient {
    private let endpoint: DaemonEndpoint
    private let encoder: JSONEncoder = {
        let e = JSONEncoder()
        e.keyEncodingStrategy = .convertToSnakeCase
        return e
    }()
    private let decoder: JSONDecoder = {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return d
    }()
    private var session: URLSession?
    private var socket: URLSessionWebSocketTask?
    private var loop: Task<Void, Never>?
    private var heartbeat: Task<Void, Never>?
    private weak var container: WorkshopContainer?
    private var anchors: AnchorRegistry
    private var host: GuiBridgeHost
    private var started = false
    private var reconnects = 0
    private let launchedAt = Date()
    private var logs: [String] = []

    public init(
        endpoint: DaemonEndpoint = DaemonEndpoint(),
        anchors: AnchorRegistry = .shared,
        host: GuiBridgeHost = GuiBridgeHost()
    ) {
        self.endpoint = endpoint
        self.anchors = anchors
        self.host = host
    }

    public func configure(
        container: WorkshopContainer,
        anchors: AnchorRegistry = .shared,
        host: GuiBridgeHost? = nil
    ) {
        self.container = container
        self.anchors = anchors
        if let host { self.host = host }
    }

    public func start() {
        guard !started else { return }
        started = true
        loop = Task { [weak self] in await self?.connectionLoop() }
    }

    public func stop() {
        started = false
        loop?.cancel()
        heartbeat?.cancel()
        socket?.cancel()
        session?.invalidateAndCancel()
        loop = nil
        heartbeat = nil
        socket = nil
    }

    public func handle(_ command: GuiCommand) async -> GuiResponse {
        do {
            switch command.op {
            case "windows":
                return response(command, host.windows())
            case "tree":
                return response(command, tree(command))
            case "screenshot":
                return response(command, try host.captureScreenshot(command))
            case "navigate":
                return response(command, try navigate(command))
            case "act":
                return response(command, try await act(command))
            case "logs":
                return response(command, Array(logs.suffix(command.limit ?? 200)))
            case "perf":
                return response(command, await perf())
            case "relaunch":
                return response(command, ["relaunching": true])
            default:
                throw bridgeError(code: 1, message: "unsupported gui operation")
            }
        } catch {
            return GuiResponse(id: command.id, ok: false, data: nil, error: error.localizedDescription)
        }
    }

    private func connectionLoop() async {
        var delay = 0.5
        while started && !Task.isCancelled {
            connect()
            do {
                try await sendHello()
                try await receiveCommands()
                delay = 0.5
            } catch {
                log(error.localizedDescription)
                reconnects += 1
                heartbeat?.cancel()
                try? await Task.sleep(for: .seconds(delay))
                delay = min(delay * 2, 5)
            }
        }
    }

    private func connect() {
        let configuration = URLSessionConfiguration.ephemeral
        session = URLSession(
            configuration: configuration,
            delegate: DaemonTrustDelegate(caURL: endpoint.caURL),
            delegateQueue: nil
        )
        var components = URLComponents(url: endpoint.base, resolvingAgainstBaseURL: false)!
        components.scheme = endpoint.base.scheme == "https" ? "wss" : "ws"
        components.path += "/gui/stream"
        socket = session?.webSocketTask(with: components.url!)
        socket?.resume()
    }

    private func sendHello() async throws {
        let hello = GuiHello(
            type: "hello",
            sessionId: UUID().uuidString,
            platform: "macos",
            pid: Int(ProcessInfo.processInfo.processIdentifier),
            appVersion: Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "dev",
            buildSha: nil,
            capabilities: ["windows", "tree", "screenshot", "navigate", "act", "logs", "perf", "relaunch"],
            activeRoute: container?.navigation.activeRoute?.rawValue,
            windows: host.windows()
        )
        try await sendFrame(hello)
        heartbeat = Task { [weak self] in await self?.heartbeatLoop() }
    }

    private func heartbeatLoop() async {
        while !Task.isCancelled {
            try? await Task.sleep(for: .seconds(10))
            guard !Task.isCancelled else { return }
            let routeValue = container?.navigation.activeRoute.map { JSONValue.string($0.rawValue) } ?? .null
            try? await sendFrame([
                "type": JSONValue.string("update"),
                "active_route": routeValue,
                "windows": encode(host.windows()),
            ])
            try? await sendFrame(["type": "ping"])
        }
    }

    private func receiveCommands() async throws {
        while started && !Task.isCancelled {
            guard let message = try await socket?.receive() else { throw URLError(.networkConnectionLost) }
            guard case .string(let text) = message, let data = text.data(using: .utf8),
                let command = try? decoder.decode(GuiCommand.self, from: data)
            else { continue }
            let reply = await handle(command)
            try await sendFrame(reply)
            if command.op == "relaunch" {
                host.relaunch()
            }
        }
    }

    private func tree(_ command: GuiCommand) -> GuiTreeSnapshot {
        GuiTreeLint.build(
            nodes: anchors.snapshot(),
            hostRoot: host.inspectViews(command.windowId),
            anchorFilter: command.anchor,
            lintOnly: command.lintOnly == true
        )
    }

    private func navigate(_ command: GuiCommand) throws -> [String: String] {
        guard let rawRoute = command.route, let container else {
            throw bridgeError(code: 4, message: "route missing")
        }
        if let route = WorkshopRoute.parse(rawRoute) {
            container.navigation.open(route: route)
            return ["route": route.rawValue]
        }
        if let match = container.sidebar.groups.first(where: { $0.id == rawRoute || $0.title == rawRoute }) {
            let route = WorkshopRoute.group(match.id)
            container.navigation.open(route: route)
            return ["route": route.rawValue]
        }
        throw bridgeError(code: 5, message: "route not found")
    }

    private func act(_ command: GuiCommand) async throws -> [String: String] {
        guard let anchor = command.anchor, let action = command.action else {
            throw bridgeError(code: 6, message: "anchor and action required")
        }
        let ok = await anchors.invoke(id: anchor, action: action, value: command.value)
        guard ok else {
            throw bridgeError(code: 2, message: "anchor action failed")
        }
        return ["anchor": anchor, "action": action]
    }

    private func perf() async -> GuiPerfSnapshot {
        let latency = await ProcessMetrics.measureMainThreadLatencyMs()
        return GuiPerfSnapshot(
            uptimeSecs: Int(Date().timeIntervalSince(launchedAt)),
            reconnects: reconnects,
            windowCount: host.windows().count,
            anchorCount: anchors.snapshot().count,
            memoryBytes: ProcessMetrics.physFootprintBytes(),
            mainThreadLatencyMs: latency
        )
    }

    private func response<T: Encodable>(_ command: GuiCommand, _ value: T) -> GuiResponse {
        GuiResponse(id: command.id, ok: true, data: encode(value), error: nil)
    }

    private func sendFrame<T: Encodable>(_ value: T) async throws {
        guard let data = try? encoder.encode(value), let text = String(data: data, encoding: .utf8), let socket else {
            throw URLError(.notConnectedToInternet)
        }
        try await socket.send(.string(text))
    }

    private func encode<T: Encodable>(_ value: T) -> JSONValue {
        guard let data = try? encoder.encode(value), let result = try? decoder.decode(JSONValue.self, from: data) else {
            return .null
        }
        return result
    }

    private func bridgeError(code: Int, message: String) -> NSError {
        NSError(domain: "GuiBridge", code: code, userInfo: [NSLocalizedDescriptionKey: message])
    }

    private func log(_ value: String) {
        logs.append(value)
        if logs.count > 200 { logs.removeFirst(logs.count - 200) }
    }
}
