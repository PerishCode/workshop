import SwiftUI

public enum WorkshopTokens {
    public enum Spacing {
        public static let xxs: CGFloat = 2
        public static let xs: CGFloat = 4
        public static let sm: CGFloat = 8
        public static let md: CGFloat = 12
        public static let lg: CGFloat = 16
        public static let xl: CGFloat = 20
    }

    public enum Radius {
        public static let sm: CGFloat = 4
        public static let md: CGFloat = 8
        public static let lg: CGFloat = 12
        public static let pill: CGFloat = 999
    }

    public enum Typography {
        public static let caption = Font.caption
        public static let captionBold = Font.caption.weight(.semibold)
        public static let body = Font.callout
        public static let bodyMedium = Font.callout.weight(.medium)
        public static let headline = Font.headline
        public static let title = Font.title3.weight(.semibold)
        public static let mono = Font.system(.callout, design: .monospaced)
        public static let monoSmall = Font.system(.caption, design: .monospaced)
    }

    public enum Surface {
        public static let textPrimary = Color.primary
        public static let textSecondary = Color.secondary
        public static let textTertiary = Color.secondary.opacity(0.68)

        public static let card = Color.primary.opacity(0.035)
        public static let cardElevated = Color.primary.opacity(0.06)
        public static let subtle = Color.secondary.opacity(0.08)
        public static let codeBackground = Color.primary.opacity(0.045)

        public static let divider = Color.secondary.opacity(0.18)
        public static let border = Color.secondary.opacity(0.22)
        public static let borderStrong = Color.secondary.opacity(0.36)

        public static let accent = Color.accentColor
        public static let accentBackground = Color.accentColor.opacity(0.12)

        public static let success = Color.green
        public static let successBackground = Color.green.opacity(0.12)

        public static let warning = Color.orange
        public static let warningBackground = Color.orange.opacity(0.12)

        public static let danger = Color.red
        public static let dangerBackground = Color.red.opacity(0.1)

        public static let info = Color.blue
        public static let infoBackground = Color.blue.opacity(0.12)

        public static let tokenKeyword = Color.purple
        public static let tokenString = Color.green
        public static let tokenNumber = Color.orange
        public static let tokenType = Color.teal
        public static let tokenComment = Color.secondary
        public static let tokenPunctuation = Color.secondary.opacity(0.8)

        public static let materialCard: Material = .regular
        public static let materialBar: Material = .bar
        public static let materialThin: Material = .thin
    }
}
