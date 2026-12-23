import Foundation

public struct GuiRect: Codable, Sendable {
    public let x: Double
    public let y: Double
    public let width: Double
    public let height: Double
}
public struct GuiSource: Codable, Sendable {
    public let file: String
    public let line: Int
}
public struct GuiWindow: Codable, Sendable {
    public let id: String
    public let title: String
    public let kind: String
    public let route: String?
    public let bounds: GuiRect
    public let scaleFactor: Double
    public let theme: String?
    public let focused: Bool
    public let visible: Bool
}
public struct GuiNode: Codable, Sendable {
    public let anchorId: String?
    public let role: String
    public let label: String?
    public let value: String?
    public let bounds: GuiRect
    public let visible: Bool
    public let enabled: Bool
    public let focused: Bool
    public let source: GuiSource?
    public let lint: [String]
    public let children: [GuiNode]
}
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
}
public struct GuiResponse: Codable, Sendable {
    public let id: String
    public let ok: Bool
    public let data: JSONValue?
    public let error: String?
}
public struct GuiScreenshot: Codable, Sendable {
    public let pngBase64: String
    public let width: Int
    public let height: Int
    public let scaleFactor: Double
    public let lintCount: Int
}
