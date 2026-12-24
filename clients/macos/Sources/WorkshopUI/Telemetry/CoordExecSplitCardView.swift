import SwiftUI

public struct CoordExecSplitItem: Sendable, Equatable {
    public let hasData: Bool
    public let sourceLabel: String
    public let turnsCoordPct: Double
    public let billableCoordPct: Double
    public let quotaCoordPct: Double
    public let coordTurnsLabel: String
    public let execTurnsLabel: String
    public let coordBillableLabel: String
    public let execBillableLabel: String
    public let coordQuotaLabel: String
    public let execQuotaLabel: String

    public init(
        hasData: Bool,
        sourceLabel: String,
        turnsCoordPct: Double,
        billableCoordPct: Double,
        quotaCoordPct: Double,
        coordTurnsLabel: String,
        execTurnsLabel: String,
        coordBillableLabel: String,
        execBillableLabel: String,
        coordQuotaLabel: String,
        execQuotaLabel: String
    ) {
        self.hasData = hasData
        self.sourceLabel = sourceLabel
        self.turnsCoordPct = turnsCoordPct
        self.billableCoordPct = billableCoordPct
        self.quotaCoordPct = quotaCoordPct
        self.coordTurnsLabel = coordTurnsLabel
        self.execTurnsLabel = execTurnsLabel
        self.coordBillableLabel = coordBillableLabel
        self.execBillableLabel = execBillableLabel
        self.coordQuotaLabel = coordQuotaLabel
        self.execQuotaLabel = execQuotaLabel
    }
}

public struct CoordExecSplitCardView: View {
    public let item: CoordExecSplitItem

    public init(item: CoordExecSplitItem) {
        self.item = item
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            headerRow
            if item.hasData { metricRows } else { emptyCaption }
        }
        .padding(WorkshopTokens.Spacing.md)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md)
                .strokeBorder(WorkshopTokens.Surface.border, lineWidth: 1)
        )
    }

    @ViewBuilder
    private var metricRows: some View {
        metricRow(
            title: "Turns",
            coordPct: item.turnsCoordPct,
            coordValue: item.coordTurnsLabel,
            execValue: item.execTurnsLabel
        )
        metricRow(
            title: "Billable Tokens",
            coordPct: item.billableCoordPct,
            coordValue: item.coordBillableLabel,
            execValue: item.execBillableLabel
        )
        metricRow(
            title: "Est. Quota Units",
            coordPct: item.quotaCoordPct,
            coordValue: item.coordQuotaLabel,
            execValue: item.execQuotaLabel
        )
    }

    private var headerRow: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            Text("Coordination vs Execution")
                .font(WorkshopTokens.Typography.bodyMedium)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
            CompactBadge(item.sourceLabel, tone: .neutral, monospaced: true)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            legendDot("Coord", color: WorkshopTokens.Surface.warning)
            legendDot("Exec", color: WorkshopTokens.Surface.info)
        }
    }

    private func metricRow(title: String, coordPct: Double, coordValue: String, execValue: String) -> some View {
        let clamped = min(max(coordPct, 0), 100)
        return VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            metricHeader(title: title, coordPct: clamped, coordValue: coordValue, execValue: execValue)
            splitBar(coordPct: clamped)
        }
    }

    private func metricHeader(title: String, coordPct: Double, coordValue: String, execValue: String) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            Text(title)
                .font(WorkshopTokens.Typography.captionBold)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            Text(String(format: "Coord %.1f%% (%@)", coordPct, coordValue))
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.warning)
            Text("·").foregroundStyle(WorkshopTokens.Surface.textTertiary)
            Text(String(format: "Exec %.1f%% (%@)", 100 - coordPct, execValue))
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.info)
        }
    }

    private func splitBar(coordPct: Double) -> some View {
        GeometryReader { proxy in
            splitBarContent(coordPct: coordPct, width: max(0, proxy.size.width))
        }
        .frame(height: 8)
        .background(WorkshopTokens.Surface.subtle, in: Capsule())
    }

    private func splitBarContent(coordPct: Double, width: CGFloat) -> some View {
        let coordW = width * CGFloat(coordPct / 100.0)
        let execW = max(0, width - coordW)
        return HStack(spacing: 1) {
            if coordW > 0 {
                Rectangle().fill(WorkshopTokens.Surface.warning).frame(width: coordW, height: 8)
            }
            if execW > 0 {
                Rectangle().fill(WorkshopTokens.Surface.info).frame(width: execW, height: 8)
            }
        }
        .clipShape(Capsule())
    }

    private func legendDot(_ label: String, color: Color) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xxs) {
            Circle().fill(color).frame(width: 7, height: 7)
            Text(label)
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
        }
    }

    private var emptyCaption: some View {
        Text("Role split unavailable on pre-P-117A daemons.")
            .font(WorkshopTokens.Typography.caption)
            .foregroundStyle(WorkshopTokens.Surface.textTertiary)
    }
}
