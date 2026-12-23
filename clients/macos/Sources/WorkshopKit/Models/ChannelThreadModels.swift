import Foundation

public enum ProfileTrust: String, Codable, Sendable, Equatable {
    case inferred
    case verified
}

public enum ChatKind: String, Codable, Sendable, Equatable, CaseIterable {
    case project
    case review
    case alert
    case team
}

public struct ChatProfileSummary: Codable, Sendable, Equatable {
    public var kind: ChatKind?
    public var purpose: String?
    public var tags: [String]
    public var linkedGroupId: String?
    public var trust: ProfileTrust

    public init(
        kind: ChatKind? = nil, purpose: String? = nil, tags: [String] = [], linkedGroupId: String? = nil,
        trust: ProfileTrust = .inferred
    ) {
        self.kind = kind
        self.purpose = purpose
        self.tags = tags
        self.linkedGroupId = linkedGroupId
        self.trust = trust
    }
}

public struct PersonProfileSummary: Codable, Sendable, Equatable {
    public let handle: String
    public var name: String
    public var nickname: String?
    public var pronoun: String?
    public var role: String?
    public var domains: [String]?
    public var collaborationScope: String?
    public var trust: ProfileTrust?

    public init(
        handle: String, name: String, nickname: String? = nil, pronoun: String? = nil, role: String? = nil,
        domains: [String]? = nil, collaborationScope: String? = nil, trust: ProfileTrust? = nil
    ) {
        self.handle = handle
        self.name = name
        self.nickname = nickname
        self.pronoun = pronoun
        self.role = role
        self.domains = domains
        self.collaborationScope = collaborationScope
        self.trust = trust
    }

    public var normalizedDomains: [String] {
        (domains ?? []).map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
    }

    public var normalizedScope: String? {
        let trimmed = collaborationScope?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return trimmed.isEmpty ? nil : trimmed
    }

    public var tooltipSummary: String {
        var parts: [String] = []
        let cleanHandle = handle.trimmingCharacters(in: .whitespacesAndNewlines)
        if !cleanHandle.isEmpty { parts.append(cleanHandle) }
        let domainList = normalizedDomains
        if !domainList.isEmpty { parts.append(domainList.joined(separator: ", ")) }
        if let scope = normalizedScope { parts.append(scope) }
        return parts.joined(separator: " · ")
    }
}

public struct SealedSecretBadge: Codable, Sendable, Equatable, Identifiable {
    public let key: String
    public let sha256Prefix: String
    public let expiresAt: String
    public let burned: Bool
    public var id: String { "\(key):\(sha256Prefix):\(expiresAt):\(burned)" }

    enum CodingKeys: String, CodingKey {
        case key
        case sha256Prefix
        case expiresAt
        case burned
    }

    public init(key: String, sha256Prefix: String, expiresAt: String, burned: Bool) {
        self.key = key
        self.sha256Prefix = sha256Prefix
        self.expiresAt = expiresAt
        self.burned = burned
    }

    public var expiryLabel: String {
        if burned { return "burned" }
        let value = expiresAt
        if value.count >= 16, value[value.index(value.startIndex, offsetBy: 10)] == "T" {
            let start = value.index(value.startIndex, offsetBy: 11)
            return "expires \(value[start...].prefix(5))"
        }
        return "expires \(value)"
    }
}

public struct ChannelLiveStatus: Codable, Sendable, Equatable {
    public let closed: Bool?
    public let stage: String?
    public let label: String?
    public let eta: String?
    public let updatedAt: String?

    public init(
        closed: Bool? = nil,
        stage: String? = nil,
        label: String? = nil,
        eta: String? = nil,
        updatedAt: String? = nil
    ) {
        self.closed = closed
        self.stage = stage
        self.label = label
        self.eta = eta
        self.updatedAt = updatedAt
    }

    public var isActive: Bool {
        closed != true && (ChannelTimelineHelper.trimmed(label) != nil || ChannelTimelineHelper.trimmed(stage) != nil)
    }

    public var title: String? {
        ChannelTimelineHelper.trimmed(label) ?? ChannelTimelineHelper.trimmed(stage)
    }
}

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

public struct ChannelThreadSummary: Codable, Sendable, Identifiable, Equatable {
    public var id: String { threadId.map { "\(chatId)::\($0)" } ?? chatId }
    public let chatId: String
    public var threadId: String?
    public var chatType: String?
    public var displayName: String?
    public var chatName: String?
    public var peerName: String?
    public var peerOpenId: String?
    public var peerProfile: PersonProfileSummary?
    public var chatProfile: ChatProfileSummary?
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
    public var hasUserActor: Bool?
    public var userActorCount: Int?
    public var tags: [String]

    enum CodingKeys: String, CodingKey {
        case chatId, threadId, chatType, displayName, chatName, peerName, peerOpenId, peerProfile, chatProfile
        case activeLiveStage, liveStatus, senderName, senderId
        case lastMessageAt, lastAt, updatedAt, lastText, lastPreview, preview
        case messageCount, count, riskCount, blockedCount, securityEventCount
        case quarantinedCount, openLiveCount, highestSeverity, maxRiskSeverity, severity
        case muted, quarantined, hasUserActor, userActorCount, tags
    }

    public init(
        chatId: String,
        threadId: String? = nil,
        chatType: String? = nil,
        displayName: String? = nil,
        chatName: String? = nil,
        peerName: String? = nil,
        peerOpenId: String? = nil,
        peerProfile: PersonProfileSummary? = nil,
        chatProfile: ChatProfileSummary? = nil,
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
        quarantined: Bool? = nil,
        hasUserActor: Bool? = nil,
        userActorCount: Int? = nil,
        tags: [String] = []
    ) {
        self.chatId = chatId
        self.threadId = threadId
        self.chatType = chatType
        self.displayName = displayName
        self.chatName = chatName
        self.peerName = peerName
        self.peerOpenId = peerOpenId
        self.peerProfile = peerProfile
        self.chatProfile = chatProfile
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
        self.hasUserActor = hasUserActor
        self.userActorCount = userActorCount
        self.tags = tags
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
        peerProfile = try c.decodeIfPresent(PersonProfileSummary.self, forKey: .peerProfile)
        chatProfile = try c.decodeIfPresent(ChatProfileSummary.self, forKey: .chatProfile)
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
        hasUserActor = try c.decodeIfPresent(Bool.self, forKey: .hasUserActor)
        userActorCount = try c.decodeIfPresent(Int.self, forKey: .userActorCount)
        tags = (try? c.decodeIfPresent([String].self, forKey: .tags)) ?? []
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
        try c.encodeIfPresent(peerProfile, forKey: .peerProfile)
        try c.encodeIfPresent(chatProfile, forKey: .chatProfile)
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
        try c.encodeIfPresent(hasUserActor, forKey: .hasUserActor)
        try c.encodeIfPresent(userActorCount, forKey: .userActorCount)
        try c.encode(tags, forKey: .tags)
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

    public var isGroup: Bool { ChannelTimelineHelper.isGroupThread(self) }
    public var hasUserActorValue: Bool { hasUserActor == true || (userActorCount ?? 0) > 0 }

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

public struct ChannelThreadsPage: Codable, Sendable {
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

    public init(
        channelId: String,
        threads: [ChannelThreadSummary],
        nextCursor: String? = nil,
        prevCursor: String? = nil,
        hasMore: Bool = false
    ) {
        self.channelId = channelId
        self.threads = threads
        self.nextCursor = nextCursor
        self.prevCursor = prevCursor
        self.hasMore = hasMore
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

public typealias ChannelThreadsResponse = ChannelThreadsPage
