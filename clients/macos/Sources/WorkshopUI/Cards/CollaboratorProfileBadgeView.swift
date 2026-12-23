import SwiftUI

public struct CollaboratorProfileBadgeView: View {
    public let role: String?
    public let pronoun: String?
    public init(role: String? = nil, pronoun: String? = nil) {
        self.role = role
        self.pronoun = pronoun
    }
    public var body: some View {
        let values = [role, pronoun].compactMap { $0 }.filter { !$0.isEmpty }
        if values.isEmpty {
            EmptyView()
        } else {
            Text(values.joined(separator: " · ")).font(.caption2).foregroundStyle(.secondary).padding(.horizontal, 6)
                .padding(.vertical, 3).background(.quaternary, in: Capsule())
        }
    }
}
