import SwiftUI
import WorkshopKit
import WorkshopUI

enum ChannelsPresentation {
    static let emptySelectionHint = "Select any message to inspect details."

    static func directionLabel(_ item: ChannelTimelineItem) -> String {
        if !item.isOutbound { return "Incoming" }
        if item.effectiveActorKind == "user" {
            return item.delegatedBy.map { "User-Delegated Reply · delegated by \($0)" } ?? "User-Delegated Reply"
        }
        return "Bot Reply"
    }

    static func deliveryLabel(_ item: ChannelTimelineItem) -> String {
        if let disposition = item.disposition, !disposition.isEmpty {
            return disposition.replacingOccurrences(of: "_", with: " ").capitalized
        }
        if item.isSecurity { return "Security event recorded" }
        return item.isOutbound ? "Reply delivered" : "Message received"
    }

    static func muteTitle(isMuted: Bool) -> String { "Mute this chat" }

    static func muteSubtitle(isMuted: Bool) -> String {
        isMuted ? "Muted — incoming messages in this chat are ignored." : "Bot replies normally in this chat."
    }

    static func muteAction(isMuted: Bool) -> String { isMuted ? "Unmute chat" : "Mute chat" }

    static func emergencySubtitle(isPaused: Bool) -> String {
        isPaused
            ? "All outgoing replies from this bot are paused."
            : "Applies to all chats on this bot. Click to stop all outgoing replies immediately."
    }

    static func emergencyAction(isPaused: Bool) -> String { isPaused ? "Resume replies" : "Stop all replies" }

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
        if item.isSecurity { return "shield.lefthalf.filled" }
        if item.isOutbound { return "cpu" }
        return "arrow.down.left"
    }

    static func threadSymbol(_ thread: ChannelThreadSummary) -> String {
        thread.isGroup ? "person.2" : "person"
    }

    static func shortTimestamp(_ value: String?) -> String? {
        ChannelTimelineHelper.shortTimestamp(value)
    }

    static func threadTooltip(_ thread: ChannelThreadSummary) -> String {
        if let profile = thread.peerProfile?.tooltipSummary, !profile.isEmpty {
            return "\(profile) · \(thread.idTooltip)"
        }
        return thread.idTooltip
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
        filter: ChannelThreadFilter,
        query: String = "",
        tag: String? = nil,
        mutedChatIds: Set<String> = []
    ) -> [ChannelThreadSummary] {
        ChannelTimelineHelper.filterThreads(
            threads,
            by: filter,
            query: query,
            tag: tag,
            mutedChatIds: mutedChatIds
        )
    }

    static func visibleTimeline(
        _ items: [ChannelTimelineItem],
        showEphemeral: Bool
    ) -> [ChannelTimelineItem] {
        showEphemeral ? items : items.filter { !$0.isEphemeralStatus }
    }
}
