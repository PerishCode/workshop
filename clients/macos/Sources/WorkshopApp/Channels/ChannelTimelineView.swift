import SwiftUI
import WorkshopCore

struct ChannelTimelineView: View {
    @EnvironmentObject private var store: WorkbenchStore

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            headerBar
            Divider()
            if store.selectedChannel?.isPaused == true { pausedBanner }
            timelineBody
        }
        .workshopAnchor(component: "channels.timeline", scope: "channels", role: "timeline")
    }

    private var headerBar: some View {
        HStack(spacing: 12) {
            headerIdentity
            Spacer(minLength: 8)
            rawToggle
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
    }

    private var headerIdentity: some View {
        VStack(alignment: .leading, spacing: 2) {
            headerTitleRow
            if let thread = store.selectedThread { headerSubtitle(thread) }
        }
    }

    private func headerSubtitle(_ thread: ChannelThreadSummary) -> some View {
        Text(thread.secondaryId)
            .font(.caption2.monospaced())
            .foregroundStyle(.secondary)
            .lineLimit(1)
            .help(thread.idTooltip)
    }

    private var headerTitleRow: some View {
        HStack(spacing: 6) {
            Text(store.selectedThread?.displayTitle ?? store.selectedChannel?.name ?? "Select a thread")
                .font(.headline)
                .lineLimit(1)
                .truncationMode(.tail)
            if let thread = store.selectedThread, store.isThreadMuted(thread) { mutedBadge }
        }
    }

    private var mutedBadge: some View {
        Text("Muted")
            .font(.caption2)
            .foregroundStyle(.orange)
            .padding(.horizontal, 6)
            .padding(.vertical, 1)
            .background(Color.orange.opacity(0.15), in: Capsule())
    }

    private var rawToggle: some View {
        Picker("View", selection: viewModeBinding) {
            ForEach(ChannelViewMode.allCases) { mode in
                Text(mode.label).tag(mode)
            }
        }
        .pickerStyle(.segmented)
        .frame(width: 170)
        .workshopAnchor(component: "channels.rawToggle", scope: "channels", role: "toggle", label: "Rendered or Raw")
    }

    private var viewModeBinding: Binding<ChannelViewMode> {
        Binding(
            get: { store.channelViewMode },
            set: { next in
                store.channelViewMode = next
                store.itemViewOverrides = [:]
            }
        )
    }

    private var pausedBanner: some View {
        HStack(spacing: 8) {
            Image(systemName: "pause.circle.fill").foregroundStyle(.red)
            Text("Channel outbound delivery is paused (kill-switch active).").font(.caption).foregroundStyle(.red)
            Spacer()
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 7)
        .background(Color.red.opacity(0.10))
    }

    @ViewBuilder
    private var timelineBody: some View {
        if store.selectedThread == nil {
            emptyState(store.loadingThreads ? "Loading threads..." : "Select a thread to inspect messages.")
        } else if store.foldedChannelTimeline.isEmpty {
            emptyState(store.loadingTimeline ? "Loading timeline..." : "No messages recorded in this thread.")
        } else {
            ScrollView { timelineStack }
        }
    }

    private var timelineStack: some View {
        LazyVStack(alignment: .leading, spacing: 10) {
            ForEach(store.foldedChannelTimeline) { entry in
                ChannelItemRowView(entry: entry)
            }
            if store.timelineHasMore { loadMoreButton }
        }
        .padding(14)
    }

    private func emptyState(_ text: String) -> some View {
        VStack {
            Spacer()
            centeredText(text)
            Spacer()
        }
        .padding()
    }

    private func centeredText(_ text: String) -> some View {
        HStack {
            Spacer()
            Text(text).font(.callout).foregroundStyle(.secondary)
            Spacer()
        }
    }

    private var loadMoreButton: some View {
        HStack {
            Spacer()
            Button(store.loadingTimeline ? "Loading..." : "Load more") {
                Task { await store.loadMoreTimeline() }
            }
            .buttonStyle(.bordered)
            .disabled(store.loadingTimeline)
            Spacer()
        }
        .padding(.top, 6)
    }
}
