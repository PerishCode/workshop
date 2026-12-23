import AppKit
import Combine
import Foundation

public struct AnchorRecord {
    public let id: String
    public let role: String
    public let label: String?
    public var bounds: GuiRect
    public let source: GuiSource
    public let actions: [String: @MainActor (String?) -> Void]
}

@MainActor public final class AnchorRegistry: ObservableObject {
    @Published public private(set) var records: [String: AnchorRecord] = [:]
    public init() {}
    public func register(
        id: String, role: String, label: String?, bounds: CGRect, file: String, line: Int,
        actions: [String: @MainActor (String?) -> Void]
    ) {
        records[id] = AnchorRecord(
            id: id, role: role, label: label,
            bounds: GuiRect(x: bounds.minX, y: bounds.minY, width: bounds.width, height: bounds.height),
            source: GuiSource(file: file, line: line), actions: actions)
    }
    public func unregister(id: String) { records[id] = nil }
    public func invoke(id: String, action: String, value: String?) throws {
        guard let record = records[id] else {
            throw NSError(domain: "GuiBridge", code: 2, userInfo: [NSLocalizedDescriptionKey: "anchor not found"])
        }
        guard let handler = record.actions[action] else {
            throw NSError(
                domain: "GuiBridge", code: 3, userInfo: [NSLocalizedDescriptionKey: "anchor action not found"])
        }
        handler(value)
    }
}
