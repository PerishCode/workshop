import SwiftUI
import WorkshopKit
import WorkshopUI

public struct ChannelsThreadsFeatureView: View {
    @Environment(WorkshopContainer.self) private var container

    public init() {}

    public var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            channelPicker
            filterStrip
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
        ChannelsPresentation.filteredThreads(container.channels.threads, filter: container.channels.filter)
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
            Text(thread.secondaryId)
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(.tertiary)
                .lineLimit(1)
            if let last = thread.lastText, !last.isEmpty {
                Text(last).font(.caption).foregroundStyle(.secondary).lineLimit(2)
            }
            threadBadges(thread)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.vertical, WorkshopTokens.Spacing.xs)
        .contentShape(Rectangle())
        .help(thread.peerProfile?.tooltipSummary ?? "")
    }

    private func threadHeader(_ thread: ChannelThreadSummary) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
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
