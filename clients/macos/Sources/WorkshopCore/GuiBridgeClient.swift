import AppKit
import Foundation

@MainActor public final class GuiBridgeClient {
    private let endpoint: DaemonEndpoint
    private let encoder = JSONEncoder()
    private let decoder = JSONDecoder()
    private var session: URLSession?
    private var socket: URLSessionWebSocketTask?
    private var loop: Task<Void, Never>?
    private var heartbeat: Task<Void, Never>?
    private var store: WorkbenchStore?
    private var anchors: AnchorRegistry?
    private var stageFactory: (@MainActor (WorkbenchStore) -> NSView)?
    private var started = false
    private var reconnects = 0
    private let launchedAt = Date()
    private var logs: [String] = []

    public init(endpoint: DaemonEndpoint = DaemonEndpoint()) {
        self.endpoint = endpoint
        encoder.keyEncodingStrategy = .convertToSnakeCase
        decoder.keyDecodingStrategy = .convertFromSnakeCase
    }

    public func configure(
        store: WorkbenchStore, anchors: AnchorRegistry, stageFactory: @escaping @MainActor (WorkbenchStore) -> NSView
    ) {
        self.store = store
        self.anchors = anchors
        self.stageFactory = stageFactory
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
            configuration: configuration, delegate: DaemonTrustDelegate(caURL: endpoint.caURL), delegateQueue: nil)
        var components = URLComponents(url: endpoint.base, resolvingAgainstBaseURL: false)!
        components.scheme = endpoint.base.scheme == "https" ? "wss" : "ws"
        components.path += "/gui/stream"
        socket = session?.webSocketTask(with: components.url!)
        socket?.resume()
    }

    private func sendHello() async throws {
        let hello = GuiHello(
            type: "hello", sessionId: UUID().uuidString, platform: "macos",
            pid: Int(ProcessInfo.processInfo.processIdentifier),
            appVersion: Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "dev", buildSha: nil,
            capabilities: ["windows", "tree", "screenshot", "navigate", "act", "logs", "perf", "relaunch"],
            activeRoute: nil, windows: windows())
        try await send(hello)
        heartbeat = Task { [weak self] in await self?.heartbeatLoop() }
    }

    private func heartbeatLoop() async {
        while !Task.isCancelled {
            try? await Task.sleep(for: .seconds(10))
            guard !Task.isCancelled else { return }
            try? await sendFrame([
                "type": JSONValue.string("update"), "active_route": JSONValue.null, "windows": encode(windows()),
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
            let response = await execute(command)
            try await send(response)
            if command.op == "relaunch" { scheduleRelaunch() }
        }
    }

    private func execute(_ command: GuiCommand) async -> GuiResponse {
        do {
            switch command.op {
            case "windows": return response(command, windows())
            case "tree": return response(command, tree(command))
            case "screenshot": return response(command, try screenshot(command))
            case "navigate": return response(command, try navigate(command))
            case "act": return response(command, try act(command))
            case "logs": return response(command, Array(logs.suffix(command.limit ?? 200)))
            case "perf": return response(command, await perf())
            case "relaunch": return response(command, ["relaunching": true])
            default: throw unsupported()
            }
        } catch { return GuiResponse(id: command.id, ok: false, data: nil, error: error.localizedDescription) }
    }

    private func response<T: Encodable>(_ command: GuiCommand, _ value: T) -> GuiResponse {
        GuiResponse(id: command.id, ok: true, data: encode(value), error: nil)
    }

    private func unsupported() -> NSError {
        NSError(domain: "GuiBridge", code: 1, userInfo: [NSLocalizedDescriptionKey: "unsupported gui operation"])
    }

    private func send<T: Encodable>(_ value: T) async throws { try await sendFrame(value) }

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

    private func windows() -> [GuiWindow] {
        NSApp.windows.map {
            GuiWindow(
                id: String($0.windowNumber), title: $0.title, kind: "live", route: nil,
                bounds: GuiRect(x: $0.frame.minX, y: $0.frame.minY, width: $0.frame.width, height: $0.frame.height),
                scaleFactor: $0.backingScaleFactor, theme: nil, focused: $0.isMainWindow, visible: $0.isVisible)
        }
    }

    private func liveWindow(id: String?) -> NSWindow? {
        let candidates = NSApp.windows.filter { $0.isVisible && $0.contentView != nil }
        if let id, let match = candidates.first(where: { String($0.windowNumber) == id }) { return match }
        if let usable = candidates.first(where: { $0.frame.width > 100 && $0.frame.height > 100 }) { return usable }
        return NSApp.mainWindow ?? NSApp.keyWindow
    }

    private func tree(_ command: GuiCommand) -> GuiNode {
        let root = liveWindow(id: command.windowId)?.contentView
        let chrome = root?.superview?.bounds ?? root?.bounds ?? .zero
        let chromeRect = GuiRect(x: 0, y: 0, width: Double(chrome.width), height: Double(chrome.height))
        let contentRect = GuiRect(
            x: 0, y: 0, width: Double(root?.bounds.width ?? 0), height: Double(root?.bounds.height ?? 0))
        let records =
            anchors?.records.values.filter { command.anchor == nil || $0.id.hasPrefix(command.anchor!) } ?? []
        let toolbarIds = Set(records.filter(\.inToolbar).map(\.id))
        let children = records.map(makeNode) + [inspect(root, in: root?.bounds ?? .zero)]
        let result = GuiNode(
            anchorId: nil, role: "window", label: nil, value: nil, bounds: contentRect,
            visible: true, enabled: true, focused: false, source: nil, lint: [], children: children)
        let checked = lint(result, chrome: chromeRect, toolbarIds: toolbarIds)
        return command.lintOnly == true ? onlyLinted(checked) : checked
    }

    private func makeNode(_ record: AnchorRecord) -> GuiNode {
        GuiNode(
            anchorId: record.id, role: record.role, label: record.label, value: nil, bounds: record.bounds,
            visible: true, enabled: true, focused: false, source: record.source, lint: [], children: [])
    }

    private func inspect(_ view: NSView?, in bounds: NSRect) -> GuiNode {
        let frame = view?.frame ?? bounds
        return GuiNode(
            anchorId: view?.identifier?.rawValue, role: String(describing: type(of: view)),
            label: view?.accessibilityLabel(), value: nil,
            bounds: GuiRect(x: frame.minX, y: frame.minY, width: frame.width, height: frame.height),
            visible: !(view?.isHidden ?? false), enabled: true, focused: view?.window?.firstResponder === view,
            source: nil, lint: [], children: view?.subviews.map { inspect($0, in: frame) } ?? [])
    }

    private func lint(_ node: GuiNode, parent: GuiRect? = nil, chrome: GuiRect, toolbarIds: Set<String>) -> GuiNode {
        var issues = node.lint
        if node.visible && (node.bounds.width <= 0 || node.bounds.height <= 0) { issues.append("zero_size") }
        let container = node.anchorId.map { toolbarIds.contains($0) } == true ? chrome : parent
        if let container, !contains(container, node.bounds, tolerance: 2) { issues.append("clipped") }
        let siblings = node.children.filter { $0.anchorId != nil }
        issues.append(contentsOf: overlapIssues(siblings))
        let children = node.children.map { lint($0, parent: node.bounds, chrome: chrome, toolbarIds: toolbarIds) }
        return GuiNode(
            anchorId: node.anchorId, role: node.role, label: node.label, value: node.value, bounds: node.bounds,
            visible: node.visible, enabled: node.enabled, focused: node.focused, source: node.source,
            lint: Array(Set(issues)).sorted(), children: children)
    }

    private func onlyLinted(_ node: GuiNode) -> GuiNode {
        GuiNode(
            anchorId: node.anchorId, role: node.role, label: node.label, value: node.value, bounds: node.bounds,
            visible: node.visible, enabled: node.enabled, focused: node.focused, source: node.source, lint: node.lint,
            children: node.children.filter { !$0.lint.isEmpty }.map(onlyLinted))
    }

    private func contains(_ outer: GuiRect, _ inner: GuiRect, tolerance: Double) -> Bool {
        inner.x >= outer.x - tolerance && inner.y >= outer.y - tolerance
            && inner.x + inner.width <= outer.x + outer.width + tolerance
            && inner.y + inner.height <= outer.y + outer.height + tolerance
    }

    private func intersection(_ a: GuiRect, _ b: GuiRect) -> GuiRect {
        let x = max(a.x, b.x)
        let y = max(a.y, b.y)
        return GuiRect(
            x: x, y: y, width: max(0, min(a.x + a.width, b.x + b.width) - x),
            height: max(0, min(a.y + a.height, b.y + b.height) - y))
    }

    private func area(_ rect: GuiRect) -> Double { rect.width * rect.height }

    private func overlapIssues(_ nodes: [GuiNode]) -> [String] {
        nodes.enumerated().contains { first in
            nodes.dropFirst(first.offset + 1).contains { area(intersection(first.element.bounds, $0.bounds)) > 4 }
        } ? ["overlap"] : []
    }

    private func screenshot(_ command: GuiCommand) throws -> GuiScreenshot {
        let live = liveWindow(id: command.windowId)
        let offscreen =
            command.route != nil || command.theme != nil || command.width != nil || command.height != nil || live == nil
        var transient: InspectionStage?
        defer { transient?.teardown() }
        let view: NSView
        if offscreen {
            let built = buildStage(command)
            transient = built.stage
            view = built.view
        } else if let contentView = live?.contentView {
            view = contentView
        } else {
            throw NSError(domain: "GuiBridge", code: 7, userInfo: [NSLocalizedDescriptionKey: "window unavailable"])
        }
        let target =
            command.anchor.flatMap { anchors?.records[$0]?.bounds }.map {
                NSRect(x: $0.x, y: $0.y, width: $0.width, height: $0.height).intersection(view.bounds)
            } ?? view.bounds
        guard target.width > 0, target.height > 0, let rep = view.bitmapImageRepForCachingDisplay(in: target) else {
            throw NSError(domain: "GuiBridge", code: 8, userInfo: [NSLocalizedDescriptionKey: "empty capture rect"])
        }
        view.cacheDisplay(in: target, to: rep)
        let data = rep.representation(using: .png, properties: [:])?.base64EncodedString() ?? ""
        return GuiScreenshot(
            pngBase64: data, width: rep.pixelsWide, height: rep.pixelsHigh,
            scaleFactor: Double(live?.backingScaleFactor ?? 1), lintCount: tree(command).lint.count)
    }

    private func buildStage(_ command: GuiCommand) -> (stage: InspectionStage?, view: NSView) {
        let size = NSSize(width: command.width ?? 1000, height: command.height ?? 700)
        guard let store, let factory = stageFactory else {
            return (nil, NSView(frame: NSRect(origin: .zero, size: size)))
        }
        let view = factory(store)
        let stage = InspectionStage(view: view, size: size)
        if let theme = command.theme {
            let appearance = NSAppearance(named: theme == "light" ? .aqua : .darkAqua)
            view.appearance = appearance
            stage.window.appearance = appearance
        }
        view.frame = NSRect(origin: .zero, size: size)
        view.layoutSubtreeIfNeeded()
        return (stage, view)
    }

    private func navigate(_ command: GuiCommand) throws -> [String: String] {
        guard let route = command.route, let store else {
            throw NSError(domain: "GuiBridge", code: 4, userInfo: [NSLocalizedDescriptionKey: "route missing"])
        }
        let parts = route.split(separator: "/").map(String.init)
        let group =
            parts.count > 1 && parts[0] == "group"
            ? parts[1] : store.groups.first { $0.id == route || $0.title == route }?.id
        guard let group else {
            throw NSError(domain: "GuiBridge", code: 5, userInfo: [NSLocalizedDescriptionKey: "group not found"])
        }
        store.activateGroup(group)
        if parts.count > 3, parts[2] == "agent" { store.selectedAgentId = parts[3] }
        return ["route": route]
    }

    private func act(_ command: GuiCommand) throws -> [String: String] {
        guard let anchor = command.anchor, let action = command.action, let registry = anchors else {
            throw NSError(
                domain: "GuiBridge", code: 6, userInfo: [NSLocalizedDescriptionKey: "anchor and action required"])
        }
        try registry.invoke(id: anchor, action: action, value: command.value)
        return ["anchor": anchor, "action": action]
    }

    private func perf() async -> GuiPerf {
        let latency = await ProcessMetrics.measureMainThreadLatencyMs()
        return GuiPerf(
            uptimeSecs: Int(Date().timeIntervalSince(launchedAt)),
            reconnects: reconnects,
            windowCount: NSApp.windows.count,
            anchorCount: anchors?.records.count ?? 0,
            memoryBytes: ProcessMetrics.physicalFootprintBytes(),
            mainThreadLatencyMs: latency)
    }

    private func log(_ value: String) {
        logs.append(value)
        if logs.count > 200 { logs.removeFirst(logs.count - 200) }
    }

    private func scheduleRelaunch() {
        Task {
            try? await Task.sleep(for: .milliseconds(150))
            let path =
                Bundle.main.bundlePath.hasSuffix(".app")
                ? Bundle.main.bundlePath
                : FileManager.default.homeDirectoryForCurrentUser.appending(path: "Applications/Workshop.app").path
            let process = Process()
            process.executableURL = URL(fileURLWithPath: "/usr/bin/open")
            process.arguments = ["-n", path]
            try? process.run()
            NSApp.terminate(nil)
        }
    }
}
