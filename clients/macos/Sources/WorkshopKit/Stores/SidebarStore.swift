import Foundation
import Observation

@Observable @MainActor
public final class SidebarStore {
    public var groups: [GroupRecord] = []
    public var selectedGroupId: String?
    public var unread: [String: Int] = [:]
    public var isLoading = false
    public var lastError: String?

    public var onSelectGroup: ((String) -> Void)?

    private let client: DaemonClient

    public init(client: DaemonClient) {
        self.client = client
    }

    public func loadGroups() async {
        isLoading = true
        defer { isLoading = false }
        do {
            let next = try await client.listGroups()
            if groups != next { groups = next }
            if selectedGroupId == nil, let first = groups.first?.id {
                selectedGroupId = first
            }
            if lastError != nil { lastError = nil }
        } catch {
            if isCancelled(error) { return }
            lastError = error.localizedDescription
        }
    }

    public func selectGroup(_ id: String) {
        if unread[id, default: 0] != 0 { unread[id] = 0 }
        if selectedGroupId != id { selectedGroupId = id }
        onSelectGroup?(id)
    }

    public func selectGroupByShortcutIndex(_ index: Int) {
        let offset = index - 1
        guard (0..<9).contains(offset), groups.indices.contains(offset) else { return }
        selectGroup(groups[offset].id)
    }

    public func group(id: String) -> GroupRecord? {
        groups.first { $0.id == id }
    }

    public func clearUnread(for groupId: String) {
        if unread[groupId, default: 0] != 0 { unread[groupId] = 0 }
    }

    public func incrementUnread(for groupId: String) {
        unread[groupId, default: 0] += 1
    }

    public func applyGroup(_ group: GroupRecord) {
        if let index = groups.firstIndex(where: { $0.id == group.id }) {
            if groups[index] != group { groups[index] = group }
        } else {
            groups.append(group)
        }
    }

    private func isCancelled(_ error: Error) -> Bool {
        error is CancellationError || (error as? URLError)?.code == .cancelled
    }
}
