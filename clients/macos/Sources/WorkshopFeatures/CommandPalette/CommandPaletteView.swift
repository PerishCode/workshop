import SwiftUI
import WorkshopKit
import WorkshopUI

public struct CommandPaletteView: View {
    @Environment(WorkshopContainer.self) private var container
    @State private var query = ""
    @State private var selectedIndex = 0
    @FocusState private var searchFocused: Bool

    public init() {}

    private var filteredItems: [CommandPaletteItem] {
        let all = CommandPaletteEngine.catalog(groups: container.sidebar.groups)
        return CommandPaletteEngine.filter(all, query: query)
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            searchHeader
            SplitDivider()
            resultList
        }
        .padding(WorkshopTokens.Spacing.md)
        .frame(width: 520, height: 340)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.lg))
        .overlay(
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.lg)
                .stroke(WorkshopTokens.Surface.border, lineWidth: 1)
        )
        .shadow(radius: 18)
        .onAppear {
            query = ""
            selectedIndex = 0
            searchFocused = true
        }
        .onChange(of: query) { _, _ in selectedIndex = 0 }
        .uiAnchor(id: "palette.root", role: "dialog", label: "Command palette")
    }

    private var searchHeader: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            searchField
            Button("Esc") { container.navigation.isCommandPaletteOpen = false }
                .buttonStyle(.bordered)
                .controlSize(.mini)
        }
    }

    private var searchField: some View {
        TextField("Jump to group, Channels, or Gallery...", text: $query)
            .textFieldStyle(.plain)
            .focused($searchFocused)
            .onSubmit(runSelected)
            .onKeyPress(.upArrow) {
                moveSelection(-1)
                return .handled
            }
            .onKeyPress(.downArrow) {
                moveSelection(1)
                return .handled
            }
            .onKeyPress(.escape) {
                container.navigation.isCommandPaletteOpen = false
                return .handled
            }
            .uiAnchor(id: "palette.input", role: "input", label: "Command palette search")
    }

    private var resultList: some View {
        ScrollView { resultRows }
    }

    private var resultRows: some View {
        LazyVStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            if filteredItems.isEmpty {
                EmptyStateView(title: "No matching commands").frame(height: 180)
            } else {
                commandItems
            }
        }
    }

    private var commandItems: some View {
        ForEach(Array(filteredItems.enumerated()), id: \.element.id) { index, item in
            resultRow(item, isHighlighted: index == selectedIndex)
        }
    }

    private func resultRow(_ item: CommandPaletteItem, isHighlighted: Bool) -> some View {
        Button {
            CommandPaletteEngine.execute(item, container: container)
        } label: {
            resultRowBody(item, isHighlighted: isHighlighted)
        }
        .buttonStyle(.plain)
    }

    private func resultRowBody(_ item: CommandPaletteItem, isHighlighted: Bool) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            Image(systemName: item.symbol)
                .foregroundStyle(isHighlighted ? Color.accentColor : Color.secondary)
                .frame(width: 18)
            VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
                Text(item.title).font(.callout.weight(.medium)).lineLimit(1)
                Text(item.subtitle).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            if let shortcut = item.shortcut { CompactBadge(shortcut, tone: .neutral) }
        }
        .padding(.horizontal, WorkshopTokens.Spacing.sm)
        .padding(.vertical, WorkshopTokens.Spacing.xs)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            isHighlighted ? WorkshopTokens.Surface.accentBackground : Color.clear,
            in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm)
        )
        .contentShape(Rectangle())
    }

    private func moveSelection(_ delta: Int) {
        let count = filteredItems.count
        guard count > 0 else { return }
        selectedIndex = max(0, min(count - 1, selectedIndex + delta))
    }

    private func runSelected() {
        let items = filteredItems
        guard !items.isEmpty else { return }
        let safeIndex = max(0, min(items.count - 1, selectedIndex))
        CommandPaletteEngine.execute(items[safeIndex], container: container)
    }
}
