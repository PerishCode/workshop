import SwiftUI

public struct LiveProgressBadgeView: View {
    public let label: String
    public let eta: String?
    public let elapsed: String?

    public init(label: String, eta: String? = nil, elapsed: String? = nil) {
        self.label = label
        self.eta = eta
        self.elapsed = elapsed
    }

    public var body: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs + 2) {
            StatusDot(.active, size: 6, pulsing: true)
            Text(label)
                .font(WorkshopTokens.Typography.captionBold)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .lineLimit(1)
            etaLabel
            elapsedLabel
        }
        .padding(.horizontal, WorkshopTokens.Spacing.sm)
        .padding(.vertical, WorkshopTokens.Spacing.xs)
        .background(WorkshopTokens.Surface.cardElevated, in: Capsule())
        .overlay(Capsule().strokeBorder(WorkshopTokens.Surface.border, lineWidth: 1))
    }

    @ViewBuilder
    private var etaLabel: some View {
        if let eta, !eta.isEmpty {
            Text("ETA \(eta)")
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .lineLimit(1)
        }
    }

    @ViewBuilder
    private var elapsedLabel: some View {
        if let elapsed, !elapsed.isEmpty {
            Text(elapsed)
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.textTertiary)
                .lineLimit(1)
        }
    }
}
