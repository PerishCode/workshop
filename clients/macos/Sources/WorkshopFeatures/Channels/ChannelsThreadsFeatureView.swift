import SwiftUI
import WorkshopKit
import WorkshopUI

public struct ChannelsThreadsFeatureView: View {
    @Environment(WorkshopContainer.self) private var container

    public init() {}

    public var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            channelPicker
            panelPicker
            searchField
            filterStrip
            threadList
        }
        .padding(.top, WorkshopTokens.Spacing.sm)
        .navigationTitle("Channels")
        .navigationSplitViewColumnWidth(min: 240, ideal: 280, max: 360)
        .uiAnchor(id: "channels.threads", role: "sidebar", label: "Channel threads")
    }

    @ViewBuilder private var channelPicker: some View {
        if container.channels.channels.isEmpty {
            Text("No channels configured").font(.caption).foregroundStyle(.secondary).padding(
                .horizontal, WorkshopTokens.Spacing.md)
        } else {
            Picker("Channel", selection: channelSelection) {
                ForEach(container.channels.channels) { Text($0.name).tag($0.id) }
            }.labelsHidden().padding(.horizontal, WorkshopTokens.Spacing.md)
        }
    }

    private var channelSelection: Binding<String> {
        Binding(
            get: { container.channels.selectedChannelId ?? "" },
            set: { value in
                guard !value.isEmpty, value != container.channels.selectedChannelId else { return }
                Task { await container.channels.selectChannel(value) }
            })
    }

    private var panelPicker: some View {
        HStack(spacing: WorkshopTokens.Spacing.xxs) {
            ForEach(ChannelPanel.allCases) { panel in panelOption(panel) }
        }
        .padding(WorkshopTokens.Spacing.xxs)
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm))
        .padding(.horizontal, WorkshopTokens.Spacing.md)
    }

    private func panelOption(_ panel: ChannelPanel) -> some View {
        let active = container.channels.selectedPanel == panel
        return Button {
            Task { await container.channels.selectPanel(panel) }
        } label: {
            panelLabel(panel, active: active)
        }
        .buttonStyle(.plain)
        .uiAnchor(
            id: "channels.panel.\(panel.rawValue)",
            role: "tab",
            label: panel.label,
            onAction: { _, _ in await handlePanelSelect(panel) }
        )
    }

    private func panelLabel(_ panel: ChannelPanel, active: Bool) -> some View {
        let fill = active ? WorkshopTokens.Surface.accentBackground : Color.clear
        return Text("\(panel.label) \(panelCount(panel))")
            .font(.caption.weight(active ? .semibold : .regular))
            .foregroundStyle(active ? Color.accentColor : Color.secondary)
            .frame(maxWidth: .infinity)
            .padding(.vertical, WorkshopTokens.Spacing.xs)
            .background(fill, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm))
    }

    private func handlePanelSelect(_ panel: ChannelPanel) async -> Bool {
        await container.channels.selectPanel(panel)
        return true
    }

    private func panelCount(_ panel: ChannelPanel) -> Int {
        container.channels.threads.filter { (panel == .group) == $0.isGroup }.count
    }

    private var searchField: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            Image(systemName: "magnifyingglass").font(.caption).foregroundStyle(.secondary)
            TextField("搜索账号、群聊或 CRM 信息", text: searchBinding).textFieldStyle(.plain).font(.caption)
            if !container.channels.searchQuery.isEmpty { clearSearchButton }
        }
        .padding(.horizontal, WorkshopTokens.Spacing.sm).padding(.vertical, WorkshopTokens.Spacing.xs)
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm))
        .padding(.horizontal, WorkshopTokens.Spacing.md)
        .uiAnchor(id: "channels.search", role: "input", label: "Search threads")
    }

    private var clearSearchButton: some View {
        Button {
            container.channels.setSearchQuery("")
        } label: {
            Image(systemName: "xmark.circle.fill").font(.caption).foregroundStyle(.secondary)
        }.buttonStyle(.plain)
    }

    private var searchBinding: Binding<String> {
        Binding(get: { container.channels.searchQuery }, set: { container.channels.setSearchQuery($0) })
    }

    private var filterStrip: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: WorkshopTokens.Spacing.xs) {
                ForEach(ChannelThreadFilter.allCases) { filter in filterButton(filter) }
            }.padding(.horizontal, WorkshopTokens.Spacing.md)
        }
    }

    private func filterButton(_ filter: ChannelThreadFilter) -> some View {
        let active = container.channels.filter == filter
        return Button {
            container.channels.filter = filter
        } label: {
            Text(filter.label).font(.caption).padding(.horizontal, WorkshopTokens.Spacing.sm).padding(
                .vertical, WorkshopTokens.Spacing.xs
            ).foregroundStyle(active ? Color.accentColor : Color.primary).background(
                active ? WorkshopTokens.Surface.accentBackground : WorkshopTokens.Surface.card, in: Capsule())
        }.buttonStyle(.plain)
    }

    private var threadList: some View {
        List {
            if filteredThreads.isEmpty {
                EmptyStateView(title: "No matching threads").padding(.vertical, WorkshopTokens.Spacing.md)
            } else {
                ForEach(filteredThreads) { threadRow($0) }
            }
            if container.channels.hasMoreThreads {
                Button("Load more") { Task { await container.channels.loadMoreThreads() } }.frame(maxWidth: .infinity)
            }
        }.listStyle(.sidebar)
    }

    private var filteredThreads: [ChannelThreadSummary] { container.channels.filteredThreads }

    private func timestamp(_ value: String?) -> some View {
        Group {
            if let value = ChannelsPresentation.shortTimestamp(value) {
                Text(value).font(WorkshopTokens.Typography.monoSmall).foregroundStyle(.tertiary)
            }
        }
    }

    private func threadRow(_ thread: ChannelThreadSummary) -> some View {
        Button {
            Task { await container.channels.selectThread(thread.chatId) }
        } label: {
            HStack(spacing: WorkshopTokens.Spacing.xs) {
                StatusDot(thread.isMuted ? .offline : (thread.hasRisk ? .warning : .active))
                Text(thread.displayTitleWithNickname).font(.callout.weight(.medium)).lineLimit(1)
                Spacer(minLength: WorkshopTokens.Spacing.xs)
                timestamp(thread.lastMessageAt)
            }
            .padding(.vertical, WorkshopTokens.Spacing.xs).frame(maxWidth: .infinity, alignment: .leading)
        }
        .buttonStyle(.plain)
        .listRowBackground(
            container.channels.selectedThread?.id == thread.id ? WorkshopTokens.Surface.accentBackground : Color.clear)
    }
}

extension ChannelThreadSummary {
    fileprivate var displayTitleWithNickname: String {
        let base = (!isGroup ? ChannelTimelineHelper.trimmed(peerProfile?.name) : nil) ?? displayTitle
        guard !isGroup, let nickname = ChannelTimelineHelper.trimmed(peerProfile?.nickname), nickname != base else {
            return base
        }
        return "\(base) · \(nickname)"
    }
}
