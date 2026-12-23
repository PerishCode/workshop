import SwiftUI
import WorkshopKit
import WorkshopUI

public struct ChannelsInspectorFeatureView: View {
    @Environment(WorkshopContainer.self) private var container
    @Environment(\.workshopCopyAction) private var copyToClipboard
    @State private var technicalExpanded = false

    public init() {}

    public var body: some View {
        ScrollView { inspectorBody }
            .inspectorColumnWidth(min: 280, ideal: 340, max: 460)
            .uiAnchor(id: "channels.inspector", role: "inspector", label: "Channel inspector")
    }

    private var inspectorBody: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.md) {
            profileSection
            summarySection
            controlsSection
            technicalSection
            if let error = container.channels.lastError { Text(error).font(.caption).foregroundStyle(.red) }
        }
        .padding(WorkshopTokens.Spacing.md)
    }

    private var selectedItem: ChannelTimelineItem? {
        guard let id = container.channels.selectedItemId else { return nil }
        return container.channels.timeline.first { $0.id == id }
    }

    @ViewBuilder
    private var profileSection: some View {
        if let profile = container.channels.selectedThread?.peerProfile { profileCard(profile) }
    }

    private func profileCard(_ profile: PersonProfileSummary) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            Text("Collaborator").font(WorkshopTokens.Typography.headline)
            Text("@\(profile.handle) · \(profile.name)").font(.callout)
            CollaboratorProfileBadgeView(role: profile.role, pronoun: profile.pronoun)
            if !profile.normalizedDomains.isEmpty {
                Text(profile.normalizedDomains.joined(separator: " · ")).font(.caption).foregroundStyle(.secondary)
            }
            if let scope = profile.normalizedScope { Text(scope).font(.caption).foregroundStyle(.secondary) }
        }
        .help(profile.tooltipSummary)
    }

    @ViewBuilder
    private var summarySection: some View {
        if let item = selectedItem {
            summaryCard(item)
        } else {
            Text(ChannelsPresentation.emptySelectionHint).font(.caption).foregroundStyle(.secondary)
        }
    }

    private func summaryCard(_ item: ChannelTimelineItem) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            Text("Message details").font(WorkshopTokens.Typography.headline)
            summaryRow("Direction", ChannelsPresentation.directionLabel(item))
            summaryRow("When", item.createdAt ?? "Time unavailable")
            summaryRow("Outcome", ChannelsPresentation.deliveryLabel(item))
            if let badges = item.sealedSecrets { ForEach(badges) { sealedBadge($0) } }
            if let groupId = item.dispatchGroupId, !groupId.isEmpty { dispatchButton(groupId) }
        }
    }

    private func summaryRow(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            Text(label).font(.caption2).foregroundStyle(.secondary)
            Text(value).font(.callout).textSelection(.enabled)
        }
    }

    private var controlsSection: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            Text("Chat controls").font(WorkshopTokens.Typography.headline)
            Toggle(isOn: muteBinding) { controlLabel("Mute this chat", subtitle: muteSubtitle, action: muteAction) }
                .toggleStyle(.switch).disabled(container.channels.selectedChatId == nil)
                .uiAnchor(id: "channels.mute", role: "toggle", label: "Mute this chat")
            Toggle(isOn: pauseBinding) {
                controlLabel("Emergency stop bot", subtitle: emergencySubtitle, action: emergencyAction)
            }
            .toggleStyle(.switch)
            .uiAnchor(id: "channels.killswitch", role: "toggle", label: "Emergency stop bot")
        }
    }

    private func controlLabel(_ title: String, subtitle: String, action: String) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            Text(title).font(.callout)
            Text(subtitle).font(.caption2).foregroundStyle(.secondary)
            Text(action).font(.caption).foregroundStyle(.secondary)
        }
    }

    private var muteSubtitle: String {
        ChannelsPresentation.muteSubtitle(isMuted: container.channels.isSelectedThreadMuted)
    }
    private var muteAction: String {
        ChannelsPresentation.muteAction(isMuted: container.channels.isSelectedThreadMuted)
    }
    private var emergencySubtitle: String {
        ChannelsPresentation.emergencySubtitle(isPaused: container.channels.isPaused)
    }
    private var emergencyAction: String { ChannelsPresentation.emergencyAction(isPaused: container.channels.isPaused) }

    private var muteBinding: Binding<Bool> {
        Binding(
            get: { container.channels.isSelectedThreadMuted },
            set: { _ in Task { await container.channels.toggleMuteThread() } })
    }
    private var pauseBinding: Binding<Bool> {
        Binding(
            get: { container.channels.isPaused }, set: { _ in Task { await container.channels.toggleKillSwitch() } })
    }
    private var ephemeralBinding: Binding<Bool> {
        Binding(
            get: { container.channels.showEphemeralStatus },
            set: { _ in Task { await container.channels.toggleEphemeralStatus() } })
    }

    private var technicalSection: some View {
        DisclosureGroup(isExpanded: $technicalExpanded) {
            progressToggle
            if let item = selectedItem {
                technicalDetails(item)
            } else {
                Text(ChannelsPresentation.emptySelectionHint).font(.caption).foregroundStyle(.secondary)
            }
        } label: {
            Text("Technical details (Raw JSON)").font(WorkshopTokens.Typography.headline)
        }
        .uiAnchor(id: "channels.technical", role: "button", label: "Technical details (Raw JSON)")
    }

    private var progressToggle: some View {
        Toggle(isOn: ephemeralBinding) {
            VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
                Text("Show progress cards").font(.callout)
                Text("Include temporary 'in progress' status cards in the timeline").font(.caption2)
            }
        }
        .toggleStyle(.switch)
        .uiAnchor(id: "channels.ephemeralToggle", role: "toggle", label: "Show progress cards")
    }

    private func technicalDetails(_ item: ChannelTimelineItem) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            metaRow("ID", item.id)
            metaRow("Kind", item.kind)
            if let severity = item.severity { metaRow("Severity", severity) }
            if let rule = item.rule { metaRow("Rule", rule) }
            if let code = item.code { metaRow("Code", code) }
            rawHeader(item)
        }
    }

    private func rawHeader(_ item: ChannelTimelineItem) -> some View {
        let formatted = ChannelsPresentation.prettyJSON(item.rawPayloadJson)
        return VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            HStack {
                Text("Raw JSON").font(.callout)
                Spacer()
                Button("Copy") { copyToClipboard?(formatted) }.buttonStyle(.bordered).controlSize(.mini)
            }
            CodeBlockView(language: "json", code: formatted).frame(minHeight: 100, maxHeight: 280)
        }
    }

    private func metaRow(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            Text(label).font(.caption2).foregroundStyle(.secondary)
            Text(value).font(WorkshopTokens.Typography.monoSmall).textSelection(.enabled)
        }
    }

    private func sealedBadge(_ badge: SealedSecretBadge) -> some View {
        SealedSecretCapsuleView(
            key: badge.key, sha256Prefix: badge.sha256Prefix, expiresAt: badge.expiresAt, burned: badge.burned)
    }

    private func dispatchButton(_ groupId: String) -> some View {
        Button("Open Specialist Group ↗") { container.channels.onOpenDispatchGroup?(groupId) }.buttonStyle(.bordered)
            .controlSize(.small)
    }
}
