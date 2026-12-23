import SwiftUI
import WorkshopKit
import WorkshopUI

public struct ChannelsTimelineFeatureView: View {
    @Environment(WorkshopContainer.self) private var container
    @State private var isNearBottom = true
    @State private var isPrepending = false
    @State private var hasAnchoredThreadId: String?
    @State private var lastSeenTailId: String?

    public init() {}

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            headerBar
            SplitDivider()
            if container.channels.isPaused || selectedChannel?.isPaused == true {
                pausedBanner
            }
            timelineBody
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .uiAnchor(id: "channels.timeline", role: "timeline", label: "Channel timeline")
    }

    private var selectedChannel: ChannelRecord? {
        guard let id = container.channels.selectedChannelId else { return nil }
        return container.channels.channels.first { $0.id == id }
    }

    private var selectedThread: ChannelThreadSummary? {
        container.channels.selectedThread
    }

    private var headerBar: some View {
        HStack(spacing: WorkshopTokens.Spacing.md) {
            headerIdentity
            Spacer(minLength: WorkshopTokens.Spacing.sm)
            profileButton
        }
        .padding(.horizontal, WorkshopTokens.Spacing.md)
        .padding(.vertical, WorkshopTokens.Spacing.sm)
    }

    private var headerIdentity: some View {
        Button {
            container.channels.isDrawerOpen = true
        } label: {
            headerTitleRow
        }
        .buttonStyle(.plain)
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

    private var profileButton: some View {
        Button("档案") { container.channels.toggleDrawer() }
            .buttonStyle(.bordered).controlSize(.small)
            .uiAnchor(
                id: "channels.profileToggle",
                role: "button",
                label: "档案",
                onAction: { action, _ in handleProfileToggle(action) }
            )
    }

    private func handleProfileToggle(_ action: String) -> Bool {
        if action == "open" {
            container.channels.isDrawerOpen = true
        } else if action == "close" {
            container.channels.isDrawerOpen = false
        } else {
            container.channels.toggleDrawer()
        }
        return true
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
            timelineScrollView
        }
    }

    private func timelineScrollViewBody(_ viewportHeight: CGFloat, proxy: ScrollViewProxy) -> some View {
        ScrollView {
            timelineStack(proxy: proxy)
                .background(alignment: .bottom) { tailReader(viewportHeight) }
        }
        .coordinateSpace(name: "channelsTimelineScroll")
        .defaultScrollAnchor(.bottom)
        .safeAreaInset(edge: .bottom) { jumpToLatestButton(proxy: proxy) }
        .onAppear { anchorInitialBottom(proxy: proxy) }
        .onChange(of: container.channels.selectedChatId) { _, _ in resetScrollTracking() }
        .onChange(of: visibleItems.last?.id) { _, id in handleTailChange(id, proxy: proxy) }
    }

    private func tailReader(_ viewportHeight: CGFloat) -> some View {
        TimelineTailReader { isNearBottom = $0 <= viewportHeight + 48 }
    }

    private var timelineScrollView: some View {
        GeometryReader { viewport in
            ScrollViewReader { proxy in timelineScrollViewBody(viewport.size.height, proxy: proxy) }
        }
    }

    private func timelineStack(proxy: ScrollViewProxy) -> some View {
        LazyVStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            topIndicator(proxy: proxy)
            ForEach(visibleItems) { item in ChannelsItemRowView(item: item).id(item.id) }
            if container.channels.hasMoreTimeline { loadMoreButton }
        }
        .padding(WorkshopTokens.Spacing.md)
    }

    @ViewBuilder
    private func topIndicator(proxy: ScrollViewProxy) -> some View {
        if container.channels.hasOlderTimeline && container.channels.timelinePrevCursor != nil {
            Color.clear.frame(height: 1).id("timeline-top-sentinel").onAppear { triggerLoadOlder(proxy: proxy) }
            loadOlderButton(proxy: proxy)
        } else if !container.channels.hasOlderTimeline {
            retentionCaption
        }
    }

    private func loadOlderButton(proxy: ScrollViewProxy) -> some View {
        Button {
            triggerLoadOlder(proxy: proxy)
        } label: {
            Text(container.channels.isLoadingOlder ? "加载中…" : "加载更早消息")
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .frame(maxWidth: .infinity)
        }
        .buttonStyle(.bordered).controlSize(.small)
        .disabled(container.channels.isLoadingOlder)
        .uiAnchor(
            id: "channels.timeline.loadOlder", role: "button", label: "加载更早消息",
            onAction: { _, _ in
                triggerLoadOlder(proxy: proxy)
                return true
            })
    }

    private var retentionCaption: some View {
        Text("已到顶 · 历史消息保留最近 \(container.channels.retentionDays) 天")
            .font(WorkshopTokens.Typography.caption)
            .foregroundStyle(WorkshopTokens.Surface.textTertiary)
            .frame(maxWidth: .infinity, alignment: .center)
            .padding(.vertical, WorkshopTokens.Spacing.xs)
            .uiAnchor(id: "channels.timeline.retention", role: "text", label: "历史消息保留期")
    }

    @ViewBuilder
    private func jumpToLatestButton(proxy: ScrollViewProxy) -> some View {
        if !isNearBottom, let lastId = visibleItems.last?.id {
            Button("Jump to latest") {
                withAnimation(.easeOut(duration: 0.2)) { proxy.scrollTo(lastId, anchor: .bottom) }
                isNearBottom = true
            }
            .buttonStyle(.borderedProminent).controlSize(.small)
            .padding(.bottom, WorkshopTokens.Spacing.md)
        }
    }

    private var loadMoreButton: some View {
        ActionButton("加载更多消息") { Task { await container.channels.loadMoreTimeline() } }
            .frame(maxWidth: .infinity)
    }

    private func resetScrollTracking() {
        hasAnchoredThreadId = nil
        lastSeenTailId = nil
        isNearBottom = true
        isPrepending = false
    }

    private func anchorInitialBottom(proxy: ScrollViewProxy) {
        guard let lastId = visibleItems.last?.id,
            hasAnchoredThreadId != container.channels.selectedChatId
        else { return }
        hasAnchoredThreadId = container.channels.selectedChatId
        lastSeenTailId = lastId
        isNearBottom = true
        proxy.scrollTo(lastId, anchor: .bottom)
    }

    private func handleTailChange(_ newLastId: String?, proxy: ScrollViewProxy) {
        guard let lastId = newLastId else { return }
        let currentThread = container.channels.selectedChatId
        if hasAnchoredThreadId != currentThread {
            hasAnchoredThreadId = currentThread
            lastSeenTailId = lastId
            isNearBottom = true
            proxy.scrollTo(lastId, anchor: .bottom)
            return
        }
        guard lastId != lastSeenTailId else { return }
        lastSeenTailId = lastId
        if !isPrepending && isNearBottom {
            withAnimation(.easeOut(duration: 0.15)) { proxy.scrollTo(lastId, anchor: .bottom) }
        }
    }

    private func triggerLoadOlder(proxy: ScrollViewProxy) {
        guard
            hasAnchoredThreadId == container.channels.selectedChatId,
            !isPrepending, !container.channels.isLoadingOlder,
            container.channels.hasOlderTimeline, container.channels.timelinePrevCursor != nil
        else { return }
        let anchorId = visibleItems.first?.id
        let previousCount = visibleItems.count
        isPrepending = true
        Task { @MainActor in
            await container.channels.loadOlderMessages()
            if visibleItems.count > previousCount, let anchorId {
                await Task.yield()
                proxy.scrollTo(anchorId, anchor: .top)
            }
            isPrepending = false
        }
    }
}

private struct TimelineTailReader: View {
    let onChange: (CGFloat) -> Void
    var body: some View {
        GeometryReader { geometry in
            Color.clear.preference(
                key: TimelineTailPreference.self,
                value: geometry.frame(in: .named("channelsTimelineScroll")).maxY)
        }
        .frame(height: 0)
        .onPreferenceChange(TimelineTailPreference.self) { onChange($0) }
    }
}

private struct TimelineTailPreference: PreferenceKey {
    static let defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = nextValue() }
}
