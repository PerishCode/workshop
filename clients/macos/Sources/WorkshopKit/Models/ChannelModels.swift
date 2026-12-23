import Foundation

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
    case user

    public var id: String { rawValue }
    public var label: String {
        switch self {
        case .all: "All"
        case .risk: "Risk"
        case .quarantined: "Quarantined"
        case .blocked: "Blocked"
        case .user: "User"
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
        kind: String? = "webhook",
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

public struct ChannelRuleRecord: Codable, Sendable, Identifiable, Equatable {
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

public typealias ChannelRule = ChannelRuleRecord

public struct ChannelThreadTagsResponse: Codable, Sendable, Equatable {
    public let chatId: String
    public let tags: [String]

    public init(chatId: String, tags: [String]) {
        self.chatId = chatId
        self.tags = tags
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

    public init(
        id: String,
        groupId: String? = nil,
        groupTitle: String? = nil,
        sourceIngressId: String? = nil,
        externalOrigin: Bool? = nil,
        readOnlyMandate: Bool? = nil,
        createdAt: String? = nil
    ) {
        self.id = id
        self.groupId = groupId
        self.groupTitle = groupTitle
        self.sourceIngressId = sourceIngressId
        self.externalOrigin = externalOrigin
        self.readOnlyMandate = readOnlyMandate
        self.createdAt = createdAt
    }
}

public enum ChannelPanel: String, CaseIterable, Identifiable, Sendable {
    case direct
    case group

    public var id: String { rawValue }
    public var chatType: String { self == .direct ? "p2p" : "group" }
    public var label: String { self == .direct ? "账号" : "群聊" }
}
