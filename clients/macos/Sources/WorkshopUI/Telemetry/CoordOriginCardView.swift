import SwiftUI

public struct OriginRelayItem: Sendable, Equatable, Identifiable {
    public let id: String
    public let label: String
    public let turnsLabel: String
    public let billableLabel: String
    public let shareLabel: String
    public let shareFraction: Double
    public let relayLabel: String?
    public let relayPct: Double
    public let relayTooltip: String

    public init(
        id: String,
        label: String,
        turnsLabel: String,
        billableLabel: String,
        shareLabel: String,
        shareFraction: Double,
        relayLabel: String?,
        relayPct: Double,
        relayTooltip: String
    ) {
        self.id = id
        self.label = label
        self.turnsLabel = turnsLabel
        self.billableLabel = billableLabel
        self.shareLabel = shareLabel
        self.shareFraction = shareFraction
        self.relayLabel = relayLabel
        self.relayPct = relayPct
        self.relayTooltip = relayTooltip
    }
}

public struct CoordOriginCardView: View {
    public let items: [OriginRelayItem]

    public init(items: [OriginRelayItem]) {
        self.items = items
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            headerRow
            if items.isEmpty {
                emptyCaption
            } else {
                ForEach(items) { originRow($0) }
            }
        }
        .padding(WorkshopTokens.Spacing.md)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md)
                .strokeBorder(WorkshopTokens.Surface.border, lineWidth: 1)
        )
    }

    private var headerRow: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            Text("Coordination Trigger Origins")
                .font(WorkshopTokens.Typography.bodyMedium)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            Text("Sorted by billable tokens · 0/1-tool relay rate")
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textTertiary)
        }
    }

    private func originRow(_ item: OriginRelayItem) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            originHeader(item)
            shareBar(fraction: item.shareFraction)
        }
        .help(item.relayTooltip)
    }

    private func originHeader(_ item: OriginRelayItem) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            CompactBadge(item.label, tone: .neutral, monospaced: true)
            Text(item.turnsLabel)
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            Text("\(item.billableLabel) (\(item.shareLabel))")
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
            relayBadge(item)
        }
    }

    @ViewBuilder
    private func relayBadge(_ item: OriginRelayItem) -> some View {
        if let label = item.relayLabel {
            CompactBadge("0/1-tool \(label)", tone: relayTone(item.relayPct), monospaced: true)
        }
    }

    private func relayTone(_ pct: Double) -> CompactBadge.Tone {
        if pct >= 75 { return .danger }
        if pct >= 50 { return .warning }
        return .neutral
    }

    private func shareBar(fraction: Double) -> some View {
        GeometryReader { proxy in
            barFill(fraction: fraction, totalWidth: max(0, proxy.size.width))
        }
        .frame(height: 6)
        .background(WorkshopTokens.Surface.subtle, in: Capsule())
    }

    private func barFill(fraction: Double, totalWidth: CGFloat) -> some View {
        let clamped = min(max(fraction, 0), 1)
        let width = totalWidth * CGFloat(clamped)
        return HStack(spacing: 0) {
            if width > 0 {
                Capsule().fill(WorkshopTokens.Surface.accent).frame(width: width, height: 6)
            }
            Spacer(minLength: 0)
        }
    }

    private var emptyCaption: some View {
        Text("No coordination origin breakdown reported yet (requires P-117A daemon telemetry).")
            .font(WorkshopTokens.Typography.caption)
            .foregroundStyle(WorkshopTokens.Surface.textTertiary)
    }
}
