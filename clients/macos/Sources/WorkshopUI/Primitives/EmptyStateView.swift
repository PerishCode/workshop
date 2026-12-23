import SwiftUI

public struct EmptyStateView: View {
    public let icon: String
    public let title: String
    public let message: String?
    public let actionTitle: String?
    public let onAction: (() -> Void)?

    public init(
        icon: String = "tray",
        title: String,
        message: String? = nil,
        actionTitle: String? = nil,
        onAction: (() -> Void)? = nil
    ) {
        self.icon = icon
        self.title = title
        self.message = message
        self.actionTitle = actionTitle
        self.onAction = onAction
    }

    public var body: some View {
        VStack(spacing: WorkshopTokens.Spacing.sm) {
            Image(systemName: icon)
                .font(.title2)
                .foregroundStyle(WorkshopTokens.Surface.textTertiary)
            Text(title)
                .font(WorkshopTokens.Typography.bodyMedium)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .multilineTextAlignment(.center)
            messageText
            actionControl
        }
        .padding(WorkshopTokens.Spacing.lg)
        .frame(maxWidth: .infinity)
    }

    @ViewBuilder
    private var messageText: some View {
        if let message, !message.isEmpty {
            Text(message)
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 320)
        }
    }

    @ViewBuilder
    private var actionControl: some View {
        if let actionTitle, let onAction {
            ActionButton(actionTitle, style: .secondary, action: onAction)
                .padding(.top, WorkshopTokens.Spacing.xs)
        }
    }
}
