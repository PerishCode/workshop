import Foundation

public enum WorkspaceMode: String, CaseIterable, Identifiable, Sendable {
    case groups
    case channels

    public var id: String { rawValue }
    public var label: String {
        switch self {
        case .groups: "Groups"
        case .channels: "Channels"
        }
    }
}

public enum ChannelViewMode: String, CaseIterable, Identifiable, Sendable {
    case rendered
    case raw

    public var id: String { rawValue }
    public var label: String {
        switch self {
        case .rendered: "Rendered"
        case .raw: "Raw"
        }
    }
}

public enum ChannelThreadFilter: String, CaseIterable, Identifiable, Sendable {
    case all
    case risk
    case quarantined
    case blocked

    public var id: String { rawValue }
    public var label: String {
        switch self {
        case .all: "All"
        case .risk: "Risk"
        case .quarantined: "Quarantined"
        case .blocked: "Blocked"
        }
    }
}

public struct ChannelRecord: Codable, Sendable, Identifiable, Equatable {
    public let id: String
    public var name: String
    public var kind: String?
    public var mode: String?
    public var status: String?
    public var deliveryPolicy: String?
    public var appId: String?
    public var botOpenId: String?
    public var lastEventAt: String?
    public var lastError: String?
    public var createdAt: String?
    public var updatedAt: String?
    public var retiredAt: String?

    public init(
        id: String,
        name: String,
        kind: String? = "feishu",
        mode: String? = "ingress_and_delivery",
        status: String? = "connected",
        deliveryPolicy: String? = "secretary_only",
        appId: String? = nil,
        botOpenId: String? = nil,
        lastEventAt: String? = nil,
        lastError: String? = nil,
        createdAt: String? = nil,
        updatedAt: String? = nil,
        retiredAt: String? = nil
    ) {
        self.id = id
        self.name = name
        self.kind = kind
        self.mode = mode
        self.status = status
        self.deliveryPolicy = deliveryPolicy
        self.appId = appId
        self.botOpenId = botOpenId
        self.lastEventAt = lastEventAt
        self.lastError = lastError
        self.createdAt = createdAt
        self.updatedAt = updatedAt
        self.retiredAt = retiredAt
    }

    public var isPaused: Bool {
        mode == "paused" || status == "paused"
    }

    public var isRetired: Bool {
        retiredAt != nil || status == "retired"
    }

    public var preferredResumeMode: String {
        deliveryPolicy == "disabled" ? "ingress_only" : "ingress_and_delivery"
    }
}

public struct ChannelRuleAction: Codable, Sendable, Equatable {
    public let type: String
    public let text: String?

    public init(type: String, text: String? = nil) {
        self.type = type
        self.text = text
    }
}

public struct ChannelRule: Codable, Sendable, Identifiable, Equatable {
    public let id: String
    public let channelId: String
    public var priority: Int
    public var enabled: Bool
    public var chatType: String?
    public var chatId: String?
    public var senderId: String?
    public var action: ChannelRuleAction
    public var cooldownSecs: Int?

    public init(
        id: String,
        channelId: String,
        priority: Int = 1,
        enabled: Bool = true,
        chatType: String? = nil,
        chatId: String? = nil,
        senderId: String? = nil,
        action: ChannelRuleAction = ChannelRuleAction(type: "drop_silent"),
        cooldownSecs: Int? = 0
    ) {
        self.id = id
        self.channelId = channelId
        self.priority = priority
        self.enabled = enabled
        self.chatType = chatType
        self.chatId = chatId
        self.senderId = senderId
        self.action = action
        self.cooldownSecs = cooldownSecs
    }

    public var isMuteRule: Bool {
        enabled && action.type == "drop_silent" && !(chatId ?? "").isEmpty
    }
}

public struct ChannelThreadSummary: Codable, Sendable, Identifiable, Equatable {
    public var id: String { threadId.map { "\(chatId)::\($0)" } ?? chatId }
    public let chatId: String
    public var threadId: String?
    public var chatType: String?
    public var displayName: String?
    public var chatName: String?
    public var peerName: String?
    public var peerOpenId: String?
    public var activeLiveStage: String?
    public var liveStatus: ChannelLiveStatus?
    public var senderName: String?
    public var senderId: String?
    public var lastMessageAt: String?
    public var lastText: String?
    public var messageCount: Int?
    public var riskCount: Int?
    public var blockedCount: Int?
    public var quarantinedCount: Int?
    public var openLiveCount: Int?
    public var highestSeverity: String?
    public var muted: Bool?
    public var quarantined: Bool?

    enum CodingKeys: String, CodingKey {
        case chatId
        case threadId
        case chatType
        case displayName
        case chatName
        case peerName
        case peerOpenId
        case activeLiveStage
        case liveStatus
        case senderName
        case senderId
        case lastMessageAt
        case lastAt
        case updatedAt
        case lastText
        case lastPreview
        case preview
        case messageCount
        case count
        case riskCount
        case blockedCount
        case securityEventCount
        case quarantinedCount
        case openLiveCount
        case highestSeverity
        case maxRiskSeverity
        case severity
        case muted
        case quarantined
    }

    public init(
        chatId: String,
        threadId: String? = nil,
        chatType: String? = nil,
        displayName: String? = nil,
        chatName: String? = nil,
        peerName: String? = nil,
        peerOpenId: String? = nil,
        activeLiveStage: String? = nil,
        liveStatus: ChannelLiveStatus? = nil,
        senderName: String? = nil,
        senderId: String? = nil,
        lastMessageAt: String? = nil,
        lastText: String? = nil,
        messageCount: Int? = nil,
        riskCount: Int? = nil,
        blockedCount: Int? = nil,
        quarantinedCount: Int? = nil,
        openLiveCount: Int? = nil,
        highestSeverity: String? = nil,
        muted: Bool? = nil,
        quarantined: Bool? = nil
    ) {
        self.chatId = chatId
        self.threadId = threadId
        self.chatType = chatType
        self.displayName = displayName
        self.chatName = chatName
        self.peerName = peerName
        self.peerOpenId = peerOpenId
        self.activeLiveStage = activeLiveStage
        self.liveStatus = liveStatus
        self.senderName = senderName
        self.senderId = senderId
        self.lastMessageAt = lastMessageAt
        self.lastText = lastText
        self.messageCount = messageCount
        self.riskCount = riskCount
        self.blockedCount = blockedCount
        self.quarantinedCount = quarantinedCount
        self.openLiveCount = openLiveCount
        self.highestSeverity = highestSeverity
        self.muted = muted
        self.quarantined = quarantined
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        chatId = try c.decode(String.self, forKey: .chatId)
        threadId = try c.decodeIfPresent(String.self, forKey: .threadId)
        chatType = try c.decodeIfPresent(String.self, forKey: .chatType)
        displayName = try c.decodeIfPresent(String.self, forKey: .displayName)
        chatName = try c.decodeIfPresent(String.self, forKey: .chatName)
        peerName = try c.decodeIfPresent(String.self, forKey: .peerName)
        peerOpenId = try c.decodeIfPresent(String.self, forKey: .peerOpenId)
        activeLiveStage = try c.decodeIfPresent(String.self, forKey: .activeLiveStage)
        liveStatus = try? c.decodeIfPresent(ChannelLiveStatus.self, forKey: .liveStatus)
        senderName = try c.decodeIfPresent(String.self, forKey: .senderName)
        senderId = try c.decodeIfPresent(String.self, forKey: .senderId)
        let lastMsgAt = try c.decodeIfPresent(String.self, forKey: .lastMessageAt)
        let lastAt = try c.decodeIfPresent(String.self, forKey: .lastAt)
        let updatedAt = try c.decodeIfPresent(String.self, forKey: .updatedAt)
        lastMessageAt = lastMsgAt ?? lastAt ?? updatedAt
        let lastBody = try c.decodeIfPresent(String.self, forKey: .lastText)
        let lastPreview = try c.decodeIfPresent(String.self, forKey: .lastPreview)
        let preview = try c.decodeIfPresent(String.self, forKey: .preview)
        lastText = lastBody ?? lastPreview ?? preview
        let msgCount = try c.decodeIfPresent(Int.self, forKey: .messageCount)
        let count = try c.decodeIfPresent(Int.self, forKey: .count)
        messageCount = msgCount ?? count
        riskCount = try c.decodeIfPresent(Int.self, forKey: .riskCount)
        let blocked = try c.decodeIfPresent(Int.self, forKey: .blockedCount)
        let secCount = try c.decodeIfPresent(Int.self, forKey: .securityEventCount)
        blockedCount = blocked ?? secCount
        quarantinedCount = try c.decodeIfPresent(Int.self, forKey: .quarantinedCount)
        openLiveCount = try c.decodeIfPresent(Int.self, forKey: .openLiveCount)
        let hiSev = try c.decodeIfPresent(String.self, forKey: .highestSeverity)
        let maxSev = try c.decodeIfPresent(String.self, forKey: .maxRiskSeverity)
        let sev = try c.decodeIfPresent(String.self, forKey: .severity)
        highestSeverity = hiSev ?? maxSev ?? sev
        muted = try c.decodeIfPresent(Bool.self, forKey: .muted)
        quarantined = try c.decodeIfPresent(Bool.self, forKey: .quarantined)
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(chatId, forKey: .chatId)
        try c.encodeIfPresent(threadId, forKey: .threadId)
        try c.encodeIfPresent(chatType, forKey: .chatType)
        try c.encodeIfPresent(displayName, forKey: .displayName)
        try c.encodeIfPresent(chatName, forKey: .chatName)
        try c.encodeIfPresent(peerName, forKey: .peerName)
        try c.encodeIfPresent(peerOpenId, forKey: .peerOpenId)
        try c.encodeIfPresent(activeLiveStage, forKey: .activeLiveStage)
        try c.encodeIfPresent(liveStatus, forKey: .liveStatus)
        try c.encodeIfPresent(senderName, forKey: .senderName)
        try c.encodeIfPresent(senderId, forKey: .senderId)
        try c.encodeIfPresent(lastMessageAt, forKey: .lastMessageAt)
        try c.encodeIfPresent(lastText, forKey: .lastText)
        try c.encodeIfPresent(messageCount, forKey: .messageCount)
        try c.encodeIfPresent(riskCount, forKey: .riskCount)
        try c.encodeIfPresent(blockedCount, forKey: .blockedCount)
        try c.encodeIfPresent(quarantinedCount, forKey: .quarantinedCount)
        try c.encodeIfPresent(openLiveCount, forKey: .openLiveCount)
        try c.encodeIfPresent(highestSeverity, forKey: .highestSeverity)
        try c.encodeIfPresent(muted, forKey: .muted)
        try c.encodeIfPresent(quarantined, forKey: .quarantined)
    }

    public var displayTitle: String {
        ChannelTimelineHelper.threadDisplayTitle(for: self)
    }

    public var secondaryId: String {
        ChannelTimelineHelper.threadSecondaryId(for: self)
    }

    public var trimmedActiveLiveStage: String? {
        ChannelTimelineHelper.trimmed(activeLiveStage)
    }

    public var idTooltip: String {
        if let peer = ChannelTimelineHelper.trimmed(peerOpenId), peer != chatId {
            return "Peer: \(peer) · Chat: \(chatId)"
        }
        return chatId
    }

    public var hasRisk: Bool {
        if (riskCount ?? 0) > 0 || (blockedCount ?? 0) > 0 { return true }
        let sev = highestSeverity?.lowercased() ?? ""
        return ["red", "yellow", "critical", "high", "medium", "warn", "warning"].contains(sev)
    }

    public var isBlocked: Bool { (blockedCount ?? 0) > 0 }
    public var isQuarantined: Bool { quarantined == true || (quarantinedCount ?? 0) > 0 }
    public var isMuted: Bool { muted == true }
    public var hasOpenLive: Bool { (openLiveCount ?? 0) > 0 || trimmedActiveLiveStage != nil }

    public var effectiveLiveStatus: ChannelLiveStatus? {
        if let liveStatus, liveStatus.isActive || liveStatus.closed == true { return liveStatus }
        guard let stage = trimmedActiveLiveStage else { return nil }
        return ChannelLiveStatus(stage: stage)
    }
}

public struct ChannelThreadsResponse: Codable, Sendable {
    public let channelId: String
    public let threads: [ChannelThreadSummary]
    public let nextCursor: String?
    public let prevCursor: String?
    public let hasMore: Bool

    enum CodingKeys: String, CodingKey {
        case channelId
        case threads
        case nextCursor
        case prevCursor
        case hasMore
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        channelId = (try? c.decode(String.self, forKey: .channelId)) ?? ""
        threads = (try? c.decodeIfPresent([ChannelThreadSummary].self, forKey: .threads)) ?? []
        nextCursor = try? c.decodeIfPresent(String.self, forKey: .nextCursor)
        prevCursor = try? c.decodeIfPresent(String.self, forKey: .prevCursor)
        hasMore = (try? c.decodeIfPresent(Bool.self, forKey: .hasMore)) ?? (nextCursor != nil)
    }
}

public struct ChannelDispatchLink: Codable, Sendable, Identifiable, Equatable {
    public let id: String
    public var groupId: String?
    public var groupTitle: String?
    public var sourceIngressId: String?
    public var externalOrigin: Bool?
    public var readOnlyMandate: Bool?
    public var createdAt: String?
}
