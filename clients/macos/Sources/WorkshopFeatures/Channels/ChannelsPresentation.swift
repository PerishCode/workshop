import SwiftUI
import WorkshopKit
import WorkshopUI

enum ChannelsPresentation {
    static func severityTone(_ severity: String?) -> CompactBadge.Tone {
        switch (severity ?? "").lowercased() {
        case "red", "critical", "high", "error", "blocked": .danger
        case "yellow", "medium", "warn", "warning": .warning
        case "green", "low", "info": .success
        default: .neutral
        }
    }

    static func riskFlagTone(_ flag: String) -> CompactBadge.Tone {
        let lower = flag.lowercased()
        if lower.hasPrefix("red:") || lower.contains("block") || lower.contains("suppression") {
            return .danger
        }
        if lower.hasPrefix("yellow:") || lower.contains("warn") {
            return .warning
        }
        return .neutral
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

    static func elapsed(from value: String?, now: Date = .now) -> String? {
        guard let value, let date = ISO8601DateFormatter().date(from: value) else { return nil }
        let seconds = max(0, Int(now.timeIntervalSince(date)))
        if seconds < 60 { return "\(seconds)s" }
        if seconds < 3600 { return "\(seconds / 60)m" }
        return "\(seconds / 3600)h"
    }

    static func prettyJSON(_ raw: String?) -> String {
        guard let raw else { return "No raw payload recorded." }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "No raw payload recorded." }
        guard
            let data = trimmed.data(using: .utf8),
            let object = try? JSONSerialization.jsonObject(with: data),
            let pretty = try? JSONSerialization.data(
                withJSONObject: object, options: [.prettyPrinted, .sortedKeys]
            ),
            let text = String(data: pretty, encoding: .utf8)
        else { return trimmed }
        return text
    }

    static func filteredThreads(
        _ threads: [ChannelThreadSummary],
        filter: ChannelThreadFilter
    ) -> [ChannelThreadSummary] {
        threads.filter { thread in
            switch filter {
            case .all: true
            case .risk: thread.hasRisk
            case .quarantined: thread.isQuarantined || thread.isMuted
            case .blocked: thread.isBlocked
            case .user: thread.hasUserActorValue
            }
        }
    }

    static func visibleTimeline(
        _ items: [ChannelTimelineItem],
        showEphemeral: Bool
    ) -> [ChannelTimelineItem] {
        showEphemeral ? items : items.filter { !$0.isEphemeralStatus }
    }
}
