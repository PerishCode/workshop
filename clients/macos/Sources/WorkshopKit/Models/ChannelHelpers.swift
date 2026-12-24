import Foundation

public enum ChannelJSON {
    public static func rule(from raw: String?) -> String? {
        guard let raw, let data = raw.data(using: .utf8),
            let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let rule = object["rule"] as? String
        else { return nil }
        return ChannelTimelineHelper.trimmed(rule)
    }

    public static func decodeRaw<K: CodingKey>(
        from container: KeyedDecodingContainer<K>,
        forKey key: K
    ) -> String? {
        if let text = try? container.decodeIfPresent(String.self, forKey: key) {
            return text
        }
        guard let value = try? container.decodeIfPresent(JSONValue.self, forKey: key), value != .null else {
            return nil
        }
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        return (try? encoder.encode(value)).map { String(decoding: $0, as: UTF8.self) }
    }

    public static func pretty(_ raw: String?) -> String {
        guard let raw, ChannelTimelineHelper.trimmed(raw) != nil else {
            return "No raw payload recorded."
        }
        guard
            let data = raw.data(using: .utf8),
            let object = try? JSONSerialization.jsonObject(with: data),
            let prettyData = try? JSONSerialization.data(
                withJSONObject: object, options: [.prettyPrinted, .sortedKeys]
            ),
            let formatted = String(data: prettyData, encoding: .utf8)
        else {
            return raw
        }
        return formatted
    }
}

public struct ChannelMetricSummary: Sendable, Equatable {
    public let label: String
    public let value: String
    public let detail: String
    public let isWarning: Bool

    public init(label: String, value: String, detail: String, isWarning: Bool = false) {
        self.label = label
        self.value = value
        self.detail = detail
        self.isWarning = isWarning
    }
}

public enum ChannelMetricPresentation {
    public static func inbound(_ metrics: ChannelMetricRecord) -> ChannelMetricSummary {
        let funnel = metrics.funnel
        return ChannelMetricSummary(
            label: "Inbound Messages", value: String(funnel.resolvedAdmitted),
            detail: String(funnel.resolvedFiltered) + " filtered · " + String(funnel.resolvedDropped) + " dropped",
            isWarning: funnel.resolvedDropped > 0)
    }

    public static func outbound(_ metrics: ChannelMetricRecord) -> ChannelMetricSummary {
        let deliveries = metrics.deliveries
        let replies = deliveries.messageApplied ?? deliveries.applied
        let live = deliveries.ephemeralApplied ?? 0
        let failed = deliveries.messageFailed ?? deliveries.failed
        let pending = deliveries.messagePending ?? deliveries.pending
        let unknown = deliveries.messageUnknown ?? deliveries.unknown
        let state =
            failed > 0
            ? String(failed) + " failed"
            : pending > 0
                ? String(pending) + " pending" : unknown > 0 ? String(unknown) + " unknown" : "No formal failures"
        return ChannelMetricSummary(
            label: "Outbound Replies", value: String(replies), detail: String(live) + " live-card updates · " + state,
            isWarning: failed > 0 || pending > 0 || unknown > 0)
    }

    public static func cost(_ metrics: ChannelMetricRecord) -> ChannelMetricSummary {
        let attribution = metrics.attribution
        return ChannelMetricSummary(
            label: "Channel Cost (Billable)", value: String(attribution.billableTokens ?? attribution.totalTokens),
            detail: String(attribution.turns) + " LLM turns")
    }
}

public enum ChannelTimelineHelper {
    public static let noisyTags: Set<String> = [
        "inbound", "outbound", "woke", "sent", "applied", "delivered",
        "text", "post", "interactive", "source", "payload_kind",
    ]

    public static let abnormalDispositions: Set<String> = [
        "quarantined", "blocked", "failed", "rejected", "error", "suppressed",
    ]

    public static func isGroupThread(_ thread: ChannelThreadSummary) -> Bool {
        if let kind = trimmed(thread.chatType)?.lowercased() {
            return kind == "group"
        }
        if thread.chatId.lowercased().hasPrefix("p2p:") {
            return false
        }
        return trimmed(thread.chatName) != nil && trimmed(thread.peerName) == nil
    }

    public static func normalizeTag(_ raw: String) -> String {
        var value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        while value.hasPrefix("#") { value.removeFirst() }
        return value.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    public static func normalizeTags(_ raw: [String]) -> [String] {
        var seen: Set<String> = []
        var result: [String] = []
        for entry in raw {
            let clean = normalizeTag(entry)
            let key = clean.lowercased()
            guard !clean.isEmpty, !seen.contains(key) else { continue }
            seen.insert(key)
            result.append(clean)
        }
        return result
    }

    public static func highSignalFlags(for item: ChannelTimelineItem) -> [String] {
        item.riskFlags.filter { flag in
            guard let clean = trimmed(flag) else { return false }
            return !noisyTags.contains(clean.lowercased())
        }
    }

    public static func abnormalDisposition(for item: ChannelTimelineItem) -> String? {
        guard let disp = trimmed(item.disposition) else { return nil }
        let lower = disp.lowercased()
        if noisyTags.contains(lower) { return nil }
        return abnormalDispositions.contains(lower) ? disp : nil
    }

    public static func shortTimestamp(_ value: String?) -> String? {
        guard let raw = trimmed(value) else { return nil }
        if raw.count >= 16, raw[raw.index(raw.startIndex, offsetBy: 10)] == "T" {
            let start = raw.index(raw.startIndex, offsetBy: 11)
            return String(raw[start...].prefix(5))
        }
        return raw
    }

    public static func itemIdTooltip(for item: ChannelTimelineItem) -> String {
        var parts: [String] = []
        if let senderId = trimmed(item.senderId) { parts.append("Sender: \(senderId)") }
        parts.append("Message: \(item.id)")
        if let ext = trimmed(item.externalId) { parts.append("External: \(ext)") }
        return parts.joined(separator: " · ")
    }

    public static func elapsed(from value: String?, now: Date = .now) -> String? {
        guard let value, let date = ISO8601DateFormatter().date(from: value) else { return nil }
        let seconds = max(0, Int(now.timeIntervalSince(date)))
        if seconds < 60 { return "\(seconds)s" }
        if seconds < 3600 { return "\(seconds / 60)m" }
        return "\(seconds / 3600)h"
    }

    public static func trimmed(_ value: String?) -> String? {
        guard let raw = value?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty else {
            return nil
        }
        return raw
    }

    public static func threadDisplayTitle(for thread: ChannelThreadSummary) -> String {
        if let display = trimmed(thread.displayName) { return display }
        let isP2P = trimmed(thread.chatType)?.lowercased() == "p2p"
        let typed = isP2P ? trimmed(thread.peerName) : trimmed(thread.chatName)
        if let typed { return typed }
        let fallback = trimmed(thread.senderName) ?? trimmed(thread.peerName) ?? trimmed(thread.chatName)
        return fallback ?? thread.chatId
    }

    public static func threadSecondaryId(for thread: ChannelThreadSummary) -> String {
        if trimmed(thread.chatType)?.lowercased() == "p2p", let peer = trimmed(thread.peerOpenId) {
            return peer
        }
        return thread.chatId
    }

    public static func inboundDisplayName(for item: ChannelTimelineItem) -> String {
        if let named = trimmed(item.senderName) ?? trimmed(item.sender) { return named }
        if let id = trimmed(item.senderId), !id.hasPrefix("ou_") { return id }
        return "Collaborator"
    }

    public static func inboundSecondaryId(for item: ChannelTimelineItem) -> String? {
        guard let id = trimmed(item.senderId) else { return nil }
        return id == inboundDisplayName(for: item) ? nil : id
    }

    public static func filterTimeline(
        _ items: [ChannelTimelineItem],
        showEphemeral: Bool
    ) -> [ChannelTimelineItem] {
        showEphemeral ? items : items.filter { !$0.isEphemeralStatus }
    }

    public static func filterThreads(
        _ threads: [ChannelThreadSummary],
        by filter: ChannelThreadFilter,
        query: String = "",
        tag: String? = nil,
        mutedChatIds: Set<String> = [],
        timeline: [ChannelTimelineItem] = []
    ) -> [ChannelThreadSummary] {
        let needle = trimmed(query)?.lowercased() ?? ""
        let tagNeedle = tag.map(normalizeTag).flatMap { $0.isEmpty ? nil : $0.lowercased() }
        return threads.filter { thread in
            guard matchesThreadFilter(thread, filter: filter, mutedChatIds: mutedChatIds, timeline: timeline) else {
                return false
            }
            if let tagNeedle, !thread.tags.contains(where: { normalizeTag($0).lowercased() == tagNeedle }) {
                return false
            }
            if needle.isEmpty { return true }
            return matchesThreadQuery(thread, needle: needle)
        }
    }

    private static func matchesThreadFilter(
        _ thread: ChannelThreadSummary,
        filter: ChannelThreadFilter,
        mutedChatIds: Set<String>,
        timeline: [ChannelTimelineItem]
    ) -> Bool {
        switch filter {
        case .all: true
        case .risk: thread.hasRisk
        case .quarantined: thread.isQuarantined || thread.isMuted || mutedChatIds.contains(thread.chatId)
        case .blocked: thread.isBlocked
        case .user:
            thread.hasUserActorValue || timeline.contains { $0.isOutbound && $0.effectiveActorKind == "user" }
        }
    }

    private static func matchesThreadQuery(_ thread: ChannelThreadSummary, needle: String) -> Bool {
        let cleanNeedle = needle.hasPrefix("#") ? String(needle.dropFirst()) : needle
        var fields: [String] = [thread.displayTitle, thread.chatId]
        if let peer = thread.peerName { fields.append(peer) }
        if let profile = thread.peerProfile {
            fields.append(profile.name)
            fields.append(profile.nickname ?? "")
            fields.append(profile.handle)
            fields.append(profile.role ?? "")
            fields.append(profile.pronoun ?? "")
            fields.append(contentsOf: profile.normalizedDomains)
            fields.append(profile.collaborationScope ?? "")
        }
        if let profile = thread.chatProfile {
            fields.append(profile.kind?.rawValue ?? "")
            fields.append(profile.purpose ?? "")
            fields.append(profile.linkedGroupId ?? "")
            fields.append(contentsOf: profile.tags)
        }
        fields.append(contentsOf: thread.tags)
        if let last = thread.lastText { fields.append(last) }
        return fields.contains { field in
            let lower = field.lowercased()
            return lower.contains(needle) || (!cleanNeedle.isEmpty && lower.contains(cleanNeedle))
        }
    }

    public static func mergeTimeline(
        items: [ChannelTimelineItem],
        securityEvents: [ChannelSecurityEvent]
    ) -> [ChannelTimelineItem] {
        let existingIds = Set(items.map(\.id))
        let extras = securityEvents.filter { !existingIds.contains($0.id) }.map { $0.toTimelineItem() }
        return (items + extras).sorted { lhs, rhs in
            switch (lhs.createdAt, rhs.createdAt) {
            case (let l?, let r?) where l != r: l < r
            default: false
            }
        }
    }

    public static func fold(_ items: [ChannelTimelineItem]) -> [FoldedTimelineEntry] {
        var entries: [FoldedTimelineEntry] = []
        var indexByExternal: [String: Int] = [:]
        for item in items {
            if let key = foldKey(for: item), let existing = indexByExternal[key] {
                entries[existing].primary = item
                entries[existing].stages.append(item)
                continue
            }
            if let key = foldKey(for: item) {
                indexByExternal[key] = entries.count
            }
            entries.append(FoldedTimelineEntry(id: item.id, primary: item, stages: [item]))
        }
        return entries
    }

    private static func foldKey(for item: ChannelTimelineItem) -> String? {
        guard item.isOutbound || item.isPatchLike else { return nil }
        guard let ext = trimmed(item.externalId) else { return nil }
        return ext
    }
}
