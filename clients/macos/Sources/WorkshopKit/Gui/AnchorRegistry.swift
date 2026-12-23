import Foundation

public final class AnchorRegistry: @unchecked Sendable {
    public typealias ActionHandler = @MainActor (String, String?) async -> Bool
    public static let shared = AnchorRegistry()

    private let lock = NSLock()
    private var nodes: [String: AnchorNode] = [:]
    private var actions: [String: ActionHandler] = [:]

    public init() {}

    public func upsert(_ node: AnchorNode) {
        guard node.bounds.isFinite else { return }
        lock.lock()
        defer { lock.unlock() }
        if let existing = nodes[node.id],
            existing.role == node.role,
            existing.label == node.label,
            existing.source == node.source,
            existing.inToolbar == node.inToolbar,
            existing.owner == node.owner,
            existing.bounds.isClose(to: node.bounds)
        {
            return
        }
        nodes[node.id] = node
    }

    public func remove(id: String) {
        remove(id: id, owner: nil)
    }

    public func remove(id: String, owner: UUID?) {
        lock.lock()
        defer { lock.unlock() }
        if let owner, let existing = nodes[id], existing.owner != nil, existing.owner != owner {
            return
        }
        nodes[id] = nil
        actions[id] = nil
    }

    public func snapshot() -> [AnchorNode] {
        lock.lock()
        defer { lock.unlock() }
        return nodes.values.sorted { $0.id < $1.id }
    }

    public func node(id: String) -> AnchorNode? {
        lock.lock()
        defer { lock.unlock() }
        return nodes[id]
    }

    public func registerAction(id: String, handler: @escaping ActionHandler) {
        lock.lock()
        defer { lock.unlock() }
        actions[id] = handler
    }

    public func unregisterAction(id: String) {
        lock.lock()
        defer { lock.unlock() }
        actions[id] = nil
    }

    public func invoke(id: String, action: String, value: String?) async -> Bool {
        let handler: ActionHandler? = lock.withLock { actions[id] }
        guard let handler else { return false }
        return await handler(action, value)
    }
}
