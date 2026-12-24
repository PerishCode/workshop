import Foundation

public enum TelemetryWindow: String, Codable, Sendable, CaseIterable, Identifiable {
    case hours1 = "1h"
    case hours6 = "6h"
    case hours24 = "24h"
    case days7 = "7d"

    public var id: String { rawValue }
    public var label: String { rawValue }

    public var isTrailingHistorical: Bool {
        self == .hours24 || self == .days7
    }

    public var trailingCaption: String? {
        guard isTrailingHistorical else { return nil }
        return "Trailing \(rawValue) window includes historical pre-upgrade traffic."
    }

    public static func parse(_ raw: String) -> TelemetryWindow? {
        let normalized = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return TelemetryWindow(rawValue: normalized)
    }
}

public enum TokenDisplayMode: String, Codable, Sendable, CaseIterable, Identifiable {
    case billable
    case all

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .billable: "Billable (Uncached + Output)"
        case .all: "All (incl. Cached)"
        }
    }

    public var shortLabel: String {
        switch self {
        case .billable: "Billable"
        case .all: "All"
        }
    }
}

public struct TokenUsageRecord: Codable, Sendable, Equatable {
    public var input: Int64
    public var output: Int64
    public var cached: Int64
    public var total: Int64
    public var contextUsed: Int64
    public var contextLimit: Int64

    public init(
        input: Int64 = 0,
        output: Int64 = 0,
        cached: Int64 = 0,
        total: Int64 = 0,
        contextUsed: Int64 = 0,
        contextLimit: Int64 = 0
    ) {
        self.input = input
        self.output = output
        self.cached = cached
        self.total = total
        self.contextUsed = contextUsed
        self.contextLimit = contextLimit
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        input = try container.decodeIfPresent(Int64.self, forKey: .input) ?? 0
        output = try container.decodeIfPresent(Int64.self, forKey: .output) ?? 0
        cached = try container.decodeIfPresent(Int64.self, forKey: .cached) ?? 0
        total = try container.decodeIfPresent(Int64.self, forKey: .total) ?? 0
        contextUsed = try container.decodeIfPresent(Int64.self, forKey: .contextUsed) ?? 0
        contextLimit = try container.decodeIfPresent(Int64.self, forKey: .contextLimit) ?? 0
    }
}

public struct UsageBucketRecord: Codable, Sendable, Equatable, Identifiable {
    public var id: String { key }
    public var key: String
    public var label: String
    public var turns: Int64
    public var usage: TokenUsageRecord
    public var durationMs: Int64
    public var completedTurns: Int64
    public var endedTurns: Int64
    public var successRate: Double
    public var billableTokens: Int64
    public var wastedTokens: Int64
    public var cacheHitPct: Double?
    public var quotaWeight: Double?
    public var weightedQuotaUnits: Double?
    public var effectiveWeight: Double?
    public var coordTurns: Int64?
    public var execTurns: Int64?
    public var coordBillable: Int64?
    public var execBillable: Int64?
    public var zeroToolTurns: Int64?
    public var oneToolTurns: Int64?

    public init(
        key: String,
        label: String,
        turns: Int64 = 0,
        usage: TokenUsageRecord = TokenUsageRecord(),
        durationMs: Int64 = 0,
        completedTurns: Int64 = 0,
        endedTurns: Int64 = 0,
        successRate: Double = 0,
        billableTokens: Int64 = 0,
        wastedTokens: Int64 = 0,
        cacheHitPct: Double? = nil,
        quotaWeight: Double? = nil,
        weightedQuotaUnits: Double? = nil,
        effectiveWeight: Double? = nil,
        coordTurns: Int64? = nil,
        execTurns: Int64? = nil,
        coordBillable: Int64? = nil,
        execBillable: Int64? = nil,
        zeroToolTurns: Int64? = nil,
        oneToolTurns: Int64? = nil
    ) {
        self.key = key
        self.label = label
        self.turns = turns
        self.usage = usage
        self.durationMs = durationMs
        self.completedTurns = completedTurns
        self.endedTurns = endedTurns
        self.successRate = successRate
        self.billableTokens = billableTokens
        self.wastedTokens = wastedTokens
        self.cacheHitPct = cacheHitPct
        self.quotaWeight = quotaWeight
        self.weightedQuotaUnits = weightedQuotaUnits
        self.effectiveWeight = effectiveWeight
        self.coordTurns = coordTurns
        self.execTurns = execTurns
        self.coordBillable = coordBillable
        self.execBillable = execBillable
        self.zeroToolTurns = zeroToolTurns
        self.oneToolTurns = oneToolTurns
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        key = try container.decode(String.self, forKey: .key)
        label = try container.decodeIfPresent(String.self, forKey: .label) ?? key
        turns = try container.decodeIfPresent(Int64.self, forKey: .turns) ?? 0
        usage = try container.decodeIfPresent(TokenUsageRecord.self, forKey: .usage) ?? TokenUsageRecord()
        durationMs = try container.decodeIfPresent(Int64.self, forKey: .durationMs) ?? 0
        completedTurns = try container.decodeIfPresent(Int64.self, forKey: .completedTurns) ?? 0
        endedTurns = try container.decodeIfPresent(Int64.self, forKey: .endedTurns) ?? 0
        successRate = try container.decodeIfPresent(Double.self, forKey: .successRate) ?? 0
        billableTokens = try container.decodeIfPresent(Int64.self, forKey: .billableTokens) ?? 0
        wastedTokens = try container.decodeIfPresent(Int64.self, forKey: .wastedTokens) ?? 0
        cacheHitPct = try container.decodeIfPresent(Double.self, forKey: .cacheHitPct)
        quotaWeight = try container.decodeIfPresent(Double.self, forKey: .quotaWeight)
        weightedQuotaUnits = try container.decodeIfPresent(Double.self, forKey: .weightedQuotaUnits)
        effectiveWeight = try container.decodeIfPresent(Double.self, forKey: .effectiveWeight)
        coordTurns = try container.decodeIfPresent(Int64.self, forKey: .coordTurns)
        execTurns = try container.decodeIfPresent(Int64.self, forKey: .execTurns)
        coordBillable = try container.decodeIfPresent(Int64.self, forKey: .coordBillable)
        execBillable = try container.decodeIfPresent(Int64.self, forKey: .execBillable)
        zeroToolTurns = try container.decodeIfPresent(Int64.self, forKey: .zeroToolTurns)
        oneToolTurns = try container.decodeIfPresent(Int64.self, forKey: .oneToolTurns)
    }
}

public struct UsageMetricsRecord: Codable, Sendable, Equatable {
    public var total: TokenUsageRecord
    public var cacheHitRate: Double
    public var turns: Int64
    public var byHarness: [UsageBucketRecord]
    public var byModel: [UsageBucketRecord]
    public var byGroup: [UsageBucketRecord]
    public var byRole: [UsageBucketRecord]
    public var coordinationByOrigin: [UsageBucketRecord]
    public var breakdown: UsageBreakdownRecord?
    public var uncachedInput: Int64
    public var billableTokens: Int64
    public var exactQuotaUnits: Double?

    public init(
        total: TokenUsageRecord = TokenUsageRecord(),
        cacheHitRate: Double = 0,
        turns: Int64 = 0,
        byHarness: [UsageBucketRecord] = [],
        byModel: [UsageBucketRecord] = [],
        byGroup: [UsageBucketRecord] = [],
        byRole: [UsageBucketRecord] = [],
        coordinationByOrigin: [UsageBucketRecord] = [],
        breakdown: UsageBreakdownRecord? = nil,
        uncachedInput: Int64 = 0,
        billableTokens: Int64 = 0,
        exactQuotaUnits: Double? = nil
    ) {
        self.total = total
        self.cacheHitRate = cacheHitRate
        self.turns = turns
        self.byHarness = byHarness
        self.byModel = byModel
        self.byGroup = byGroup
        self.byRole = byRole
        self.coordinationByOrigin = coordinationByOrigin
        self.breakdown = breakdown
        self.uncachedInput = uncachedInput
        self.billableTokens = billableTokens
        self.exactQuotaUnits = exactQuotaUnits
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        total = try container.decodeIfPresent(TokenUsageRecord.self, forKey: .total) ?? TokenUsageRecord()
        cacheHitRate = try container.decodeIfPresent(Double.self, forKey: .cacheHitRate) ?? 0
        turns = try container.decodeIfPresent(Int64.self, forKey: .turns) ?? 0
        byHarness = try container.decodeIfPresent([UsageBucketRecord].self, forKey: .byHarness) ?? []
        byModel = try container.decodeIfPresent([UsageBucketRecord].self, forKey: .byModel) ?? []
        byGroup = try container.decodeIfPresent([UsageBucketRecord].self, forKey: .byGroup) ?? []
        let nested = try container.decodeIfPresent(UsageBreakdownRecord.self, forKey: .breakdown)
        let topRoles = try container.decodeIfPresent([UsageBucketRecord].self, forKey: .byRole)
        let topOrigins = try container.decodeIfPresent([UsageBucketRecord].self, forKey: .coordinationByOrigin)
        breakdown = nested
        byRole = nested?.byRole ?? topRoles ?? []
        coordinationByOrigin = nested?.coordinationByOrigin ?? topOrigins ?? []
        uncachedInput = try container.decodeIfPresent(Int64.self, forKey: .uncachedInput) ?? 0
        billableTokens = try container.decodeIfPresent(Int64.self, forKey: .billableTokens) ?? 0
        exactQuotaUnits = try container.decodeIfPresent(Double.self, forKey: .exactQuotaUnits)
    }
}

public struct DashboardRecord: Codable, Sendable, Equatable {
    public var usage: UsageMetricsRecord
    public var window: String
    public var fleet: FleetRecord?
    public var quality: QualityRecord?
    public var efficiency: EfficiencyRecord?
    public var operations: OperationsRecord?
    public var command: DashboardCommandRecord?

    public init(
        usage: UsageMetricsRecord = UsageMetricsRecord(),
        window: String = "6h",
        fleet: FleetRecord? = nil,
        quality: QualityRecord? = nil,
        efficiency: EfficiencyRecord? = nil,
        operations: OperationsRecord? = nil,
        command: DashboardCommandRecord? = nil
    ) {
        self.usage = usage
        self.window = window
        self.fleet = fleet
        self.quality = quality
        self.efficiency = efficiency
        self.operations = operations
        self.command = command
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        usage = try container.decodeIfPresent(UsageMetricsRecord.self, forKey: .usage) ?? UsageMetricsRecord()
        window = try container.decodeIfPresent(String.self, forKey: .window) ?? "all"
        fleet = try container.decodeIfPresent(FleetRecord.self, forKey: .fleet)
        quality = try container.decodeIfPresent(QualityRecord.self, forKey: .quality)
        efficiency = try container.decodeIfPresent(EfficiencyRecord.self, forKey: .efficiency)
        operations = try container.decodeIfPresent(OperationsRecord.self, forKey: .operations)
        command = try container.decodeIfPresent(DashboardCommandRecord.self, forKey: .command)
    }
}

public typealias DashboardSummaryRecord = DashboardRecord

public struct ModelUsageRow: Equatable, Sendable, Identifiable {
    public var id: String { key }
    public let key: String
    public let harness: String
    public let model: String
    public let turns: Int64
    public let uncachedInput: Int64
    public let cached: Int64
    public let output: Int64
    public let total: Int64
    public let billable: Int64
    public let cacheHitPct: Double
    public let turnsSharePct: Double
    public let billableSharePct: Double
    public let rawSharePct: Double
    public let quotaWeight: Double
    public let effectiveWeight: Double
    public let weightedQuotaUnits: Double
    public let quotaSharePct: Double
    public let coordTurns: Int64?
    public let execTurns: Int64?
    public let coordBillable: Int64?
    public let execBillable: Int64?

    public init(
        key: String,
        harness: String,
        model: String,
        turns: Int64,
        uncachedInput: Int64,
        cached: Int64,
        output: Int64,
        total: Int64,
        billable: Int64,
        cacheHitPct: Double,
        turnsSharePct: Double = 0,
        billableSharePct: Double = 0,
        rawSharePct: Double = 0,
        quotaWeight: Double = 1.0,
        effectiveWeight: Double = 1.0,
        weightedQuotaUnits: Double = 0,
        quotaSharePct: Double = 0,
        coordTurns: Int64? = nil,
        execTurns: Int64? = nil,
        coordBillable: Int64? = nil,
        execBillable: Int64? = nil
    ) {
        self.key = key
        self.harness = harness
        self.model = model
        self.turns = turns
        self.uncachedInput = uncachedInput
        self.cached = cached
        self.output = output
        self.total = total
        self.billable = billable
        self.cacheHitPct = cacheHitPct
        self.turnsSharePct = turnsSharePct
        self.billableSharePct = billableSharePct
        self.rawSharePct = rawSharePct
        self.quotaWeight = quotaWeight
        self.effectiveWeight = effectiveWeight
        self.weightedQuotaUnits = weightedQuotaUnits
        self.quotaSharePct = quotaSharePct
        self.coordTurns = coordTurns
        self.execTurns = execTurns
        self.coordBillable = coordBillable
        self.execBillable = execBillable
    }
}
