import Foundation

public struct ActiveLiveStatus: Codable, Sendable, Equatable {
    public let stage: String
    public let updatedAt: String

    public init(stage: String, updatedAt: String) {
        self.stage = stage
        self.updatedAt = updatedAt
    }

    public var trimmedStage: String? {
        ChannelTimelineHelper.trimmed(stage)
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
        case id
        case severity
        case eventKind
        case kind
        case code
        case summary
        case sourceRef
        case rawPayloadJson
        case detailJson
        case createdAt
    }

    public init(
        id: String,
        severity: String? = nil,
        eventKind: String? = nil,
        code: String? = nil,
        summary: String? = nil,
        sourceRef: String? = nil,
        rawPayloadJson: String? = nil,
        createdAt: String? = nil
    ) {
        self.id = id
        self.severity = severity
        self.eventKind = eventKind
        self.code = code
        self.summary = summary
        self.sourceRef = sourceRef
        self.rawPayloadJson = rawPayloadJson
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

public struct ChannelThreadDetailResponse: Codable, Sendable {
    public let channelId: String
    public let chatId: String
    public let threadId: String?
    public let items: [ChannelTimelineItem]
    public let securityEvents: [ChannelSecurityEvent]
    public let dispatches: [ChannelDispatchLink]?
    public let nextCursor: String?
    public let prevCursor: String?
    public let hasMore: Bool

    enum CodingKeys: String, CodingKey {
        case channelId
        case chatId
        case threadId
        case items
        case securityEvents
        case dispatches
        case nextCursor
        case prevCursor
        case hasMore
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        channelId = (try? c.decode(String.self, forKey: .channelId)) ?? ""
        chatId = (try? c.decode(String.self, forKey: .chatId)) ?? ""
        threadId = try? c.decodeIfPresent(String.self, forKey: .threadId)
        items = (try? c.decodeIfPresent([ChannelTimelineItem].self, forKey: .items)) ?? []
        securityEvents = (try? c.decodeIfPresent([ChannelSecurityEvent].self, forKey: .securityEvents)) ?? []
        dispatches = try? c.decodeIfPresent([ChannelDispatchLink].self, forKey: .dispatches)
        nextCursor = try? c.decodeIfPresent(String.self, forKey: .nextCursor)
        prevCursor = try? c.decodeIfPresent(String.self, forKey: .prevCursor)
        hasMore = (try? c.decodeIfPresent(Bool.self, forKey: .hasMore)) ?? (nextCursor != nil)
    }
}

public struct FoldedTimelineEntry: Identifiable, Sendable, Equatable {
    public let id: String
    public var primary: ChannelTimelineItem
    public var stages: [ChannelTimelineItem]

    public var isFolded: Bool { stages.count > 1 }
    public var stageCount: Int { stages.count }
    public var foldLabel: String? {
        isFolded ? "Edited · \(stages.count) stages" : nil
    }
}
