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
        wastedTokens: Int64 = 0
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
    }
}

public struct UsageMetricsRecord: Codable, Sendable, Equatable {
    public var total: TokenUsageRecord
    public var cacheHitRate: Double
    public var turns: Int64
    public var byHarness: [UsageBucketRecord]
    public var byModel: [UsageBucketRecord]
    public var byGroup: [UsageBucketRecord]
    public var uncachedInput: Int64
    public var billableTokens: Int64

    public init(
        total: TokenUsageRecord = TokenUsageRecord(),
        cacheHitRate: Double = 0,
        turns: Int64 = 0,
        byHarness: [UsageBucketRecord] = [],
        byModel: [UsageBucketRecord] = [],
        byGroup: [UsageBucketRecord] = [],
        uncachedInput: Int64 = 0,
        billableTokens: Int64 = 0
    ) {
        self.total = total
        self.cacheHitRate = cacheHitRate
        self.turns = turns
        self.byHarness = byHarness
        self.byModel = byModel
        self.byGroup = byGroup
        self.uncachedInput = uncachedInput
        self.billableTokens = billableTokens
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        total = try container.decodeIfPresent(TokenUsageRecord.self, forKey: .total) ?? TokenUsageRecord()
        cacheHitRate = try container.decodeIfPresent(Double.self, forKey: .cacheHitRate) ?? 0
        turns = try container.decodeIfPresent(Int64.self, forKey: .turns) ?? 0
        byHarness = try container.decodeIfPresent([UsageBucketRecord].self, forKey: .byHarness) ?? []
        byModel = try container.decodeIfPresent([UsageBucketRecord].self, forKey: .byModel) ?? []
        byGroup = try container.decodeIfPresent([UsageBucketRecord].self, forKey: .byGroup) ?? []
        uncachedInput = try container.decodeIfPresent(Int64.self, forKey: .uncachedInput) ?? 0
        billableTokens = try container.decodeIfPresent(Int64.self, forKey: .billableTokens) ?? 0
    }
}

public struct DashboardRecord: Codable, Sendable, Equatable {
    public var usage: UsageMetricsRecord
    public var window: String

    public init(usage: UsageMetricsRecord = UsageMetricsRecord(), window: String = "6h") {
        self.usage = usage
        self.window = window
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        usage = try container.decodeIfPresent(UsageMetricsRecord.self, forKey: .usage) ?? UsageMetricsRecord()
        window = try container.decodeIfPresent(String.self, forKey: .window) ?? "all"
    }
}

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
        cacheHitPct: Double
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
    }
}
