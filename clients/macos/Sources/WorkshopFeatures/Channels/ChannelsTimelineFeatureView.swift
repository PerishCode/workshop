import SwiftUI
import WorkshopKit
import WorkshopUI

public struct ChannelsTimelineFeatureView: View {
    @Environment(WorkshopContainer.self) private var container

    public init() {}

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            headerBar
            SplitDivider()
            if container.channels.isPaused || selectedChannel?.isPaused == true {
                pausedBanner
            }
            timelineBody
        }
        .uiAnchor(id: "channels.timeline", role: "timeline", label: "Channel timeline")
    }

    private var selectedChannel: ChannelRecord? {
        guard let id = container.channels.selectedChannelId else { return nil }
        return container.channels.channels.first { $0.id == id }
    }

    private var selectedThread: ChannelThreadSummary? {
        guard let chatId = container.channels.selectedChatId else { return nil }
        return container.channels.threads.first { $0.chatId == chatId }
    }

    private var headerBar: some View {
        HStack(spacing: WorkshopTokens.Spacing.md) {
            headerIdentity
            Spacer(minLength: WorkshopTokens.Spacing.sm)
            rawToggle
        }
        .padding(.horizontal, WorkshopTokens.Spacing.md)
        .padding(.vertical, WorkshopTokens.Spacing.sm)
    }

    private var headerIdentity: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            headerTitleRow
            if let thread = selectedThread {
                ChannelsThreadTagsBar(thread: thread)
            }
        }
    }

    private var headerTitleRow: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            if let thread = selectedThread {
                Image(systemName: ChannelsPresentation.threadSymbol(thread)).font(.caption).foregroundStyle(.secondary)
            }
            Text(selectedThread?.displayTitle ?? selectedChannel?.name ?? "Select a thread")
                .font(WorkshopTokens.Typography.headline)
                .lineLimit(1)
            if container.channels.isSelectedThreadMuted {
                CompactBadge("Muted", tone: .warning)
            }
        }
        .help(selectedThread.map(ChannelsPresentation.threadTooltip) ?? "")
    }

    private var rawToggle: some View {
        Picker("View", selection: rawModeBinding) {
            Text("Rendered").tag(false)
            Text("Raw").tag(true)
        }
        .pickerStyle(.segmented)
        .frame(width: 170)
        .uiAnchor(id: "channels.rawToggle", role: "toggle", label: "Rendered or Raw")
    }

    private var rawModeBinding: Binding<Bool> {
        Binding(
            get: { container.channels.isRawMode },
            set: { next in
                if next != container.channels.isRawMode { container.channels.toggleRawMode() }
            }
        )
    }

    private var pausedBanner: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            Image(systemName: "pause.circle.fill").foregroundStyle(.red)
            Text("Channel outbound delivery is paused (kill-switch active).")
                .font(.caption)
                .foregroundStyle(.red)
            Spacer()
        }
        .padding(.horizontal, WorkshopTokens.Spacing.md)
        .padding(.vertical, WorkshopTokens.Spacing.xs)
        .background(WorkshopTokens.Surface.dangerBackground)
    }

    private var visibleItems: [ChannelTimelineItem] {
        ChannelsPresentation.visibleTimeline(
            container.channels.timeline,
            showEphemeral: container.channels.showEphemeralStatus
        )
    }

    @ViewBuilder
    private var timelineBody: some View {
        if selectedThread == nil {
            EmptyStateView(title: "Select a thread to inspect messages.")
        } else if visibleItems.isEmpty {
            EmptyStateView(title: "No messages recorded in this thread.")
        } else {
            AnchoredScrollView { timelineStack }
        }
    }

    private var timelineStack: some View {
        LazyVStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            ForEach(visibleItems) { ChannelsItemRowView(item: $0) }
            if container.channels.hasMoreTimeline { loadMoreButton }
        }
        .padding(WorkshopTokens.Spacing.md)
    }

    private var loadMoreButton: some View {
        ActionButton("Load more") { Task { await container.channels.loadMoreTimeline() } }
            .frame(maxWidth: .infinity)
    }
}
