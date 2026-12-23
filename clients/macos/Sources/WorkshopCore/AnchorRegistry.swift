import AppKit
import Combine
import Foundation

public struct AnchorRecord {
    public let id: String
    public let role: String
    public let label: String?
    public var bounds: GuiRect
    public let source: GuiSource
    public let inToolbar: Bool
    public let owner: UUID?
    public let actions: [String: @MainActor (String?) -> Void]
}

@MainActor public final class AnchorRegistry: ObservableObject {
    public private(set) var records: [String: AnchorRecord] = [:]
    public init() {}

    public func register(
        id: String, role: String, label: String?, bounds: CGRect, file: String, line: Int,
        actions: [String: @MainActor (String?) -> Void], inToolbar: Bool = false, owner: UUID? = nil
    ) {
        guard bounds.width.isFinite, bounds.height.isFinite, bounds.minX.isFinite, bounds.minY.isFinite else { return }
        let nextBounds = GuiRect(x: bounds.minX, y: bounds.minY, width: bounds.width, height: bounds.height)
        let source = GuiSource(file: file, line: line)
        if let existing = records[id], existing.role == role, existing.label == label, existing.source == source,
            existing.inToolbar == inToolbar, existing.owner == owner, existing.bounds.isClose(to: nextBounds)
        {
            records[id] = AnchorRecord(
                id: id, role: role, label: label, bounds: existing.bounds, source: source, inToolbar: inToolbar,
                owner: owner, actions: actions)
            return
        }
        records[id] = AnchorRecord(
            id: id, role: role, label: label, bounds: nextBounds, source: source, inToolbar: inToolbar, owner: owner,
            actions: actions)
    }

    public func unregister(id: String, owner: UUID? = nil) {
        if let owner, let existing = records[id], existing.owner != nil, existing.owner != owner { return }
        records[id] = nil
    }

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
