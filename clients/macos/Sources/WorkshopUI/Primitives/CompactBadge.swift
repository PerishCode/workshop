import SwiftUI

public struct CompactBadge: View {
    public enum Tone: Sendable, Equatable {
        case neutral
        case accent
        case success
        case warning
        case danger
        case info

        public var foreground: Color {
            switch self {
            case .neutral: WorkshopTokens.Surface.textSecondary
            case .accent: WorkshopTokens.Surface.accent
            case .success: WorkshopTokens.Surface.success
            case .warning: WorkshopTokens.Surface.warning
            case .danger: WorkshopTokens.Surface.danger
            case .info: WorkshopTokens.Surface.info
            }
        }

        public var background: Color {
            switch self {
            case .neutral: WorkshopTokens.Surface.subtle
            case .accent: WorkshopTokens.Surface.accentBackground
            case .success: WorkshopTokens.Surface.successBackground
            case .warning: WorkshopTokens.Surface.warningBackground
            case .danger: WorkshopTokens.Surface.dangerBackground
            case .info: WorkshopTokens.Surface.infoBackground
            }
        }
    }

    public let text: String
    public let tone: Tone
    public let icon: String?
    public let monospaced: Bool

    public init(_ text: String, tone: Tone = .neutral, icon: String? = nil, monospaced: Bool = false) {
        self.text = text
        self.tone = tone
        self.icon = icon
        self.monospaced = monospaced
    }

    public var body: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            badgeIcon
            Text(text)
                .font(monospaced ? WorkshopTokens.Typography.monoSmall : WorkshopTokens.Typography.captionBold)
                .lineLimit(1)
        }
        .foregroundStyle(tone.foreground)
        .padding(.horizontal, WorkshopTokens.Spacing.sm)
        .padding(.vertical, WorkshopTokens.Spacing.xxs)
        .background(tone.background, in: Capsule())
    }

    @ViewBuilder
    private var badgeIcon: some View {
        if let icon {
            Image(systemName: icon).font(.caption2)
        }
    }
}
