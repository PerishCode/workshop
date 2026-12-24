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
