import AppKit
import SwiftUI
import WorkshopCore

struct ChannelInspectorView: View {
    @EnvironmentObject private var store: WorkbenchStore

    var body: some View {
        ScrollView { inspectorContent }
            .inspectorColumnWidth(min: 280, ideal: 340, max: 460)
            .workshopAnchor(component: "channels.inspector", scope: "channels", role: "inspector")
    }

    private var inspectorContent: some View {
        VStack(alignment: .leading, spacing: 14) {
            safetySection
            Divider()
            selectedItemSection
            errorBanner
        }
        .padding(12)
    }

    @ViewBuilder
    private var selectedItemSection: some View {
        if let item = store.selectedChannelItem {
            metadataSection(item)
            Divider()
            rawSection(item)
        } else {
            Text("Select a message or event to inspect its raw JSON envelope.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    @ViewBuilder
    private var errorBanner: some View {
        if let error = store.lastError {
            Text(error).font(.caption).foregroundStyle(.red)
        }
    }

    private var safetySection: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Safety Controls").font(.headline)
            muteControl
            killSwitchControl
            ephemeralToggleControl
        }
    }

    private var ephemeralToggleControl: some View {
        Toggle(isOn: ephemeralBinding) {
            VStack(alignment: .leading, spacing: 1) {
                Text("Show ephemeral status").font(.callout)
                Text("Include live progress cards in timeline").font(.caption2).foregroundStyle(.secondary)
            }
        }
        .toggleStyle(.switch)
        .workshopAnchor(
            component: "channels.ephemeralToggle",
            scope: "channels",
            role: "toggle",
            label: "Show ephemeral status"
        )
    }

    private var ephemeralBinding: Binding<Bool> {
        Binding(
            get: { store.showEphemeralStatus },
            set: { next in Task { await store.setShowEphemeralStatus(next) } }
        )
    }

    @ViewBuilder
    private var muteControl: some View {
        if let thread = store.selectedThread {
            Toggle(isOn: muteBinding(thread)) { muteLabel(thread) }
                .toggleStyle(.switch)
                .workshopAnchor(component: "channels.mute", scope: "channels", role: "toggle", label: "Mute thread")
        } else {
            Text("No thread selected")
                .font(.caption)
                .foregroundStyle(.secondary)
                .workshopAnchor(component: "channels.mute", scope: "channels", role: "toggle", label: "Mute thread")
        }
    }

    private func muteLabel(_ thread: ChannelThreadSummary) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text("Mute / Quarantine Thread").font(.callout)
            Text(thread.displayTitle)
                .font(.caption2)
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .help(thread.idTooltip)
        }
    }

    private func muteBinding(_ thread: ChannelThreadSummary) -> Binding<Bool> {
        Binding(
            get: { store.isThreadMuted(thread) },
            set: { _ in Task { await store.toggleMuteThread(thread) } }
        )
    }

    @ViewBuilder
    private var killSwitchControl: some View {
        if let channel = store.selectedChannel {
            killSwitchToggle(channel)
        } else {
            emptyKillSwitchLabel
        }
    }

    private func killSwitchToggle(_ channel: ChannelRecord) -> some View {
        Toggle(isOn: pauseBinding(channel)) { killSwitchLabel(channel) }
            .toggleStyle(.switch)
            .tint(.red)
            .workshopAnchor(
                component: "channels.killswitch",
                scope: "channels",
                role: "toggle",
                label: "Channel outbound kill-switch"
            )
    }

    private func killSwitchLabel(_ channel: ChannelRecord) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text("Outbound Kill-Switch").font(.callout)
            Text(channel.isPaused ? "Paused (blocked)" : "Active (delivering)")
                .font(.caption2)
                .foregroundStyle(channel.isPaused ? Color.red : Color.secondary)
        }
    }

    private var emptyKillSwitchLabel: some View {
        Text("No channel selected")
            .font(.caption)
            .foregroundStyle(.secondary)
            .workshopAnchor(
                component: "channels.killswitch",
                scope: "channels",
                role: "toggle",
                label: "Channel outbound kill-switch"
            )
    }

    private func pauseBinding(_ channel: ChannelRecord) -> Binding<Bool> {
        Binding(
            get: { channel.isPaused },
            set: { _ in Task { await store.toggleChannelPause(channel) } }
        )
    }

    private func metadataSection(_ item: ChannelTimelineItem) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Metadata Envelope").font(.headline)
            metaRow("ID", item.id)
            metaRow("Kind", item.kind)
            if let source = item.source { metaRow("Source", source) }
            if let msgType = item.msgType { metaRow("Type", msgType) }
            if let disp = item.disposition { metaRow("Disposition", disp) }
            if let ext = item.externalId { metaRow("External ID", ext) }
            if let sev = item.severity { metaRow("Severity", sev) }
            if let kind = item.eventKind { metaRow("Event Kind", kind) }
            if let code = item.code { metaRow("Code", code) }
            if let ref = item.sourceRef { metaRow("Source Ref", ref) }
            if let ts = item.createdAt { metaRow("Timestamp", ts) }
            if !item.riskFlags.isEmpty { metaRow("Risk Flags", item.riskFlags.joined(separator: ", ")) }
            if let groupId = item.dispatchGroupId, !groupId.isEmpty { dispatchLink(groupId) }
        }
    }

    private func dispatchLink(_ groupId: String) -> some View {
        Button("↗ Dispatch -> Group (\(groupId))") {
            Task { await store.openDispatchGroup(groupId) }
        }
        .buttonStyle(.bordered)
        .controlSize(.small)
    }

    private func metaRow(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label).font(.caption2).foregroundStyle(.secondary)
            Text(value).font(.caption.monospaced()).textSelection(.enabled)
        }
    }

    private func rawSection(_ item: ChannelTimelineItem) -> some View {
        let formatted = ChannelJSON.pretty(item.rawPayloadJson)
        return VStack(alignment: .leading, spacing: 6) {
            rawHeader(formatted)
            rawScroll(formatted)
        }
    }

    private func rawHeader(_ formatted: String) -> some View {
        HStack {
            Text("Raw JSON").font(.headline)
            Spacer()
            Button("Copy") { copyRaw(formatted) }.buttonStyle(.bordered).controlSize(.mini)
        }
    }

    private func rawScroll(_ formatted: String) -> some View {
        ScrollView([.vertical, .horizontal], showsIndicators: true) {
            Text(formatted)
                .font(.caption.monospaced())
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(8)
        }
        .frame(minHeight: 160, maxHeight: 360)
        .background(.quaternary.opacity(0.6), in: RoundedRectangle(cornerRadius: 6))
    }

    private func copyRaw(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
}
