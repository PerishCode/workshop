import SwiftUI

public struct UsageBarItem: Sendable, Equatable, Identifiable {
    public let id: String
    public let harness: String
    public let model: String
    public let turns: Int64
    public let uncachedInput: Int64
    public let cached: Int64
    public let output: Int64
    public let total: Int64
    public let billable: Int64
    public let cacheHitPct: Double
    public let primaryLabel: String
    public let uncachedLabel: String
    public let cachedLabel: String
    public let outputLabel: String
    public let cacheHitLabel: String

    public init(
        id: String,
        harness: String,
        model: String,
        turns: Int64,
        uncachedInput: Int64,
        cached: Int64,
        output: Int64,
        total: Int64,
        billable: Int64,
        cacheHitPct: Double,
        primaryLabel: String,
        uncachedLabel: String,
        cachedLabel: String,
        outputLabel: String,
        cacheHitLabel: String
    ) {
        self.id = id
        self.harness = harness
        self.model = model
        self.turns = turns
        self.uncachedInput = uncachedInput
        self.cached = cached
        self.output = output
        self.total = total
        self.billable = billable
        self.cacheHitPct = cacheHitPct
        self.primaryLabel = primaryLabel
        self.uncachedLabel = uncachedLabel
        self.cachedLabel = cachedLabel
        self.outputLabel = outputLabel
        self.cacheHitLabel = cacheHitLabel
    }
}

public struct UsageBarCardView: View {
    public let item: UsageBarItem
    public let maxValue: Int64
    public let isBillableMode: Bool

    public init(item: UsageBarItem, maxValue: Int64, isBillableMode: Bool) {
        self.item = item
        self.maxValue = max(1, maxValue)
        self.isBillableMode = isBillableMode
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            headerRow
            stackedBar
            detailRow
        }
        .padding(WorkshopTokens.Spacing.sm)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .overlay(borderOverlay)
        .help(tooltipText)
    }

    private var headerRow: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            CompactBadge(item.harness, tone: .neutral, monospaced: true)
            Text(item.model)
                .font(WorkshopTokens.Typography.bodyMedium)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .lineLimit(1)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            Text(item.primaryLabel)
                .font(WorkshopTokens.Typography.mono)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
        }
    }

    private var stackedBar: some View {
        GeometryReader { proxy in
            barRow(totalWidth: max(0, proxy.size.width))
        }
        .frame(height: 8)
    }

    private func barRow(totalWidth: CGFloat) -> some View {
        let denom = Double(maxValue)
        let uncachedW = barWidth(value: item.uncachedInput, denom: denom, totalWidth: totalWidth)
        let outputW = barWidth(value: item.output, denom: denom, totalWidth: totalWidth)
        let cachedW = isBillableMode ? 0 : barWidth(value: item.cached, denom: denom, totalWidth: totalWidth)
        return HStack(spacing: 1) {
            segment(width: uncachedW, fill: WorkshopTokens.Surface.accent)
            segment(width: outputW, fill: WorkshopTokens.Surface.info)
            if !isBillableMode {
                cachedSegment(width: cachedW)
            }
            Spacer(minLength: 0)
        }
        .frame(height: 8)
        .background(WorkshopTokens.Surface.subtle, in: Capsule())
    }

    private var detailRow: some View {
        HStack(spacing: WorkshopTokens.Spacing.md) {
            legendLabel("Uncached", value: item.uncachedLabel, color: WorkshopTokens.Surface.accent)
            legendLabel("Output", value: item.outputLabel, color: WorkshopTokens.Surface.info)
            legendLabel("Cached", value: item.cachedLabel, color: WorkshopTokens.Surface.textTertiary)
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            Text("Hit \(item.cacheHitLabel)")
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
            Text("\(item.turns)t")
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.textTertiary)
        }
    }

    private func legendLabel(_ title: String, value: String, color: Color) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xxs) {
            Circle().fill(color).frame(width: 6, height: 6)
            Text("\(title) \(value)")
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
        }
    }

    private func segment(width: CGFloat, fill: Color) -> some View {
        RoundedRectangle(cornerRadius: 2)
            .fill(fill)
            .frame(width: width, height: 8)
    }

    private func cachedSegment(width: CGFloat) -> some View {
        RoundedRectangle(cornerRadius: 2)
            .fill(WorkshopTokens.Surface.border.opacity(0.45))
            .frame(width: width, height: 8)
    }

    private var borderOverlay: some View {
        RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md)
            .strokeBorder(WorkshopTokens.Surface.border, lineWidth: 1)
    }

    private func barWidth(value: Int64, denom: Double, totalWidth: CGFloat) -> CGFloat {
        guard value > 0, denom > 0, totalWidth > 0 else { return 0 }
        let scaled = CGFloat(Double(value) / denom) * totalWidth
        return min(totalWidth, max(3, scaled))
    }

    private var tooltipText: String {
        "\(item.harness):\(item.model) — Uncached \(item.uncachedLabel), Output \(item.outputLabel), Cached \(item.cachedLabel), Cache hit \(item.cacheHitLabel), Turns \(item.turns)"
    }
}
