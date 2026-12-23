import SwiftUI

public struct ActionButton: View {
    public enum Style: Sendable, Equatable {
        case primary
        case secondary
        case ghost
        case destructive
    }

    public let title: String
    public let icon: String?
    public let style: Style
    public let isLoading: Bool
    public let isDisabled: Bool
    public let action: () -> Void

    public init(
        _ title: String,
        icon: String? = nil,
        style: Style = .secondary,
        isLoading: Bool = false,
        isDisabled: Bool = false,
        action: @escaping () -> Void
    ) {
        self.title = title
        self.icon = icon
        self.style = style
        self.isLoading = isLoading
        self.isDisabled = isDisabled
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            buttonLabel
        }
        .buttonStyle(.plain)
        .disabled(isDisabled || isLoading)
        .opacity(isDisabled ? 0.45 : 1)
    }

    private var buttonLabel: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            leadingIcon
            Text(title)
                .font(WorkshopTokens.Typography.captionBold)
                .lineLimit(1)
        }
        .foregroundStyle(foregroundColor)
        .padding(.horizontal, WorkshopTokens.Spacing.sm + 2)
        .padding(.vertical, WorkshopTokens.Spacing.xs + 1)
        .background(backgroundColor, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm))
        .overlay(
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm)
                .strokeBorder(borderColor, lineWidth: borderWidth)
        )
    }

    @ViewBuilder
    private var leadingIcon: some View {
        if isLoading {
            ProgressView().controlSize(.mini)
        } else if let icon {
            Image(systemName: icon).font(.caption)
        }
    }

    private var foregroundColor: Color {
        switch style {
        case .primary: .white
        case .secondary: WorkshopTokens.Surface.textPrimary
        case .ghost: WorkshopTokens.Surface.textSecondary
        case .destructive: WorkshopTokens.Surface.danger
        }
    }

    private var backgroundColor: Color {
        switch style {
        case .primary: WorkshopTokens.Surface.accent
        case .secondary: WorkshopTokens.Surface.cardElevated
        case .ghost: .clear
        case .destructive: WorkshopTokens.Surface.dangerBackground
        }
    }

    private var borderColor: Color {
        switch style {
        case .primary: .clear
        case .secondary: WorkshopTokens.Surface.border
        case .ghost: .clear
        case .destructive: WorkshopTokens.Surface.danger.opacity(0.32)
        }
    }

    private var borderWidth: CGFloat {
        style == .primary || style == .ghost ? 0 : 1
    }
}
