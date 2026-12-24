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
    public let turnsShareLabel: String?
    public let rawLabel: String?
    public let billableShareLabel: String?
    public let quotaUnitsLabel: String?
    public let quotaShareLabel: String?
    public let quotaWeightLabel: String?
    public let coordExecLabel: String?
    public let barFraction: Double?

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
        cacheHitLabel: String,
        turnsShareLabel: String? = nil,
        rawLabel: String? = nil,
        billableShareLabel: String? = nil,
        quotaUnitsLabel: String? = nil,
        quotaShareLabel: String? = nil,
        quotaWeightLabel: String? = nil,
        coordExecLabel: String? = nil,
        barFraction: Double? = nil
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
        self.turnsShareLabel = turnsShareLabel
        self.rawLabel = rawLabel
        self.billableShareLabel = billableShareLabel
        self.quotaUnitsLabel = quotaUnitsLabel
        self.quotaShareLabel = quotaShareLabel
        self.quotaWeightLabel = quotaWeightLabel
        self.coordExecLabel = coordExecLabel
        self.barFraction = barFraction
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
            if hasShareStrip {
                shareStrip
            }
        }
        .padding(WorkshopTokens.Spacing.sm)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .overlay(borderOverlay)
        .help(tooltipText)
    }

    private var headerRow: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            CompactBadge(harnessLabel, tone: .neutral, monospaced: true)
            Text(item.model)
                .font(WorkshopTokens.Typography.bodyMedium)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .lineLimit(1)
            if let weight = item.quotaWeightLabel {
                CompactBadge(weight, tone: weightTone(weight), monospaced: true)
            }
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            Text(item.primaryLabel)
                .font(WorkshopTokens.Typography.mono)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
        }
    }

    private func weightTone(_ label: String) -> CompactBadge.Tone {
        if label == "25x" || label == "15x" { return .warning }
        if label == "3x" || label == "5x" { return .info }
        return .neutral
    }

    private var stackedBar: some View {
        GeometryReader { proxy in
            if let fraction = item.barFraction {
                singleBarRow(fraction: fraction, totalWidth: max(0, proxy.size.width))
            } else {
                barRow(totalWidth: max(0, proxy.size.width))
            }
        }
        .frame(height: 8)
    }

    private func singleBarRow(fraction: Double, totalWidth: CGFloat) -> some View {
        let clamped = min(max(fraction, 0), 1)
        let width = clamped > 0 ? min(totalWidth, max(3, totalWidth * CGFloat(clamped))) : 0
        return HStack(spacing: 0) {
            segment(width: width, fill: WorkshopTokens.Surface.accent)
            Spacer(minLength: 0)
        }
        .frame(height: 8)
        .background(WorkshopTokens.Surface.subtle, in: Capsule())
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

    private var hasShareStrip: Bool {
        item.turnsShareLabel != nil || item.quotaShareLabel != nil || item.coordExecLabel != nil
    }

    private var shareStrip: some View {
        HStack(spacing: WorkshopTokens.Spacing.sm) {
            if let turnsShare = item.turnsShareLabel {
                shareBadge("Turns", turnsShare)
            }
            if let raw = item.rawLabel {
                shareBadge("Raw", raw)
            }
            shareBadge("Cache", item.cacheHitLabel)
            if let billShare = item.billableShareLabel {
                shareBadge("Billable", billShare)
            }
            if let qUnits = item.quotaUnitsLabel, let qShare = item.quotaShareLabel {
                shareBadge("Quota", "\(qUnits) (\(qShare))")
            }
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            if let split = item.coordExecLabel {
                CompactBadge(split, tone: .info, monospaced: true)
            }
        }
    }

    private func shareBadge(_ label: String, _ value: String) -> some View {
        Text("\(label) \(value)")
            .font(WorkshopTokens.Typography.monoSmall)
            .foregroundStyle(WorkshopTokens.Surface.textSecondary)
            .lineLimit(1)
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
        "\(harnessLabel):\(item.model) — Uncached \(item.uncachedLabel), Output \(item.outputLabel), Cached \(item.cachedLabel), Cache hit \(item.cacheHitLabel), Turns \(item.turns)"
    }

    private var harnessLabel: String {
        item.harness.lowercased() == "pi" ? "Lathe" : item.harness
    }
}
