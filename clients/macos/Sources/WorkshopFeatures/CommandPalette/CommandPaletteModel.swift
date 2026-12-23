import Foundation
import WorkshopKit

public enum CommandAction: Equatable, Sendable {
    case selectGroup(id: String)
    case switchMode(WorkspaceMode)
    case openURL(String)
}

public struct CommandPaletteItem: Identifiable, Equatable, Sendable {
    public let id: String
    public let title: String
    public let subtitle: String
    public let symbol: String
    public let shortcut: String?
    public let action: CommandAction

    public init(
        id: String,
        title: String,
        subtitle: String,
        symbol: String,
        shortcut: String? = nil,
        action: CommandAction
    ) {
        self.id = id
        self.title = title
        self.subtitle = subtitle
        self.symbol = symbol
        self.shortcut = shortcut
        self.action = action
    }
}

public enum CommandPaletteEngine {
    public static func catalog(groups: [GroupRecord]) -> [CommandPaletteItem] {
        var items: [CommandPaletteItem] = [
            CommandPaletteItem(
                id: "mode.groups",
                title: "Switch to Groups",
                subtitle: "Workspace view",
                symbol: "square.grid.2x2",
                shortcut: nil,
                action: .switchMode(.groups)
            ),
            CommandPaletteItem(
                id: "mode.channels",
                title: "Switch to Channels",
                subtitle: "Glass-box ingress and delivery monitor",
                symbol: "bubble.left.and.text.bubble.right",
                shortcut: "⌘⇧C",
                action: .switchMode(.channels)
            ),
            CommandPaletteItem(
                id: "route.gallery",
                title: "Open Component Gallery",
                subtitle: "workshop://gallery",
                symbol: "swatchpalette",
                shortcut: "⌘⇧G",
                action: .openURL("workshop://gallery")
            ),
        ]
        for (index, group) in groups.enumerated() {
            items.append(groupItem(group, index: index))
        }
        return items
    }

    private static func groupItem(_ group: GroupRecord, index: Int) -> CommandPaletteItem {
        CommandPaletteItem(
            id: "group.\(group.id)",
            title: group.title,
            subtitle: group.goal ?? "Jump to group",
            symbol: "folder",
            shortcut: index < 9 ? "⌘\(index + 1)" : nil,
            action: .selectGroup(id: group.id)
        )
    }

    public static func filter(_ items: [CommandPaletteItem], query: String) -> [CommandPaletteItem] {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !trimmed.isEmpty else { return items }
        return items.compactMap { item -> (CommandPaletteItem, Int)? in
            guard let score = fuzzyScore(query: trimmed, candidate: "\(item.title) \(item.subtitle)".lowercased())
            else {
                return nil
            }
            return (item, score)
        }
        .sorted { lhs, rhs in
            if lhs.1 != rhs.1 { return lhs.1 > rhs.1 }
            return lhs.0.title < rhs.0.title
        }
        .map(\.0)
    }

    @MainActor
    public static func execute(_ item: CommandPaletteItem, container: WorkshopContainer) {
        container.navigation.isCommandPaletteOpen = false
        switch item.action {
        case .selectGroup(let id):
            container.navigation.selectMode(.groups)
            container.sidebar.selectGroup(id)
        case .switchMode(let mode):
            container.navigation.selectMode(mode)
        case .openURL(let raw):
            if let url = URL(string: raw) {
                container.navigation.openURL(url)
            }
        }
    }

    @MainActor
    public static func triggerShortcut(index: Int, container: WorkshopContainer) -> Bool {
        guard index >= 1, index <= 9, index <= container.sidebar.groups.count else { return false }
        container.navigation.selectMode(.groups)
        container.sidebar.selectGroupByShortcutIndex(index)
        return true
    }

    private static func fuzzyScore(query: String, candidate: String) -> Int? {
        if candidate.hasPrefix(query) { return 1000 - candidate.count }
        if let range = candidate.range(of: query) {
            let offset = candidate.distance(from: candidate.startIndex, to: range.lowerBound)
            return 600 - offset
        }
        var score = 0
        var cursor = candidate.startIndex
        var consecutive = 0
        for char in query {
            guard let found = candidate[cursor...].firstIndex(of: char) else { return nil }
            let gap = candidate.distance(from: cursor, to: found)
            consecutive = gap == 0 ? consecutive + 1 : 0
            score += 10 + consecutive * 5 - min(gap, 8)
            cursor = candidate.index(after: found)
        }
        return score
    }
}
