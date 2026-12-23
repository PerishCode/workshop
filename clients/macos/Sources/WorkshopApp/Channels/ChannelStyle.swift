import SwiftUI
import WorkshopCore

enum ChannelStyle {
    static func severityColor(_ severity: String?) -> Color {
        switch (severity ?? "").lowercased() {
        case "red", "critical", "high", "error", "blocked":
            .red
        case "yellow", "medium", "warn", "warning":
            .orange
        case "green", "low", "info":
            .green
        default:
            .secondary
        }
    }

    static func riskFlagColor(_ flag: String) -> Color {
        let lower = flag.lowercased()
        if lower.hasPrefix("red:") || lower.contains("block") || lower.contains("suppression") {
            return .red
        }
        if lower.hasPrefix("yellow:") || lower.contains("warn") {
            return .orange
        }
        return .secondary
    }

    static func itemBorderColor(_ item: ChannelTimelineItem, selected: Bool) -> Color {
        if item.isSecurity { return .red.opacity(selected ? 0.9 : 0.55) }
        if selected { return .accentColor.opacity(0.85) }
        return .secondary.opacity(0.22)
    }

    static func itemBackgroundColor(_ item: ChannelTimelineItem) -> Color {
        if item.isSecurity { return .red.opacity(0.08) }
        if item.isOutbound { return .accentColor.opacity(0.06) }
        return .secondary.opacity(0.06)
    }

    static func kindSymbol(_ item: ChannelTimelineItem) -> String {
        if item.isSecurity { return "exclamationmark.shield.fill" }
        if item.isOutbound { return "arrow.up.right.circle" }
        return "arrow.down.left.circle"
    }

    static func kindLabel(_ item: ChannelTimelineItem) -> String {
        if item.isSecurity { return "Security" }
        if item.isOutbound { return item.isEphemeralStatus ? "Live Status" : "Outbound" }
        return "Inbound"
    }

    static func severityBadgeText(_ thread: ChannelThreadSummary) -> String? {
        if thread.isBlocked { return "Blocked" }
        if let severity = thread.highestSeverity, !severity.isEmpty {
            return severity.capitalized
        }
        if (thread.riskCount ?? 0) > 0 { return "Risk" }
        return nil
    }
}
