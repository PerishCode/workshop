import Foundation

public enum ModelMetricMode: String, Codable, Sendable, CaseIterable, Identifiable {
    case quota
    case billable
    case raw
    case turns

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .quota: "Est. Quota Units"
        case .billable: "Billable Tokens"
        case .raw: "Raw Tokens"
        case .turns: "Turns"
        }
    }

    public var shortLabel: String {
        switch self {
        case .quota: "Quota"
        case .billable: "Billable"
        case .raw: "Raw"
        case .turns: "Turns"
        }
    }
}

public struct UsageBreakdownRecord: Codable, Sendable, Equatable {
    public var byRole: [UsageBucketRecord]?
    public var coordinationByOrigin: [UsageBucketRecord]?

    public init(
        byRole: [UsageBucketRecord]? = nil,
        coordinationByOrigin: [UsageBucketRecord]? = nil
    ) {
        self.byRole = byRole
        self.coordinationByOrigin = coordinationByOrigin
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        byRole = try container.decodeIfPresent([UsageBucketRecord].self, forKey: .byRole)
        coordinationByOrigin = try container.decodeIfPresent(
            [UsageBucketRecord].self,
            forKey: .coordinationByOrigin
        )
    }
}

public struct CoordExecSplitSummary: Equatable, Sendable {
    public let coordTurns: Int64
    public let execTurns: Int64
    public let coordBillable: Int64
    public let execBillable: Int64
    public let coordQuotaUnits: Double
    public let execQuotaUnits: Double
    public let turnsCoordPct: Double
    public let billableCoordPct: Double
    public let quotaCoordPct: Double
    public let source: String

    public var totalTurns: Int64 { coordTurns + execTurns }
    public var totalBillable: Int64 { coordBillable + execBillable }
    public var totalQuotaUnits: Double { coordQuotaUnits + execQuotaUnits }
    public var hasData: Bool { totalTurns > 0 || totalBillable > 0 || totalQuotaUnits > 0 }

    public init(
        coordTurns: Int64 = 0,
        execTurns: Int64 = 0,
        coordBillable: Int64 = 0,
        execBillable: Int64 = 0,
        coordQuotaUnits: Double = 0,
        execQuotaUnits: Double = 0,
        turnsCoordPct: Double = 0,
        billableCoordPct: Double = 0,
        quotaCoordPct: Double = 0,
        source: String = "none"
    ) {
        self.coordTurns = coordTurns
        self.execTurns = execTurns
        self.coordBillable = coordBillable
        self.execBillable = execBillable
        self.coordQuotaUnits = coordQuotaUnits
        self.execQuotaUnits = execQuotaUnits
        self.turnsCoordPct = turnsCoordPct
        self.billableCoordPct = billableCoordPct
        self.quotaCoordPct = quotaCoordPct
        self.source = source
    }
}

public struct OriginRelayRow: Equatable, Sendable, Identifiable {
    public var id: String { key }
    public let key: String
    public let label: String
    public let turns: Int64
    public let billable: Int64
    public let billableSharePct: Double
    public let zeroToolTurns: Int64
    public let oneToolTurns: Int64
    public let lowToolRelayPct: Double
    public let hasRelayCounts: Bool

    public init(
        key: String,
        label: String,
        turns: Int64,
        billable: Int64,
        billableSharePct: Double,
        zeroToolTurns: Int64,
        oneToolTurns: Int64,
        lowToolRelayPct: Double,
        hasRelayCounts: Bool
    ) {
        self.key = key
        self.label = label
        self.turns = turns
        self.billable = billable
        self.billableSharePct = billableSharePct
        self.zeroToolTurns = zeroToolTurns
        self.oneToolTurns = oneToolTurns
        self.lowToolRelayPct = lowToolRelayPct
        self.hasRelayCounts = hasRelayCounts
    }
}
