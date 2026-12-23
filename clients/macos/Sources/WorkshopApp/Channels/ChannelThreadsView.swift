import SwiftUI
import WorkshopCore

struct ChannelThreadsView: View {
    @EnvironmentObject private var store: WorkbenchStore

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            channelPicker
            filterStrip
            Divider()
            threadList
        }
        .padding(.top, 8)
        .navigationTitle("Channels")
        .navigationSplitViewColumnWidth(min: 240, ideal: 280, max: 360)
        .workshopAnchor(component: "channels.threads", scope: "channels", role: "sidebar")
    }

    @ViewBuilder
    private var channelPicker: some View {
        if store.channels.isEmpty {
            Text("No channels configured").font(.caption).foregroundStyle(.secondary).padding(.horizontal, 12)
        } else {
            channelPickerMenu
        }
    }

    private var channelPickerMenu: some View {
        Picker("Channel", selection: channelSelection) {
            ForEach(store.channels) { channel in
                Text(channelOptionTitle(channel)).tag(channel.id)
            }
        }
        .labelsHidden()
        .padding(.horizontal, 12)
    }

    private var channelSelection: Binding<String> {
        Binding(
            get: { store.selectedChannelId ?? "" },
            set: { newId in
                guard !newId.isEmpty, newId != store.selectedChannelId else { return }
                Task { await store.selectChannel(newId) }
            }
        )
    }

    private func channelOptionTitle(_ channel: ChannelRecord) -> String {
        channel.isPaused ? "\(channel.name) (Paused)" : channel.name
    }

    private var filterStrip: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            filterRow
        }
        .workshopAnchor(component: "channels.filters", scope: "channels", role: "filters")
    }

    private var filterRow: some View {
        HStack(spacing: 6) {
            ForEach(ChannelThreadFilter.allCases) { filter in
                filterPill(filter)
            }
        }
        .padding(.horizontal, 12)
    }

    private func filterPill(_ filter: ChannelThreadFilter) -> some View {
        let active = store.channelFilter == filter
        return Button {
            store.channelFilter = filter
        } label: {
            filterLabel(filter, active: active)
        }
        .buttonStyle(.plain)
    }

    private func filterLabel(_ filter: ChannelThreadFilter, active: Bool) -> some View {
        let fill = active ? Color.accentColor.opacity(0.16) : Color.secondary.opacity(0.10)
        let stroke = active ? Color.accentColor.opacity(0.45) : Color.clear
        return Text(filter.label)
            .font(.caption)
            .lineLimit(1)
            .padding(.horizontal, 9)
            .padding(.vertical, 4)
            .foregroundStyle(active ? Color.accentColor : Color.primary)
            .background(fill, in: Capsule())
            .overlay(Capsule().stroke(stroke, lineWidth: 1))
    }

    private var threadList: some View {
        List {
            listRows
            if store.threadsHasMore { loadMoreButton }
        }
        .listStyle(.sidebar)
    }

    @ViewBuilder
    private var listRows: some View {
        if store.filteredChannelThreads.isEmpty {
            emptyRow
        } else {
            ForEach(store.filteredChannelThreads) { thread in
                threadRow(thread)
            }
        }
    }

    private var emptyRow: some View {
        Text(store.loadingThreads ? "Loading threads..." : "No matching threads")
            .font(.caption)
            .foregroundStyle(.secondary)
            .padding(.vertical, 12)
    }

    private func threadRow(_ thread: ChannelThreadSummary) -> some View {
        let selected = store.selectedThreadKey == thread.id
        return Button {
            Task { await store.selectThread(thread) }
        } label: {
            threadRowBody(thread)
        }
        .buttonStyle(.plain)
        .listRowBackground(selected ? Color.accentColor.opacity(0.14) : Color.clear)
    }

    private func threadRowBody(_ thread: ChannelThreadSummary) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            threadHeader(thread)
            Text(thread.secondaryId)
                .font(.caption2.monospaced())
                .foregroundStyle(.tertiary)
                .lineLimit(1)
                .help(thread.idTooltip)
            previewText(thread.lastText)
            threadBadges(thread)
        }
        .padding(.vertical, 4)
        .contentShape(Rectangle())
    }

    @ViewBuilder
    private func previewText(_ value: String?) -> some View {
        if let preview = value, !preview.isEmpty {
            Text(preview).font(.caption).foregroundStyle(.secondary).lineLimit(2)
        }
    }

    private func threadHeader(_ thread: ChannelThreadSummary) -> some View {
        HStack(spacing: 6) {
            if thread.hasOpenLive { liveDot }
            Text(thread.displayTitle).font(.callout.weight(.medium)).lineLimit(1)
            Spacer(minLength: 4)
            if let count = thread.messageCount { countPill(count) }
        }
    }

    private var liveDot: some View {
        Circle().fill(Color.accentColor).frame(width: 7, height: 7)
    }

    private func countPill(_ count: Int) -> some View {
        Text("\(count)")
            .font(.caption2.monospacedDigit())
            .foregroundStyle(.secondary)
            .padding(.horizontal, 6)
            .padding(.vertical, 1)
            .background(.quaternary, in: Capsule())
    }

    private func threadBadges(_ thread: ChannelThreadSummary) -> some View {
        HStack(spacing: 4) {
            if let live = thread.effectiveLiveStatus, live.isActive, let title = live.title {
                liveBadge(live, title: title)
            }
            if let sevText = ChannelStyle.severityBadgeText(thread) {
                let key = thread.isBlocked ? "blocked" : thread.highestSeverity
                badge(sevText, color: ChannelStyle.severityColor(key))
            }
            if let risks = thread.riskCount, risks > 0 {
                badge("\(risks) risk", color: .orange)
            }
            if store.isThreadMuted(thread) {
                badge("Muted", color: .secondary)
            } else if thread.isQuarantined {
                badge("Quarantined", color: .orange)
            }
        }
    }

    private func liveBadge(_ live: ChannelLiveStatus, title: String) -> some View {
        HStack(spacing: 3) {
            Circle().fill(Color.accentColor).frame(width: 5, height: 5)
            Text(liveText(title, live: live))
        }
        .font(.caption2)
        .foregroundStyle(Color.accentColor)
        .padding(.horizontal, 6)
        .padding(.vertical, 1)
        .background(Color.accentColor.opacity(0.14), in: Capsule())
        .workshopAnchor(component: "channels.liveBadge", scope: "channels", role: "status")
    }

    private func liveText(_ title: String, live: ChannelLiveStatus) -> String {
        [title, live.eta, ChannelTimelineHelper.elapsed(from: live.updatedAt)].compactMap { $0 }.joined(
            separator: " · ")
    }

    private func badge(_ text: String, color: Color) -> some View {
        Text(text)
            .font(.caption2)
            .lineLimit(1)
            .foregroundStyle(color)
            .padding(.horizontal, 6)
            .padding(.vertical, 1)
            .background(color.opacity(0.14), in: Capsule())
    }

    private var loadMoreButton: some View {
        Button {
            Task { await store.loadMoreThreads() }
        } label: {
            loadMoreLabel
        }
        .disabled(store.loadingThreads)
    }

    private var loadMoreLabel: some View {
        HStack {
            Spacer()
            Text(store.loadingThreads ? "Loading..." : "Load more").font(.caption)
            Spacer()
        }
    }
}
