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
    public var senderProfile: PersonProfileSummary?
    public var sealedSecrets: [SealedSecretBadge]?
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
    public var actorKind: String?
    public var delegatedBy: String?
    public var liveStagesCount: Int?
    public var liveStages: [String]
    public var activeLiveStatus: ActiveLiveStatus?
    public var liveStatus: ChannelLiveStatus?
    public var createdAt: String?
    enum CodingKeys: String, CodingKey {
        case id, kind, type, direction, source, msgType, disposition, status
        case senderName, sender, senderId, senderProfile, sealedSecrets
        case severity, eventKind, code, summary, sourceRef
        case rawPayloadJson, rawOutboundJson, renderedText, text
        case riskFlags, externalId, externalMessageId, dispatchGroupId
        case deliveryKind, actorKind, delegatedBy
        case liveStagesCount, liveStages, activeLiveStatus, liveStatus, createdAt, at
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
        senderProfile: PersonProfileSummary? = nil,
        sealedSecrets: [SealedSecretBadge]? = nil,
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
        actorKind: String? = nil,
        delegatedBy: String? = nil,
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
        self.senderProfile = senderProfile
        self.sealedSecrets = sealedSecrets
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
        self.actorKind = actorKind
        self.delegatedBy = delegatedBy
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
        senderProfile = try c.decodeIfPresent(PersonProfileSummary.self, forKey: .senderProfile)
        sealedSecrets = try c.decodeIfPresent([SealedSecretBadge].self, forKey: .sealedSecrets)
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
        actorKind = try c.decodeIfPresent(String.self, forKey: .actorKind)
        delegatedBy = try c.decodeIfPresent(String.self, forKey: .delegatedBy)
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
        try c.encodeIfPresent(senderProfile, forKey: .senderProfile)
        try c.encodeIfPresent(sealedSecrets, forKey: .sealedSecrets)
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
        try c.encodeIfPresent(actorKind, forKey: .actorKind)
        try c.encodeIfPresent(delegatedBy, forKey: .delegatedBy)
        try c.encodeIfPresent(liveStagesCount, forKey: .liveStagesCount)
        if !liveStages.isEmpty { try c.encode(liveStages, forKey: .liveStages) }
        try c.encodeIfPresent(activeLiveStatus, forKey: .activeLiveStatus)
        try c.encodeIfPresent(liveStatus, forKey: .liveStatus)
        try c.encodeIfPresent(createdAt, forKey: .createdAt)
    }
    public var isSecurity: Bool { kind.lowercased() == "security" }
    public var securityRule: String? {
        guard isSecurity else { return nil }
        return ChannelJSON.rule(from: rawPayloadJson) ?? rule
    }
    public var effectiveLiveStatus: ChannelLiveStatus? {
        if let liveStatus, liveStatus.isActive || liveStatus.closed == true { return liveStatus }
        guard let legacy = activeLiveStatus, let stage = legacy.trimmedStage else { return nil }
        return ChannelLiveStatus(stage: stage, updatedAt: legacy.updatedAt)
    }
    public var effectiveActorKind: String { actorKind?.lowercased() == "user" ? "user" : "bot" }
    public var isOutbound: Bool {
        ["outbound", "delivery", "patch_card", "live_status"].contains(kind.lowercased())
    }

    public var isInbound: Bool { !isSecurity && !isOutbound }
    public var isEphemeralStatus: Bool { deliveryKind?.lowercased() == "ephemeral_status" }

    public var isPatchLike: Bool {
        let fields = [kind, source ?? "", msgType ?? ""].map { $0.lowercased() }
        return fields.contains("patch_card") || fields.contains("live_status")
    }

    public var resolvedLiveStagesCount: Int { max(liveStagesCount ?? 0, liveStages.count) }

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

    public var idTooltip: String {
        ChannelTimelineHelper.itemIdTooltip(for: self)
    }
}

public struct ChannelSecurityEvent: Codable, Sendable, Identifiable, Equatable {
    public let id: String
    public var severity: String?
    public var eventKind: String?
    public var code: String?
    public var summary: String?
    public var sourceRef: String?
    public var rawPayloadJson: String?
    public var rule: String?
    public var createdAt: String?

    enum CodingKeys: String, CodingKey {
        case id, severity, eventKind, kind, code, summary, sourceRef, rawPayloadJson, detailJson, createdAt
    }

    public init(
        id: String,
        severity: String? = nil,
        eventKind: String? = nil,
        code: String? = nil,
        summary: String? = nil,
        sourceRef: String? = nil,
        rawPayloadJson: String? = nil,
        rule: String? = nil,
        createdAt: String? = nil
    ) {
        self.id = id
        self.severity = severity
        self.eventKind = eventKind
        self.code = code
        self.summary = summary
        self.sourceRef = sourceRef
        self.rawPayloadJson = rawPayloadJson
        self.rule = rule
        self.createdAt = createdAt
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        severity = try c.decodeIfPresent(String.self, forKey: .severity)
        let evKind = try c.decodeIfPresent(String.self, forKey: .eventKind)
        let kind = try c.decodeIfPresent(String.self, forKey: .kind)
        eventKind = evKind ?? kind
        code = try c.decodeIfPresent(String.self, forKey: .code)
        summary = try c.decodeIfPresent(String.self, forKey: .summary)
        sourceRef = try c.decodeIfPresent(String.self, forKey: .sourceRef)
        let raw = ChannelJSON.decodeRaw(from: c, forKey: .rawPayloadJson)
        let detail = ChannelJSON.decodeRaw(from: c, forKey: .detailJson)
        rawPayloadJson = raw ?? detail
        rule = ChannelJSON.rule(from: detail ?? raw)
        createdAt = try c.decodeIfPresent(String.self, forKey: .createdAt)
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(id, forKey: .id)
        try c.encodeIfPresent(severity, forKey: .severity)
        try c.encodeIfPresent(eventKind, forKey: .eventKind)
        try c.encodeIfPresent(code, forKey: .code)
        try c.encodeIfPresent(summary, forKey: .summary)
        try c.encodeIfPresent(sourceRef, forKey: .sourceRef)
        try c.encodeIfPresent(rawPayloadJson, forKey: .rawPayloadJson)
        try c.encodeIfPresent(rule, forKey: .detailJson)
        try c.encodeIfPresent(createdAt, forKey: .createdAt)
    }

    public func toTimelineItem() -> ChannelTimelineItem {
        ChannelTimelineItem(
            id: id,
            kind: "security",
            severity: severity,
            eventKind: eventKind,
            code: code,
            summary: summary,
            sourceRef: sourceRef,
            rawPayloadJson: rawPayloadJson,
            rule: rule,
            renderedText: summary ?? code ?? eventKind ?? "Security event",
            createdAt: createdAt
        )
    }
}

public struct ChannelTimelinePage: Codable, Sendable {
    public let channelId: String
    public let chatId: String
    public let threadId: String?
    public let items: [ChannelTimelineItem]
    public let chatProfile: ChatProfileSummary?
    public let securityEvents: [ChannelSecurityEvent]
    public let dispatches: [ChannelDispatchLink]?
    public let nextCursor: String?
    public let prevCursor: String?
    public let hasMore: Bool
    public let hasOlder: Bool?
    public let retentionDays: Int

    public var effectiveHasOlder: Bool {
        hasOlder ?? (prevCursor != nil)
    }

    enum CodingKeys: String, CodingKey {
        case channelId
        case chatId
        case threadId
        case items
        case chatProfile
        case securityEvents
        case dispatches
        case nextCursor
        case prevCursor
        case hasMore
        case hasOlder
        case retentionDays
    }

    public init(
        channelId: String,
        chatId: String,
        threadId: String? = nil,
        items: [ChannelTimelineItem] = [],
        chatProfile: ChatProfileSummary? = nil,
        securityEvents: [ChannelSecurityEvent] = [],
        dispatches: [ChannelDispatchLink]? = nil,
        nextCursor: String? = nil,
        prevCursor: String? = nil,
        hasMore: Bool = false,
        hasOlder: Bool? = nil,
        retentionDays: Int = 14
    ) {
        self.channelId = channelId
        self.chatId = chatId
        self.threadId = threadId
        self.items = items
        self.chatProfile = chatProfile
        self.securityEvents = securityEvents
        self.dispatches = dispatches
        self.nextCursor = nextCursor
        self.prevCursor = prevCursor
        self.hasMore = hasMore
        self.hasOlder = hasOlder
        self.retentionDays = retentionDays
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        channelId = (try? c.decode(String.self, forKey: .channelId)) ?? ""
        chatId = (try? c.decode(String.self, forKey: .chatId)) ?? ""
        threadId = try? c.decodeIfPresent(String.self, forKey: .threadId)
        items = (try? c.decodeIfPresent([ChannelTimelineItem].self, forKey: .items)) ?? []
        chatProfile = try? c.decodeIfPresent(ChatProfileSummary.self, forKey: .chatProfile)
        securityEvents = (try? c.decodeIfPresent([ChannelSecurityEvent].self, forKey: .securityEvents)) ?? []
        dispatches = try? c.decodeIfPresent([ChannelDispatchLink].self, forKey: .dispatches)
        nextCursor = try? c.decodeIfPresent(String.self, forKey: .nextCursor)
        prevCursor = try? c.decodeIfPresent(String.self, forKey: .prevCursor)
        hasMore = (try? c.decodeIfPresent(Bool.self, forKey: .hasMore)) ?? (nextCursor != nil)
        hasOlder = try? c.decodeIfPresent(Bool.self, forKey: .hasOlder)
        retentionDays = (try? c.decodeIfPresent(Int.self, forKey: .retentionDays)) ?? 14
    }
}

public typealias ChannelThreadDetailResponse = ChannelTimelinePage
