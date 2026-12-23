import Foundation

public struct AnchorBounds: Codable, Sendable, Equatable {
    public let x: Double
    public let y: Double
    public let width: Double
    public let height: Double

    public init(x: Double, y: Double, width: Double, height: Double) {
        self.x = x
        self.y = y
        self.width = width
        self.height = height
    }

    public var isFinite: Bool {
        x.isFinite && y.isFinite && width.isFinite && height.isFinite
    }

    public func isClose(to other: AnchorBounds, tolerance: Double = 0.5) -> Bool {
        abs(x - other.x) <= tolerance && abs(y - other.y) <= tolerance
            && abs(width - other.width) <= tolerance && abs(height - other.height) <= tolerance
    }
}

public typealias GuiRect = AnchorBounds

public struct GuiSource: Codable, Sendable, Equatable {
    public let file: String
    public let line: Int

    public init(file: String, line: Int) {
        self.file = file
        self.line = line
    }
}

public struct AnchorNode: Codable, Sendable, Equatable, Identifiable {
    public let id: String
    public let role: String
    public let label: String?
    public var bounds: AnchorBounds
    public let source: GuiSource?
    public let inToolbar: Bool
    public let owner: UUID?

    public init(
        id: String,
        role: String,
        label: String? = nil,
        bounds: AnchorBounds,
        source: GuiSource? = nil,
        inToolbar: Bool = false,
        owner: UUID? = nil
    ) {
        self.id = id
        self.role = role
        self.label = label
        self.bounds = bounds
        self.source = source
        self.inToolbar = inToolbar
        self.owner = owner
    }
}

public struct GuiPerfSnapshot: Codable, Sendable, Equatable {
    public let uptimeSecs: Int
    public let reconnects: Int
    public let windowCount: Int
    public let anchorCount: Int
    public let memoryBytes: UInt64
    public let mainThreadLatencyMs: Double

    public init(
        uptimeSecs: Int,
        reconnects: Int,
        windowCount: Int,
        anchorCount: Int,
        memoryBytes: UInt64,
        mainThreadLatencyMs: Double
    ) {
        self.uptimeSecs = uptimeSecs
        self.reconnects = reconnects
        self.windowCount = windowCount
        self.anchorCount = anchorCount
        self.memoryBytes = memoryBytes
        self.mainThreadLatencyMs = mainThreadLatencyMs
    }
}

public typealias GuiPerf = GuiPerfSnapshot

public struct GuiWindow: Codable, Sendable, Equatable {
    public let id: String
    public let title: String
    public let kind: String
    public let route: String?
    public let bounds: AnchorBounds
    public let scaleFactor: Double
    public let theme: String?
    public let focused: Bool
    public let visible: Bool

    public init(
        id: String,
        title: String,
        kind: String,
        route: String? = nil,
        bounds: AnchorBounds,
        scaleFactor: Double,
        theme: String? = nil,
        focused: Bool,
        visible: Bool
    ) {
        self.id = id
        self.title = title
        self.kind = kind
        self.route = route
        self.bounds = bounds
        self.scaleFactor = scaleFactor
        self.theme = theme
        self.focused = focused
        self.visible = visible
    }
}

public struct GuiTreeSnapshot: Codable, Sendable, Equatable {
    public let anchorId: String?
    public let role: String
    public let label: String?
    public let value: String?
    public let bounds: AnchorBounds
    public let visible: Bool
    public let enabled: Bool
    public let focused: Bool
    public let source: GuiSource?
    public let lint: [String]
    public let children: [GuiTreeSnapshot]

    public init(
        anchorId: String? = nil,
        role: String,
        label: String? = nil,
        value: String? = nil,
        bounds: AnchorBounds,
        visible: Bool = true,
        enabled: Bool = true,
        focused: Bool = false,
        source: GuiSource? = nil,
        lint: [String] = [],
        children: [GuiTreeSnapshot] = []
    ) {
        self.anchorId = anchorId
        self.role = role
        self.label = label
        self.value = value
        self.bounds = bounds
        self.visible = visible
        self.enabled = enabled
        self.focused = focused
        self.source = source
        self.lint = lint
        self.children = children
    }
}

public typealias GuiNode = GuiTreeSnapshot

public struct GuiHello: Codable, Sendable {
    public let type: String
    public let sessionId: String
    public let platform: String
    public let pid: Int
    public let appVersion: String
    public let buildSha: String?
    public let capabilities: [String]
    public let activeRoute: String?
    public let windows: [GuiWindow]
}

public struct GuiCommand: Codable, Sendable {
    public let id: String
    public let op: String
    public let windowId: String?
    public let anchor: String?
    public let lintOnly: Bool?
    public let route: String?
    public let theme: String?
    public let width: Int?
    public let height: Int?
    public let action: String?
    public let value: String?
    public let limit: Int?
    public let timeoutMs: Int?

    public init(
        id: String,
        op: String,
        windowId: String? = nil,
        anchor: String? = nil,
        lintOnly: Bool? = nil,
        route: String? = nil,
        theme: String? = nil,
        width: Int? = nil,
        height: Int? = nil,
        action: String? = nil,
        value: String? = nil,
        limit: Int? = nil,
        timeoutMs: Int? = nil
    ) {
        self.id = id
        self.op = op
        self.windowId = windowId
        self.anchor = anchor
        self.lintOnly = lintOnly
        self.route = route
        self.theme = theme
        self.width = width
        self.height = height
        self.action = action
        self.value = value
        self.limit = limit
        self.timeoutMs = timeoutMs
    }
}

public struct GuiResponse: Codable, Sendable {
    public let id: String
    public let ok: Bool
    public let data: JSONValue?
    public let error: String?

    public init(id: String, ok: Bool, data: JSONValue? = nil, error: String? = nil) {
        self.id = id
        self.ok = ok
        self.data = data
        self.error = error
    }
}

public struct GuiScreenshot: Codable, Sendable {
    public let pngBase64: String
    public let width: Int
    public let height: Int
    public let scaleFactor: Double
    public let lintCount: Int

    public init(pngBase64: String, width: Int, height: Int, scaleFactor: Double, lintCount: Int) {
        self.pngBase64 = pngBase64
        self.width = width
        self.height = height
        self.scaleFactor = scaleFactor
        self.lintCount = lintCount
    }
}
