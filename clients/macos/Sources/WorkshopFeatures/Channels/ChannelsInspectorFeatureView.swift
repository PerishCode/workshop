import SwiftUI
import WorkshopKit
import WorkshopUI

public struct ChannelsInspectorFeatureView: View {
    @Environment(WorkshopContainer.self) private var container
    @Environment(\.workshopCopyAction) private var copyToClipboard

    public init() {}

    public var body: some View {
        ScrollView { inspectorBody }
            .inspectorColumnWidth(min: 280, ideal: 340, max: 460)
            .uiAnchor(id: "channels.inspector", role: "inspector", label: "Channel inspector")
    }

    private var inspectorBody: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.md) {
            profileSection
            safetySection
            SplitDivider()
            selectedItemSection
            if let error = container.channels.lastError {
                Text(error).font(.caption).foregroundStyle(.red)
            }
        }
        .padding(WorkshopTokens.Spacing.md)
    }

    private var selectedItem: ChannelTimelineItem? {
        guard let id = container.channels.selectedItemId else { return nil }
        return container.channels.timeline.first { $0.id == id }
    }

    @ViewBuilder
    private var profileSection: some View {
        if let profile = container.channels.selectedThread?.peerProfile {
            profileCard(profile)
        }
    }

    private func profileCard(_ profile: PersonProfileSummary) -> some View {
        let domains = profile.normalizedDomains
        let scope = profile.normalizedScope
        return VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            Text("Collaborator").font(WorkshopTokens.Typography.headline)
            Text("@\(profile.handle) · \(profile.name)").font(.callout)
            CollaboratorProfileBadgeView(role: profile.role, pronoun: profile.pronoun)
            if !domains.isEmpty {
                Text(domains.joined(separator: " · ")).font(.caption).foregroundStyle(.secondary)
            }
            if let scope { Text(scope).font(.caption).foregroundStyle(.secondary) }
        }
        .help(profile.tooltipSummary)
    }

    private var safetySection: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            Text("Safety Controls").font(WorkshopTokens.Typography.headline)
            muteToggle
            killSwitchToggle
            ephemeralToggle
        }
    }

    private var muteToggle: some View {
        Toggle(isOn: muteBinding) { muteLabel }
            .toggleStyle(.switch)
            .disabled(container.channels.selectedChatId == nil)
            .uiAnchor(id: "channels.mute", role: "toggle", label: "Mute thread")
    }

    private var muteLabel: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            Text("Mute / Quarantine Thread").font(.callout)
            Text(container.channels.isSelectedThreadMuted ? "Thread muted" : "Thread active")
                .font(.caption2).foregroundStyle(.secondary)
        }
    }

    private var muteBinding: Binding<Bool> {
        Binding(
            get: { container.channels.isSelectedThreadMuted },
            set: { _ in Task { await container.channels.toggleMuteThread() } }
        )
    }

    private var killSwitchToggle: some View {
        Toggle(isOn: pauseBinding) { killSwitchLabel }
            .toggleStyle(.switch)
            .tint(.red)
            .uiAnchor(id: "channels.killswitch", role: "toggle", label: "Channel outbound kill-switch")
    }

    private var killSwitchLabel: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            Text("Outbound Kill-Switch").font(.callout)
            Text(container.channels.isPaused ? "Paused (blocked)" : "Active (delivering)")
                .font(.caption2)
                .foregroundStyle(container.channels.isPaused ? Color.red : Color.secondary)
        }
    }

    private var pauseBinding: Binding<Bool> {
        Binding(
            get: { container.channels.isPaused },
            set: { _ in Task { await container.channels.toggleKillSwitch() } }
        )
    }

    private var ephemeralToggle: some View {
        Toggle(isOn: ephemeralBinding) { ephemeralLabel }
            .toggleStyle(.switch)
            .uiAnchor(id: "channels.ephemeralToggle", role: "toggle", label: "Show ephemeral status")
    }

    private var ephemeralLabel: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            Text("Show ephemeral status").font(.callout)
            Text("Include live progress cards in timeline").font(.caption2).foregroundStyle(.secondary)
        }
    }

    private var ephemeralBinding: Binding<Bool> {
        Binding(
            get: { container.channels.showEphemeralStatus },
            set: { _ in Task { await container.channels.toggleEphemeralStatus() } }
        )
    }

    @ViewBuilder
    private var selectedItemSection: some View {
        if let item = selectedItem {
            metadataSection(item)
            SplitDivider()
            rawSection(item)
        } else {
            Text("Select a message or event to inspect its raw JSON envelope.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    private func metadataSection(_ item: ChannelTimelineItem) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            Text("Metadata Envelope").font(WorkshopTokens.Typography.headline)
            metaRow("ID", item.id)
            metaRow("Kind", item.kind)
            if let severity = item.severity { metaRow("Severity", severity) }
            if let rule = item.rule { metaRow("Rule", rule) }
            if let code = item.code { metaRow("Code", code) }
            if let ts = item.createdAt { metaRow("Timestamp", ts) }
            if let groupId = item.dispatchGroupId, !groupId.isEmpty { dispatchButton(groupId) }
        }
    }

    private func dispatchButton(_ groupId: String) -> some View {
        Button("↗ Dispatch -> Group (\(groupId))") { container.channels.onOpenDispatchGroup?(groupId) }
            .buttonStyle(.bordered)
            .controlSize(.small)
    }

    private func metaRow(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            Text(label).font(.caption2).foregroundStyle(.secondary)
            Text(value).font(WorkshopTokens.Typography.monoSmall).textSelection(.enabled)
        }
    }

    private func rawSection(_ item: ChannelTimelineItem) -> some View {
        let formatted = ChannelsPresentation.prettyJSON(item.rawPayloadJson)
        return VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            rawHeader(formatted)
            if let badges = item.sealedSecrets { ForEach(badges) { sealedBadge($0) } }
            CodeBlockView(language: "json", code: formatted)
                .frame(minHeight: 160, maxHeight: 360)
        }
    }

    private func sealedBadge(_ badge: SealedSecretBadge) -> some View {
        SealedSecretCapsuleView(
            key: badge.key, sha256Prefix: badge.sha256Prefix, expiresAt: badge.expiresAt, burned: badge.burned)
    }

    private func rawHeader(_ formatted: String) -> some View {
        HStack {
            Text("Raw JSON").font(WorkshopTokens.Typography.headline)
            Spacer()
            Button("Copy") { copyToClipboard?(formatted) }.buttonStyle(.bordered).controlSize(.mini)
        }
    }
}
