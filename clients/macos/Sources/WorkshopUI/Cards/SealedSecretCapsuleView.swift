import SwiftUI

public struct SealedSecretCapsuleView: View {
    public let key: String
    public let sha256Prefix: String
    public let expiresAt: String
    public let burned: Bool
    public init(key: String, sha256Prefix: String, expiresAt: String, burned: Bool) {
        self.key = key
        self.sha256Prefix = sha256Prefix
        self.expiresAt = expiresAt
        self.burned = burned
    }
    private var expiry: String {
        if burned { return "burned" }
        if expiresAt.count >= 16, expiresAt[expiresAt.index(expiresAt.startIndex, offsetBy: 10)] == "T" {
            let start = expiresAt.index(expiresAt.startIndex, offsetBy: 11)
            return "expires \(expiresAt[start...].prefix(5))"
        }
        return "expires \(expiresAt)"
    }
    public var body: some View {
        Text("SEALED ONE-TIME SECRET · \(key) · sha256:\(sha256Prefix)… · \(expiry)").font(
            .system(.caption2, design: .monospaced)
        ).foregroundStyle(burned ? .secondary : .primary).padding(.horizontal, 8).padding(.vertical, 5).background(
            (burned ? Color.secondary : Color.accentColor).opacity(0.12), in: Capsule())
    }
}
