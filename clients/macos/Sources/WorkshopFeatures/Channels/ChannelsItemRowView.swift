import SwiftUI
import WorkshopKit
import WorkshopUI

public struct ChannelsItemRowView: View {
    @Environment(WorkshopContainer.self) private var container
    let item: ChannelTimelineItem
    @State private var localRawOverride: Bool?
    @State private var stagesExpanded = false

    public init(item: ChannelTimelineItem) {
        self.item = item
    }

    private var isSelected: Bool {
        container.channels.selectedItemId == item.id
    }

    private var isRaw: Bool {
        localRawOverride ?? container.channels.isRawMode
    }

    public var body: some View {
        Group {
            if item.isSecurity && !isRaw {
                securityBody
            } else {
                standardBody
            }
        }
        .contentShape(RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .onTapGesture { container.channels.selectedItemId = item.id }
    }

    private var securityBody: some View {
        SecurityAlertCardView(
            summary: item.displayText,
            severity: item.severity ?? "high",
            rule: item.rule,
            code: item.code,
            onInspectRaw: {
                container.channels.selectedItemId = item.id
                localRawOverride = true
            }
        )
    }

    private var standardBody: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            headerRow
            flagRow
            contentBody
            sealedSecrets
            footerRow
            if stagesExpanded && !item.liveStages.isEmpty {
                stageHistory
            }
        }
        .padding(WorkshopTokens.Spacing.sm)
        .background(backgroundFill, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md)
                .stroke(borderColor, lineWidth: isSelected ? 1.5 : 1)
        )
    }

    private var headerRow: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            headerIdentity
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            headerControls
        }
        .help(item.idTooltip)
    }

    @ViewBuilder
    private var headerIdentity: some View {
        Image(systemName: ChannelsPresentation.kindSymbol(item))
            .font(.caption)
            .foregroundStyle(item.isSecurity ? Color.red : Color.secondary)
        Text(item.authorLabel)
            .font(.caption.weight(.semibold))
            .foregroundStyle(item.isSecurity ? Color.red : Color.primary)
            .lineLimit(1)
        if let profile = item.senderProfile {
            CollaboratorProfileBadgeView(role: profile.role, pronoun: profile.pronoun)
        }
        if item.isOutbound && item.effectiveActorKind == "user" {
            ActorAttributionBadgeView(isUser: true, delegatedBy: item.delegatedBy)
        }
        if let live = item.liveStatus, live.isActive, let title = live.title {
            LiveProgressBadgeView(
                label: title,
                eta: live.eta,
                elapsed: ChannelsPresentation.elapsed(from: live.updatedAt ?? item.createdAt)
            )
        }
    }

    @ViewBuilder
    private var headerControls: some View {
        if !item.liveStages.isEmpty {
            Button(stagesExpanded ? "Hide stages" : "\(item.liveStages.count) stages") {
                stagesExpanded.toggle()
            }
            .buttonStyle(.bordered)
            .controlSize(.mini)
        }
        if let shortTime = ChannelsPresentation.shortTimestamp(item.createdAt) {
            Text(shortTime)
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(.tertiary)
                .lineLimit(1)
                .help(item.createdAt ?? "")
        }
        Button(isRaw ? "Rendered" : "Raw") {
            container.channels.selectedItemId = item.id
            localRawOverride = !isRaw
        }
        .buttonStyle(.bordered)
        .controlSize(.mini)
    }

    @ViewBuilder
    private var flagRow: some View {
        let flags = ChannelTimelineHelper.highSignalFlags(for: item)
        let abnormal = ChannelTimelineHelper.abnormalDisposition(for: item)
        if !flags.isEmpty || abnormal != nil {
            ScrollView(.horizontal, showsIndicators: false) { flagPills(flags: flags, abnormal: abnormal) }
        }
    }

    private func flagPills(flags: [String], abnormal: String?) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            if let disp = abnormal {
                CompactBadge(disp, tone: disp.lowercased() == "quarantined" ? .warning : .danger)
            }
            ForEach(flags, id: \.self) { flag in
                CompactBadge(flag, tone: ChannelsPresentation.riskFlagTone(flag))
            }
        }
    }

    @ViewBuilder
    private var contentBody: some View {
        if isRaw {
            CodeBlockView(language: "json", code: ChannelsPresentation.prettyJSON(item.rawPayloadJson))
        } else {
            StreamingMarkdownView(markdown: item.displayText)
        }
    }

    @ViewBuilder
    private var sealedSecrets: some View {
        if let badges = item.sealedSecrets {
            ForEach(badges) { sealedBadge($0) }
        }
    }

    private func sealedBadge(_ badge: SealedSecretBadge) -> some View {
        SealedSecretCapsuleView(
            key: badge.key,
            sha256Prefix: badge.sha256Prefix,
            expiresAt: badge.expiresAt,
            burned: badge.burned
        )
    }

    @ViewBuilder
    private var footerRow: some View {
        if let groupId = item.dispatchGroupId, !groupId.isEmpty {
            HStack {
                dispatchButton(groupId)
                Spacer()
            }
        }
    }

    private func dispatchButton(_ groupId: String) -> some View {
        Button("↗ Open Group") { container.channels.onOpenDispatchGroup?(groupId) }
            .buttonStyle(.bordered)
            .controlSize(.mini)
    }

    private var stageHistory: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            ForEach(Array(item.liveStages.enumerated()), id: \.offset) { index, stage in
                stageRow(index: index, stage: stage)
            }
        }
        .padding(.leading, WorkshopTokens.Spacing.sm)
    }

    private func stageRow(index: Int, stage: String) -> some View {
        HStack(alignment: .top, spacing: WorkshopTokens.Spacing.xs) {
            Text("#\(index + 1)").font(WorkshopTokens.Typography.monoSmall).foregroundStyle(.tertiary)
            Text(stage).font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
            Spacer()
        }
        .padding(WorkshopTokens.Spacing.xs)
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm))
    }

    private var backgroundFill: Color {
        if item.isSecurity { return WorkshopTokens.Surface.dangerBackground }
        if item.isOutbound { return WorkshopTokens.Surface.accentBackground }
        return WorkshopTokens.Surface.card
    }

    private var borderColor: Color {
        if item.isSecurity { return .red.opacity(isSelected ? 0.9 : 0.5) }
        if isSelected { return .accentColor.opacity(0.85) }
        return WorkshopTokens.Surface.border
    }
}
