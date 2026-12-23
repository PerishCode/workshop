import SwiftUI

public struct SectionHeader<Trailing: View>: View {
    public let title: String
    public let count: Int?
    public let icon: String?
    private let trailing: Trailing

    public init(
        _ title: String,
        count: Int? = nil,
        icon: String? = nil,
        @ViewBuilder trailing: () -> Trailing
    ) {
        self.title = title
        self.count = count
        self.icon = icon
        self.trailing = trailing()
    }

    public var body: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            leadingIcon
            Text(title)
                .font(WorkshopTokens.Typography.captionBold)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .textCase(.uppercase)
                .lineLimit(1)
            countBadge
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            trailing
        }
        .padding(.vertical, WorkshopTokens.Spacing.xxs)
    }

    @ViewBuilder
    private var leadingIcon: some View {
        if let icon {
            Image(systemName: icon)
                .font(.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
        }
    }

    @ViewBuilder
    private var countBadge: some View {
        if let count {
            CompactBadge(String(count), tone: .neutral, monospaced: true)
        }
    }
}

extension SectionHeader where Trailing == EmptyView {
    public init(_ title: String, count: Int? = nil, icon: String? = nil) {
        self.init(title, count: count, icon: icon) {
            EmptyView()
        }
    }
}
