import Foundation

public struct FleetRecord: Codable, Sendable, Equatable {
    public var workingAgents: Int64?
    public var idleAgents: Int64?

    public init(workingAgents: Int64? = nil, idleAgents: Int64? = nil) {
        self.workingAgents = workingAgents
        self.idleAgents = idleAgents
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        workingAgents = try container.decodeIfPresent(Int64.self, forKey: .workingAgents)
        idleAgents = try container.decodeIfPresent(Int64.self, forKey: .idleAgents)
    }
}

public struct QualityRecord: Codable, Sendable, Equatable {
    public var activeOpenTasks: Int64?
    public var awaitingReviewTasks: Int64?
    public var verifiedTasks: Int64?
    public var terminalSettlementRate: Double?

    public init(
        activeOpenTasks: Int64? = nil,
        awaitingReviewTasks: Int64? = nil,
        verifiedTasks: Int64? = nil,
        terminalSettlementRate: Double? = nil
    ) {
        self.activeOpenTasks = activeOpenTasks
        self.awaitingReviewTasks = awaitingReviewTasks
        self.verifiedTasks = verifiedTasks
        self.terminalSettlementRate = terminalSettlementRate
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        activeOpenTasks = try container.decodeIfPresent(Int64.self, forKey: .activeOpenTasks)
        awaitingReviewTasks = try container.decodeIfPresent(Int64.self, forKey: .awaitingReviewTasks)
        verifiedTasks = try container.decodeIfPresent(Int64.self, forKey: .verifiedTasks)
        terminalSettlementRate = try container.decodeIfPresent(Double.self, forKey: .terminalSettlementRate)
    }
}

public struct EfficiencyRecord: Codable, Sendable, Equatable {
    public var coordinationQuotaShare: Double?
    public var execTokensPerCompletedTask: Double?

    public init(
        coordinationQuotaShare: Double? = nil,
        execTokensPerCompletedTask: Double? = nil
    ) {
        self.coordinationQuotaShare = coordinationQuotaShare
        self.execTokensPerCompletedTask = execTokensPerCompletedTask
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        coordinationQuotaShare = try container.decodeIfPresent(Double.self, forKey: .coordinationQuotaShare)
        execTokensPerCompletedTask = try container.decodeIfPresent(Double.self, forKey: .execTokensPerCompletedTask)
    }
}

public struct OperationsRecord: Codable, Sendable, Equatable {
    public var repeatedPrefixAlerts24h: Int64?
    public var firingPrefixAlerts: Int64?

    public init(
        repeatedPrefixAlerts24h: Int64? = nil,
        firingPrefixAlerts: Int64? = nil
    ) {
        self.repeatedPrefixAlerts24h = repeatedPrefixAlerts24h
        self.firingPrefixAlerts = firingPrefixAlerts
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        repeatedPrefixAlerts24h = try container.decodeIfPresent(Int64.self, forKey: .repeatedPrefixAlerts24h)
        firingPrefixAlerts = try container.decodeIfPresent(Int64.self, forKey: .firingPrefixAlerts)
    }
}

public struct ActiveInitiativeGroupRecord: Codable, Sendable, Equatable, Identifiable {
    private enum CodingKeys: String, CodingKey {
        case groupId, title, status, currentFocus, currentFocusKind, deputyLabel, domainLabel
        case queuedDispatches, pendingDecisions, nextTimerAt, lastActivityAt, latestDispatchSummary
        case activeOpenTasks, workingAgents, blockedTasks, firingAlerts, awaitingReviewTasks
    }
    public var id: String { groupId }
    public var groupId: String
    public var title: String
    public var status: String
    public var currentFocus: String?
    public var hasExplicitCurrentFocus: Bool
    public var currentFocusKind: String?
    public var deputyLabel: String?
    public var domainLabel: String?
    public var queuedDispatches: Int64
    public var pendingDecisions: Int64
    public var nextTimerAt: String?
    public var lastActivityAt: String?
    public var latestDispatchSummary: String?
    public var activeOpenTasks: Int64
    public var workingAgents: Int64
    public var blockedTasks: Int64
    public var firingAlerts: Int64
    public var awaitingReviewTasks: Int64

    public init(
        groupId: String,
        title: String,
        status: String = "idle",
        currentFocus: String? = nil,
        hasExplicitCurrentFocus: Bool = false,
        currentFocusKind: String? = nil,
        deputyLabel: String? = nil,
        domainLabel: String? = nil,
        queuedDispatches: Int64 = 0,
        pendingDecisions: Int64 = 0,
        nextTimerAt: String? = nil,
        lastActivityAt: String? = nil,
        latestDispatchSummary: String? = nil,
        activeOpenTasks: Int64 = 0,
        workingAgents: Int64 = 0,
        blockedTasks: Int64 = 0,
        firingAlerts: Int64 = 0,
        awaitingReviewTasks: Int64 = 0
    ) {
        self.groupId = groupId
        self.title = title
        self.status = status
        self.currentFocus = currentFocus
        self.hasExplicitCurrentFocus = hasExplicitCurrentFocus
        self.currentFocusKind = currentFocusKind
        self.deputyLabel = deputyLabel
        self.domainLabel = domainLabel
        self.queuedDispatches = queuedDispatches
        self.pendingDecisions = pendingDecisions
        self.nextTimerAt = nextTimerAt
        self.lastActivityAt = lastActivityAt
        self.latestDispatchSummary = latestDispatchSummary
        self.activeOpenTasks = activeOpenTasks
        self.workingAgents = workingAgents
        self.blockedTasks = blockedTasks
        self.firingAlerts = firingAlerts
        self.awaitingReviewTasks = awaitingReviewTasks
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        groupId = try container.decode(String.self, forKey: .groupId)
        title = try container.decodeIfPresent(String.self, forKey: .title) ?? groupId
        status = try container.decodeIfPresent(String.self, forKey: .status) ?? "idle"
        hasExplicitCurrentFocus = container.contains(.currentFocus)
        currentFocus = try container.decodeIfPresent(String.self, forKey: .currentFocus)
        currentFocusKind = try container.decodeIfPresent(String.self, forKey: .currentFocusKind)
        deputyLabel = try container.decodeIfPresent(String.self, forKey: .deputyLabel)
        domainLabel = try container.decodeIfPresent(String.self, forKey: .domainLabel)
        queuedDispatches = try container.decodeIfPresent(Int64.self, forKey: .queuedDispatches) ?? 0
        pendingDecisions = try container.decodeIfPresent(Int64.self, forKey: .pendingDecisions) ?? 0
        nextTimerAt = try container.decodeIfPresent(String.self, forKey: .nextTimerAt)
        lastActivityAt = try container.decodeIfPresent(String.self, forKey: .lastActivityAt)
        latestDispatchSummary = try container.decodeIfPresent(String.self, forKey: .latestDispatchSummary)
        activeOpenTasks = try container.decodeIfPresent(Int64.self, forKey: .activeOpenTasks) ?? 0
        workingAgents = try container.decodeIfPresent(Int64.self, forKey: .workingAgents) ?? 0
        blockedTasks = try container.decodeIfPresent(Int64.self, forKey: .blockedTasks) ?? 0
        firingAlerts = try container.decodeIfPresent(Int64.self, forKey: .firingAlerts) ?? 0
        awaitingReviewTasks = try container.decodeIfPresent(Int64.self, forKey: .awaitingReviewTasks) ?? 0
    }
}

public struct DashboardInitiativesSummaryRecord: Codable, Sendable, Equatable {
    private enum CodingKeys: String, CodingKey {
        case pendingInteractions, queuedDispatches, activeTimers, idleGroupsCount, activeGroups, idleGroups
    }
    public var pendingInteractions: Int64
    public var queuedDispatches: Int64
    public var activeTimers: Int64
    public var idleGroupsCount: Int64
    public var activeGroups: [ActiveInitiativeGroupRecord]
    public var idleGroups: [ActiveInitiativeGroupRecord]

    public init(
        pendingInteractions: Int64 = 0,
        queuedDispatches: Int64 = 0,
        activeTimers: Int64 = 0,
        idleGroupsCount: Int64 = 0,
        activeGroups: [ActiveInitiativeGroupRecord] = [],
        idleGroups: [ActiveInitiativeGroupRecord] = []
    ) {
        self.pendingInteractions = pendingInteractions
        self.queuedDispatches = queuedDispatches
        self.activeTimers = activeTimers
        self.idleGroupsCount = idleGroupsCount
        self.activeGroups = activeGroups
        self.idleGroups = idleGroups
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        pendingInteractions = try container.decodeIfPresent(Int64.self, forKey: .pendingInteractions) ?? 0
        queuedDispatches = try container.decodeIfPresent(Int64.self, forKey: .queuedDispatches) ?? 0
        activeTimers = try container.decodeIfPresent(Int64.self, forKey: .activeTimers) ?? 0
        idleGroupsCount = try container.decodeIfPresent(Int64.self, forKey: .idleGroupsCount) ?? 0
        activeGroups = try container.decodeIfPresent([ActiveInitiativeGroupRecord].self, forKey: .activeGroups) ?? []
        idleGroups = try container.decodeIfPresent([ActiveInitiativeGroupRecord].self, forKey: .idleGroups) ?? []
    }
}

public struct DashboardCommandRecord: Codable, Sendable, Equatable {
    public var initiatives: DashboardInitiativesSummaryRecord?

    public init(initiatives: DashboardInitiativesSummaryRecord? = nil) {
        self.initiatives = initiatives
    }
}

public struct WorkstreamDomainGroup: Sendable, Equatable, Identifiable {
    public var id: String { domain }
    public let domain: String
    public let records: [ActiveInitiativeGroupRecord]
    public var activeOpenTasks: Int64 { records.reduce(0) { $0 + $1.activeOpenTasks } }
    public var workingAgents: Int64 { records.reduce(0) { $0 + $1.workingAgents } }

    public init(domain: String, records: [ActiveInitiativeGroupRecord]) {
        self.domain = domain
        self.records = records
    }
}
