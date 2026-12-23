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

public enum ChannelTimelineHelper {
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
        trimmed(item.senderName) ?? trimmed(item.sender) ?? trimmed(item.senderId) ?? "Inbound"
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
        mutedChatIds: Set<String> = [],
        timeline: [ChannelTimelineItem] = []
    ) -> [ChannelThreadSummary] {
        threads.filter { thread in
            switch filter {
            case .all: true
            case .risk: thread.hasRisk
            case .quarantined: thread.isQuarantined || thread.isMuted || mutedChatIds.contains(thread.chatId)
            case .blocked: thread.isBlocked
            case .user:
                thread.hasUserActorValue || timeline.contains { $0.isOutbound && $0.effectiveActorKind == "user" }
            }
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
