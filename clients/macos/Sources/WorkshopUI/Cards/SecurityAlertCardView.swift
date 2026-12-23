import SwiftUI

public struct SecurityAlertCardView: View {
    public let summary: String
    public let severity: String
    public let rule: String?
    public let code: String?
    public let onInspectRaw: () -> Void

    public init(
        summary: String,
        severity: String,
        rule: String? = nil,
        code: String? = nil,
        onInspectRaw: @escaping () -> Void
    ) {
        self.summary = summary
        self.severity = severity
        self.rule = rule
        self.code = code
        self.onInspectRaw = onInspectRaw
    }

    public static func formattedRuleBadge(_ rule: String) -> String {
        "rule: \(rule.lowercased())"
    }

    public static func severityTone(_ severity: String) -> CompactBadge.Tone {
        switch severity.lowercased() {
        case "red", "critical", "high", "error", "blocked":
            .danger
        case "yellow", "medium", "warn", "warning":
            .warning
        case "green", "low", "info":
            .info
        default:
            .danger
        }
    }

    public var body: some View {
        let tone = Self.severityTone(severity)
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.sm) {
            headerRow(tone: tone)
            Text(summary)
                .font(WorkshopTokens.Typography.body)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(WorkshopTokens.Spacing.md)
        .background(tone.background, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md)
                .strokeBorder(tone.foreground.opacity(0.45), lineWidth: 1)
        )
    }

    private func headerRow(tone: CompactBadge.Tone) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            Image(systemName: "exclamationmark.shield.fill")
                .font(.caption)
                .foregroundStyle(tone.foreground)
            CompactBadge(severity.uppercased(), tone: tone)
            ruleBadge
            codeLabel
            Spacer(minLength: WorkshopTokens.Spacing.xs)
            inspectButton(tone: tone)
        }
    }

    @ViewBuilder
    private var ruleBadge: some View {
        if let rule, !rule.isEmpty {
            CompactBadge(Self.formattedRuleBadge(rule), tone: .neutral, monospaced: true)
        }
    }

    @ViewBuilder
    private var codeLabel: some View {
        if let code, !code.isEmpty {
            Text(code)
                .font(WorkshopTokens.Typography.monoSmall)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
                .lineLimit(1)
        }
    }

    private func inspectButton(tone: CompactBadge.Tone) -> some View {
        Button(action: onInspectRaw) {
            HStack(spacing: WorkshopTokens.Spacing.xs) {
                Image(systemName: "curlybraces").font(.caption2)
                Text("Raw JSON").font(WorkshopTokens.Typography.captionBold)
            }
            .foregroundStyle(tone.foreground)
        }
        .buttonStyle(.plain)
    }
}
