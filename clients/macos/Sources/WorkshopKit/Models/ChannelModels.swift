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

extension KeyedDecodingContainer {
    fileprivate func metricInt(_ key: Key) -> Int { (try? decodeIfPresent(Int.self, forKey: key)) ?? 0 }
}

public struct ChannelFunnelMetrics: Codable, Sendable, Equatable {
    public var ingressTotal = 0
    public var handledZeroToken = 0
    public var breakerBlocked = 0
    public var quotaShed = 0
    public var quarantined = 0
    public var alertFolded = 0
    public var wokeTurns = 0
    public var admitted: Int?
    public var filtered: Int?
    public var dropped: Int?
    public var resolvedAdmitted: Int { admitted ?? wokeTurns }
    public var resolvedFiltered: Int { filtered ?? quarantined + handledZeroToken + alertFolded }
    public var resolvedDropped: Int { dropped ?? quotaShed + breakerBlocked }

    public init() {}

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        ingressTotal = c.metricInt(.ingressTotal)
        handledZeroToken = c.metricInt(.handledZeroToken)
        breakerBlocked = c.metricInt(.breakerBlocked)
        quotaShed = c.metricInt(.quotaShed)
        quarantined = c.metricInt(.quarantined)
        alertFolded = c.metricInt(.alertFolded)
        wokeTurns = c.metricInt(.wokeTurns)
        admitted = try c.decodeIfPresent(Int.self, forKey: .admitted)
        filtered = try c.decodeIfPresent(Int.self, forKey: .filtered)
        dropped = try c.decodeIfPresent(Int.self, forKey: .dropped)
    }
}

public struct ChannelDeliveryMetrics: Codable, Sendable, Equatable {
    public var applied = 0
    public var pending = 0
    public var failed = 0
    public var unknown = 0
    public var messageApplied: Int?
    public var messagePending: Int?
    public var messageFailed: Int?
    public var messageUnknown: Int?
    public var ephemeralApplied: Int?
    public var ephemeralFailed: Int?

    public init() {}

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        applied = c.metricInt(.applied)
        pending = c.metricInt(.pending)
        failed = c.metricInt(.failed)
        unknown = c.metricInt(.unknown)
        messageApplied = try c.decodeIfPresent(Int.self, forKey: .messageApplied)
        messagePending = try c.decodeIfPresent(Int.self, forKey: .messagePending)
        messageFailed = try c.decodeIfPresent(Int.self, forKey: .messageFailed)
        messageUnknown = try c.decodeIfPresent(Int.self, forKey: .messageUnknown)
        ephemeralApplied = try c.decodeIfPresent(Int.self, forKey: .ephemeralApplied)
        ephemeralFailed = try c.decodeIfPresent(Int.self, forKey: .ephemeralFailed)
    }
}

public struct ChannelAttributionMetrics: Codable, Sendable, Equatable {
    public var turns = 0
    public var inputTokens = 0
    public var outputTokens = 0
    public var totalTokens = 0
    public var billableTokens: Int?
    public var cachedTokens: Int?

    public init() {}

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        turns = c.metricInt(.turns)
        inputTokens = c.metricInt(.inputTokens)
        outputTokens = c.metricInt(.outputTokens)
        totalTokens = c.metricInt(.totalTokens)
        billableTokens = try c.decodeIfPresent(Int.self, forKey: .billableTokens)
        cachedTokens = try c.decodeIfPresent(Int.self, forKey: .cachedTokens)
    }
}

public struct ChannelMetricRecord: Codable, Sendable, Identifiable, Equatable {
    public var id = ""
    public var name = ""
    public var kind = ""
    public var status = ""
    public var connected = false
    public var lastError: String?
    public var circuitMode = ""
    public var quotaFloorPct = 0
    public var funnel = ChannelFunnelMetrics()
    public var deliveries = ChannelDeliveryMetrics()
    public var attribution = ChannelAttributionMetrics()

    public init() {}

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decodeIfPresent(String.self, forKey: .id) ?? ""
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? ""
        kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? ""
        status = try c.decodeIfPresent(String.self, forKey: .status) ?? ""
        connected = try c.decodeIfPresent(Bool.self, forKey: .connected) ?? false
        lastError = try c.decodeIfPresent(String.self, forKey: .lastError)
        circuitMode = try c.decodeIfPresent(String.self, forKey: .circuitMode) ?? ""
        quotaFloorPct = c.metricInt(.quotaFloorPct)
        funnel = try c.decodeIfPresent(ChannelFunnelMetrics.self, forKey: .funnel) ?? .init()
        deliveries = try c.decodeIfPresent(ChannelDeliveryMetrics.self, forKey: .deliveries) ?? .init()
        attribution = try c.decodeIfPresent(ChannelAttributionMetrics.self, forKey: .attribution) ?? .init()
    }
}

public struct ChannelSummaryMetrics: Codable, Sendable, Equatable {
    public var totalChannels = 0
    public var connectedChannels = 0
    public var degradedChannels = 0
    public var pausedChannels = 0
    public var ingressTotal = 0
    public var handledZeroToken = 0
    public var breakerBlocked = 0
    public var quotaShed = 0
    public var quarantined = 0
    public var alertFolded = 0
    public var wokeTurns = 0
    public var deliveriesApplied = 0
    public var deliveriesPending = 0
    public var deliveriesFailed = 0
    public var deliveriesUnknown = 0
    public var attributedTokens = 0
    public var admitted: Int?
    public var filtered: Int?
    public var dropped: Int?
    public var messageDeliveriesApplied: Int?
    public var messageDeliveriesPending: Int?
    public var messageDeliveriesFailed: Int?
    public var messageDeliveriesUnknown: Int?
    public var ephemeralDeliveriesApplied: Int?
    public var ephemeralDeliveriesFailed: Int?
    public var attributedBillableTokens: Int?
    public var attributedTurns: Int?
    public var resolvedAdmitted: Int { admitted ?? wokeTurns }
    public var resolvedFiltered: Int { filtered ?? quarantined + handledZeroToken + alertFolded }
    public var resolvedDropped: Int { dropped ?? quotaShed + breakerBlocked }

    public init() {}

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        totalChannels = c.metricInt(.totalChannels)
        connectedChannels = c.metricInt(.connectedChannels)
        degradedChannels = c.metricInt(.degradedChannels)
        pausedChannels = c.metricInt(.pausedChannels)
        ingressTotal = c.metricInt(.ingressTotal)
        handledZeroToken = c.metricInt(.handledZeroToken)
        breakerBlocked = c.metricInt(.breakerBlocked)
        quotaShed = c.metricInt(.quotaShed)
        quarantined = c.metricInt(.quarantined)
        alertFolded = c.metricInt(.alertFolded)
        wokeTurns = c.metricInt(.wokeTurns)
        deliveriesApplied = c.metricInt(.deliveriesApplied)
        deliveriesPending = c.metricInt(.deliveriesPending)
        deliveriesFailed = c.metricInt(.deliveriesFailed)
        deliveriesUnknown = c.metricInt(.deliveriesUnknown)
        attributedTokens = c.metricInt(.attributedTokens)
        admitted = try c.decodeIfPresent(Int.self, forKey: .admitted)
        filtered = try c.decodeIfPresent(Int.self, forKey: .filtered)
        dropped = try c.decodeIfPresent(Int.self, forKey: .dropped)
        messageDeliveriesApplied = try c.decodeIfPresent(Int.self, forKey: .messageDeliveriesApplied)
        messageDeliveriesPending = try c.decodeIfPresent(Int.self, forKey: .messageDeliveriesPending)
        messageDeliveriesFailed = try c.decodeIfPresent(Int.self, forKey: .messageDeliveriesFailed)
        messageDeliveriesUnknown = try c.decodeIfPresent(Int.self, forKey: .messageDeliveriesUnknown)
        ephemeralDeliveriesApplied = try c.decodeIfPresent(Int.self, forKey: .ephemeralDeliveriesApplied)
        ephemeralDeliveriesFailed = try c.decodeIfPresent(Int.self, forKey: .ephemeralDeliveriesFailed)
        attributedBillableTokens = try c.decodeIfPresent(Int.self, forKey: .attributedBillableTokens)
        attributedTurns = try c.decodeIfPresent(Int.self, forKey: .attributedTurns)
    }
}

public struct ChannelOverviewRecord: Codable, Sendable, Equatable {
    public var window = ""
    public var summary = ChannelSummaryMetrics()
    public var channels: [ChannelMetricRecord] = []

    public init() {}
}

public enum ChannelPanel: String, CaseIterable, Identifiable, Sendable {
    case direct
    case group

    public var id: String { rawValue }
    public var chatType: String { self == .direct ? "p2p" : "group" }
    public var label: String { self == .direct ? "账号" : "群聊" }
}
