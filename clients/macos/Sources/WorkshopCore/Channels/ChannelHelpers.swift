import Foundation

public struct ChannelTimelineItem: Codable, Sendable, Identifiable, Equatable {
    public let id: String
    public var kind: String
    public var source: String?
    public var msgType: String?
    public var disposition: String?
    public var senderName: String?
    public var sender: String?
    public var senderId: String?
    public var severity: String?
    public var eventKind: String?
    public var code: String?
    public var summary: String?
    public var sourceRef: String?
    public var rawPayloadJson: String?
    public var rule: String?
    public var renderedText: String?
    public var riskFlags: [String]
    public var externalId: String?
    public var dispatchGroupId: String?
    public var deliveryKind: String?
    public var liveStagesCount: Int?
    public var liveStages: [String]
    public var activeLiveStatus: ActiveLiveStatus?
    public var liveStatus: ChannelLiveStatus?
    public var createdAt: String?

    enum CodingKeys: String, CodingKey {
        case id
        case kind
        case type
        case direction
        case source
        case msgType
        case disposition
        case status
        case senderName
        case sender
        case senderId
        case severity
        case eventKind
        case code
        case summary
        case sourceRef
        case rawPayloadJson
        case rawOutboundJson
        case renderedText
        case text
        case riskFlags
        case externalId
        case externalMessageId
        case dispatchGroupId
        case deliveryKind
        case liveStagesCount
        case liveStages
        case activeLiveStatus
        case liveStatus
        case createdAt
        case at
    }

    public init(
        id: String,
        kind: String,
        source: String? = nil,
        msgType: String? = nil,
        disposition: String? = nil,
        senderName: String? = nil,
        sender: String? = nil,
        senderId: String? = nil,
        severity: String? = nil,
        eventKind: String? = nil,
        code: String? = nil,
        summary: String? = nil,
        sourceRef: String? = nil,
        rawPayloadJson: String? = nil,
        rule: String? = nil,
        renderedText: String? = nil,
        riskFlags: [String] = [],
        externalId: String? = nil,
        dispatchGroupId: String? = nil,
        deliveryKind: String? = nil,
        liveStagesCount: Int? = nil,
        liveStages: [String] = [],
        activeLiveStatus: ActiveLiveStatus? = nil,
        liveStatus: ChannelLiveStatus? = nil,
        createdAt: String? = nil
    ) {
        self.id = id
        self.kind = kind
        self.source = source
        self.msgType = msgType
        self.disposition = disposition
        self.senderName = senderName
        self.sender = sender
        self.senderId = senderId
        self.severity = severity
        self.eventKind = eventKind
        self.code = code
        self.summary = summary
        self.sourceRef = sourceRef
        self.rawPayloadJson = rawPayloadJson
        self.rule = rule
        self.renderedText = renderedText
        self.riskFlags = riskFlags
        self.externalId = externalId
        self.dispatchGroupId = dispatchGroupId
        self.deliveryKind = deliveryKind
        self.liveStagesCount = liveStagesCount
        self.liveStages = liveStages
        self.activeLiveStatus = activeLiveStatus
        self.liveStatus = liveStatus
        self.createdAt = createdAt
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        let k = try c.decodeIfPresent(String.self, forKey: .kind)
        let t = try c.decodeIfPresent(String.self, forKey: .type)
        let d = try c.decodeIfPresent(String.self, forKey: .direction)
        kind = k ?? t ?? d ?? "inbound"
        source = try c.decodeIfPresent(String.self, forKey: .source)
        msgType = try c.decodeIfPresent(String.self, forKey: .msgType)
        let disp = try c.decodeIfPresent(String.self, forKey: .disposition)
        let status = try c.decodeIfPresent(String.self, forKey: .status)
        disposition = disp ?? status
        senderName = try c.decodeIfPresent(String.self, forKey: .senderName)
        sender = try c.decodeIfPresent(String.self, forKey: .sender)
        senderId = try c.decodeIfPresent(String.self, forKey: .senderId)
        severity = try c.decodeIfPresent(String.self, forKey: .severity)
        eventKind = try c.decodeIfPresent(String.self, forKey: .eventKind)
        code = try c.decodeIfPresent(String.self, forKey: .code)
        summary = try c.decodeIfPresent(String.self, forKey: .summary)
        sourceRef = try c.decodeIfPresent(String.self, forKey: .sourceRef)
        let rawIn = ChannelJSON.decodeRaw(from: c, forKey: .rawPayloadJson)
        rawPayloadJson = rawIn ?? ChannelJSON.decodeRaw(from: c, forKey: .rawOutboundJson)
        let rendered = try c.decodeIfPresent(String.self, forKey: .renderedText)
        let text = try c.decodeIfPresent(String.self, forKey: .text)
        renderedText = rendered ?? text ?? summary
        riskFlags = (try? c.decodeIfPresent([String].self, forKey: .riskFlags)) ?? []
        let ext = try c.decodeIfPresent(String.self, forKey: .externalId)
        let extMsg = try c.decodeIfPresent(String.self, forKey: .externalMessageId)
        externalId = ext ?? extMsg
        dispatchGroupId = try c.decodeIfPresent(String.self, forKey: .dispatchGroupId)
        deliveryKind = try c.decodeIfPresent(String.self, forKey: .deliveryKind)
        liveStagesCount = try c.decodeIfPresent(Int.self, forKey: .liveStagesCount)
        liveStages = (try? c.decodeIfPresent([String].self, forKey: .liveStages)) ?? []
        activeLiveStatus = try? c.decodeIfPresent(ActiveLiveStatus.self, forKey: .activeLiveStatus)
        liveStatus = try? c.decodeIfPresent(ChannelLiveStatus.self, forKey: .liveStatus)
        let created = try c.decodeIfPresent(String.self, forKey: .createdAt)
        let at = try c.decodeIfPresent(String.self, forKey: .at)
        createdAt = created ?? at
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(id, forKey: .id)
        try c.encode(kind, forKey: .kind)
        try c.encodeIfPresent(source, forKey: .source)
        try c.encodeIfPresent(msgType, forKey: .msgType)
        try c.encodeIfPresent(disposition, forKey: .disposition)
        try c.encodeIfPresent(senderName, forKey: .senderName)
        try c.encodeIfPresent(sender, forKey: .sender)
        try c.encodeIfPresent(senderId, forKey: .senderId)
        try c.encodeIfPresent(severity, forKey: .severity)
        try c.encodeIfPresent(eventKind, forKey: .eventKind)
        try c.encodeIfPresent(code, forKey: .code)
        try c.encodeIfPresent(summary, forKey: .summary)
        try c.encodeIfPresent(sourceRef, forKey: .sourceRef)
        try c.encodeIfPresent(rawPayloadJson, forKey: .rawPayloadJson)
        try c.encodeIfPresent(renderedText, forKey: .renderedText)
        try c.encode(riskFlags, forKey: .riskFlags)
        try c.encodeIfPresent(externalId, forKey: .externalId)
        try c.encodeIfPresent(dispatchGroupId, forKey: .dispatchGroupId)
        try c.encodeIfPresent(deliveryKind, forKey: .deliveryKind)
        try c.encodeIfPresent(liveStagesCount, forKey: .liveStagesCount)
        if !liveStages.isEmpty { try c.encode(liveStages, forKey: .liveStages) }
        try c.encodeIfPresent(activeLiveStatus, forKey: .activeLiveStatus)
        try c.encodeIfPresent(liveStatus, forKey: .liveStatus)
        try c.encodeIfPresent(createdAt, forKey: .createdAt)
    }

    public var isSecurity: Bool { kind.lowercased() == "security" }

    public var securityRule: String? {
        guard isSecurity, let raw = rawPayloadJson, let data = raw.data(using: .utf8),
            let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let rule = object["rule"] as? String
        else { return nil }
        return ChannelTimelineHelper.trimmed(rule) ?? self.rule
    }

    public var effectiveLiveStatus: ChannelLiveStatus? {
        if let liveStatus, liveStatus.isActive || liveStatus.closed == true { return liveStatus }
        guard let legacy = activeLiveStatus, let stage = legacy.trimmedStage else { return nil }
        return ChannelLiveStatus(stage: stage, updatedAt: legacy.updatedAt)
    }

    public var isOutbound: Bool {
        ["outbound", "delivery", "patch_card", "live_status"].contains(kind.lowercased())
    }

    public var isInbound: Bool { !isSecurity && !isOutbound }

    public var isEphemeralStatus: Bool {
        deliveryKind?.lowercased() == "ephemeral_status"
    }

    public var isPatchLike: Bool {
        let fields = [kind, source ?? "", msgType ?? ""].map { $0.lowercased() }
        return fields.contains("patch_card") || fields.contains("live_status")
    }

    public var resolvedLiveStagesCount: Int {
        max(liveStagesCount ?? 0, liveStages.count)
    }

    public var displayText: String {
        if let text = ChannelTimelineHelper.trimmed(renderedText) { return text }
        if let summary, !summary.isEmpty { return summary }
        if let code, !code.isEmpty { return code }
        return isSecurity ? "Security event" : "Empty payload"
    }

    public var authorLabel: String {
        if isSecurity { return eventKind ?? "Security" }
        if isOutbound { return source ?? "Outbound" }
        return ChannelTimelineHelper.inboundDisplayName(for: self)
    }

    public var senderSecondaryId: String? {
        guard isInbound else { return nil }
        return ChannelTimelineHelper.inboundSecondaryId(for: self)
    }
}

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
        mutedChatIds: Set<String> = []
    ) -> [ChannelThreadSummary] {
        threads.filter { thread in
            switch filter {
            case .all: true
            case .risk: thread.hasRisk
            case .quarantined: thread.isQuarantined || thread.isMuted || mutedChatIds.contains(thread.chatId)
            case .blocked: thread.isBlocked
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
