import SwiftUI
import WorkshopKit
import WorkshopUI

public struct ChannelsThreadsFeatureView: View {
    @Environment(WorkshopContainer.self) private var container

    public init() {}

    public var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            channelPicker
            searchField
            filterStrip
            activeTagChip
            SplitDivider()
            threadList
        }
        .padding(.top, WorkshopTokens.Spacing.sm)
        .navigationTitle("Channels")
        .navigationSplitViewColumnWidth(min: 240, ideal: 280, max: 360)
        .uiAnchor(id: "channels.threads", role: "sidebar", label: "Channel threads")
    }

    @ViewBuilder
    private var channelPicker: some View {
        if container.channels.channels.isEmpty {
            Text("No channels configured")
                .font(.caption)
                .foregroundStyle(.secondary)
                .padding(.horizontal, WorkshopTokens.Spacing.md)
        } else {
            Picker("Channel", selection: channelSelection) { channelOptions }
                .labelsHidden()
                .padding(.horizontal, WorkshopTokens.Spacing.md)
        }
    }

    private var channelOptions: some View {
        ForEach(container.channels.channels) { channel in
            Text(channel.isPaused ? "\(channel.name) (Paused)" : channel.name)
                .tag(channel.id)
        }
    }

    private var channelSelection: Binding<String> {
        Binding(
            get: { container.channels.selectedChannelId ?? "" },
            set: { next in
                guard !next.isEmpty, next != container.channels.selectedChannelId else { return }
                Task { await container.channels.selectChannel(next) }
            }
        )
    }

    private var searchField: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            Image(systemName: "magnifyingglass").font(.caption).foregroundStyle(.secondary)
            TextField("Search chats or #tags...", text: searchBinding).textFieldStyle(.plain).font(.caption)
            if !container.channels.searchQuery.isEmpty { clearSearchButton }
        }
        .padding(.horizontal, WorkshopTokens.Spacing.sm)
        .padding(.vertical, WorkshopTokens.Spacing.xs)
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm))
        .padding(.horizontal, WorkshopTokens.Spacing.md)
        .uiAnchor(id: "channels.search", role: "input", label: "Search threads")
    }

    private var clearSearchButton: some View {
        Button {
            container.channels.setSearchQuery("")
        } label: {
            Image(systemName: "xmark.circle.fill").font(.caption).foregroundStyle(.secondary)
        }
        .buttonStyle(.plain)
    }

    private var searchBinding: Binding<String> {
        Binding(
            get: { container.channels.searchQuery },
            set: { container.channels.setSearchQuery($0) }
        )
    }

    @ViewBuilder
    private var activeTagChip: some View {
        if let active = container.channels.activeTagFilter, !active.isEmpty {
            HStack(spacing: WorkshopTokens.Spacing.xs) {
                activeTagButton(active)
                Spacer()
            }
            .padding(.horizontal, WorkshopTokens.Spacing.md)
        }
    }

    private func activeTagButton(_ active: String) -> some View {
        Button {
            Task { await container.channels.clearTagFilter() }
        } label: {
            HStack(spacing: WorkshopTokens.Spacing.xxs) {
                Text("#\(active)").font(.caption2.weight(.medium))
                Image(systemName: "xmark").font(.caption2)
            }
            .padding(.horizontal, WorkshopTokens.Spacing.sm)
            .padding(.vertical, WorkshopTokens.Spacing.xxs)
            .foregroundStyle(Color.accentColor)
            .background(WorkshopTokens.Surface.accentBackground, in: Capsule())
        }
        .buttonStyle(.plain)
    }

    private var filterStrip: some View {
        ScrollView(.horizontal, showsIndicators: false) { filterRow }
            .uiAnchor(id: "channels.filters", role: "filters", label: "Thread filters")
    }

    private var filterRow: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            ForEach(ChannelThreadFilter.allCases) { filterPill($0) }
        }
        .padding(.horizontal, WorkshopTokens.Spacing.md)
    }

    private func filterPill(_ filter: ChannelThreadFilter) -> some View {
        let active = container.channels.filter == filter
        let fill = active ? WorkshopTokens.Surface.accentBackground : WorkshopTokens.Surface.card
        return Button {
            container.channels.filter = filter
        } label: {
            Text(filter.label)
                .font(.caption)
                .lineLimit(1)
                .padding(.horizontal, WorkshopTokens.Spacing.sm)
                .padding(.vertical, WorkshopTokens.Spacing.xs)
                .foregroundStyle(active ? Color.accentColor : Color.primary)
                .background(fill, in: Capsule())
        }
        .buttonStyle(.plain)
    }

    private var filteredThreads: [ChannelThreadSummary] {
        ChannelsPresentation.filteredThreads(
            container.channels.threads,
            filter: container.channels.filter,
            query: container.channels.searchQuery,
            tag: container.channels.activeTagFilter,
            mutedChatIds: container.channels.mutedChatIds
        )
    }

    private var threadList: some View {
        List { threadRows }
            .listStyle(.sidebar)
    }

    @ViewBuilder
    private var threadRows: some View {
        if filteredThreads.isEmpty {
            EmptyStateView(title: "No matching threads").padding(.vertical, WorkshopTokens.Spacing.md)
        } else {
            ForEach(filteredThreads) { threadRow($0) }
        }
        if container.channels.hasMoreThreads {
            Button("Load more") { Task { await container.channels.loadMoreThreads() } }
                .frame(maxWidth: .infinity)
        }
    }

    private func threadRow(_ thread: ChannelThreadSummary) -> some View {
        let selected = container.channels.selectedChatId == thread.chatId
        return Button {
            Task { await container.channels.selectThread(thread.chatId) }
        } label: {
            threadRowBody(thread)
        }
        .buttonStyle(.plain)
        .listRowBackground(selected ? WorkshopTokens.Surface.accentBackground : Color.clear)
    }

    private func threadRowBody(_ thread: ChannelThreadSummary) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            threadHeader(thread)
            if let last = thread.lastText, !last.isEmpty {
                Text(last).font(.caption).foregroundStyle(.secondary).lineLimit(2)
            }
            threadTagsRow(thread)
            threadBadges(thread)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.vertical, WorkshopTokens.Spacing.xs)
        .contentShape(Rectangle())
        .help(ChannelsPresentation.threadTooltip(thread))
    }

    private func threadHeader(_ thread: ChannelThreadSummary) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            Image(systemName: ChannelsPresentation.threadSymbol(thread))
                .font(.caption)
                .foregroundStyle(.secondary)
            if thread.liveStatus?.isActive == true {
                StatusDot(.active)
            }
            Text(thread.displayTitle)
                .font(.callout.weight(.medium))
                .lineLimit(1)
            if let profile = thread.peerProfile {
                CollaboratorProfileBadgeView(role: profile.role, pronoun: profile.pronoun)
            }
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            if let count = thread.messageCount {
                CompactBadge("\(count)", tone: .neutral)
            }
        }
    }

    @ViewBuilder
    private func threadTagsRow(_ thread: ChannelThreadSummary) -> some View {
        if !thread.tags.isEmpty {
            ScrollView(.horizontal, showsIndicators: false) { tagPills(thread.tags) }
        }
    }

    private func tagPills(_ tags: [String]) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xxs) {
            ForEach(tags, id: \.self) { tagPill($0) }
        }
    }

    private func tagPill(_ tag: String) -> some View {
        let active = container.channels.activeTagFilter?.lowercased() == tag.lowercased()
        let fill = active ? WorkshopTokens.Surface.accentBackground : WorkshopTokens.Surface.card
        return Button {
            Task { await container.channels.toggleTagFilter(tag) }
        } label: {
            Text("#\(tag)")
                .font(.caption2)
                .lineLimit(1)
                .padding(.horizontal, WorkshopTokens.Spacing.xs)
                .padding(.vertical, WorkshopTokens.Spacing.xxs)
                .foregroundStyle(active ? Color.accentColor : Color.secondary)
                .background(fill, in: Capsule())
        }
        .buttonStyle(.plain)
    }

    private func threadBadges(_ thread: ChannelThreadSummary) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            if let live = thread.liveStatus, live.isActive, let title = live.title {
                liveBadge(title: title, live: live)
            }
            severityBadge(thread)
            muteOrQuarantineBadge(thread)
        }
    }

    private func liveBadge(title: String, live: ChannelLiveStatus) -> some View {
        let elapsed = ChannelsPresentation.elapsed(from: live.updatedAt)
        return LiveProgressBadgeView(label: title, eta: live.eta, elapsed: elapsed)
            .uiAnchor(id: "channels.liveBadge", role: "status", label: title)
    }

    @ViewBuilder
    private func severityBadge(_ thread: ChannelThreadSummary) -> some View {
        if let sevText = ChannelsPresentation.severityBadgeText(thread) {
            let key = thread.isBlocked ? "blocked" : thread.highestSeverity
            CompactBadge(sevText, tone: ChannelsPresentation.severityTone(key))
        }
    }

    @ViewBuilder
    private func muteOrQuarantineBadge(_ thread: ChannelThreadSummary) -> some View {
        if thread.isMuted {
            CompactBadge("Muted", tone: .neutral)
        } else if thread.isQuarantined {
            CompactBadge("Quarantined", tone: .warning)
        }
    }
}
