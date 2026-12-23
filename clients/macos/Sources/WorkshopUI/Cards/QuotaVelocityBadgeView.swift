import SwiftUI

public struct QuotaVelocityItem: Sendable, Equatable, Identifiable {
    public let id: String
    public let providerLabel: String
    public let bucketLabel: String
    public let remainingPct: Double
    public let remainingLabel: String
    public let burnRateLabel: String?
    public let runwayLabel: String?
    public let status: String

    public init(
        id: String,
        providerLabel: String,
        bucketLabel: String,
        remainingPct: Double,
        remainingLabel: String,
        burnRateLabel: String? = nil,
        runwayLabel: String? = nil,
        status: String = "ok"
    ) {
        self.id = id
        self.providerLabel = providerLabel
        self.bucketLabel = bucketLabel
        self.remainingPct = remainingPct
        self.remainingLabel = remainingLabel
        self.burnRateLabel = burnRateLabel
        self.runwayLabel = runwayLabel
        self.status = status
    }
}

public struct QuotaVelocityBadgeView: View {
    public let item: QuotaVelocityItem

    public init(item: QuotaVelocityItem) {
        self.item = item
    }

    public var body: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            Text(item.providerLabel)
                .font(WorkshopTokens.Typography.captionBold)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
            CompactBadge(item.remainingLabel, tone: tone, monospaced: true)
            velocityLabels
        }
        .padding(.horizontal, WorkshopTokens.Spacing.sm)
        .padding(.vertical, WorkshopTokens.Spacing.xs)
        .background(WorkshopTokens.Surface.subtle, in: Capsule())
        .overlay(Capsule().strokeBorder(WorkshopTokens.Surface.border, lineWidth: 1))
        .help(tooltipText)
    }

    @ViewBuilder
    private var velocityLabels: some View {
        if let burnRateLabel = item.burnRateLabel {
            Text(burnRateLabel)
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
        }
        if let runwayLabel = item.runwayLabel {
            Text("~\(runwayLabel)")
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.textTertiary)
        }
    }

    private var tone: CompactBadge.Tone {
        if item.status == "error" || item.remainingPct < 15 { return .danger }
        if item.status == "stale" || item.remainingPct < 30 { return .warning }
        return .success
    }

    private var tooltipText: String {
        var parts = ["\(item.providerLabel) (\(item.bucketLabel)): \(item.remainingLabel) remaining"]
        if let burnRateLabel = item.burnRateLabel { parts.append("burn \(burnRateLabel)") }
        if let runwayLabel = item.runwayLabel { parts.append("runway ~\(runwayLabel)") }
        if item.status != "ok" { parts.append("status \(item.status)") }
        return parts.joined(separator: " · ")
    }
}
