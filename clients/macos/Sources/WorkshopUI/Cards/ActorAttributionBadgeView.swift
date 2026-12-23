import SwiftUI

public struct ActorAttributionBadgeView: View {
    public static let userLabel = "Actor: User (Principal Delegated)"
    public static let botLabel = "Bot"
    public let isUser: Bool
    public let delegatedBy: String?

    public init(isUser: Bool, delegatedBy: String? = nil) {
        self.isUser = isUser
        self.delegatedBy = delegatedBy
    }

    public var body: some View {
        CompactBadge(label, tone: isUser ? .warning : .neutral)
            .help(helpText)
    }

    private var label: String {
        isUser ? Self.userLabel : Self.botLabel
    }

    private var helpText: String {
        guard isUser, let delegatedBy, !delegatedBy.isEmpty else { return label }
        return "Delegated by \(delegatedBy)"
    }
}
