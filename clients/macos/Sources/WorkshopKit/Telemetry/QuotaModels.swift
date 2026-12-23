import Foundation

public struct QuotaBucketRecord: Codable, Sendable, Equatable, Identifiable {
    public var id: String
    public var label: String
    public var window: String
    public var remainingPct: Double
    public var usedPct: Double
    public var resetAt: String?
    public var detail: String?

    public init(
        id: String,
        label: String,
        window: String,
        remainingPct: Double,
        usedPct: Double = 0,
        resetAt: String? = nil,
        detail: String? = nil
    ) {
        self.id = id
        self.label = label
        self.window = window
        self.remainingPct = remainingPct
        self.usedPct = usedPct
        self.resetAt = resetAt
        self.detail = detail
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decodeIfPresent(String.self, forKey: .id) ?? ""
        label = try container.decodeIfPresent(String.self, forKey: .label) ?? id
        window = try container.decodeIfPresent(String.self, forKey: .window) ?? ""
        remainingPct = try container.decodeIfPresent(Double.self, forKey: .remainingPct) ?? 0
        usedPct = try container.decodeIfPresent(Double.self, forKey: .usedPct) ?? 0
        resetAt = try container.decodeIfPresent(String.self, forKey: .resetAt)
        detail = try container.decodeIfPresent(String.self, forKey: .detail)
    }
}

public struct QuotaProviderRecord: Codable, Sendable, Equatable, Identifiable {
    public var id: String
    public var label: String
    public var status: String
    public var plan: String?
    public var creditsBalance: Double?
    public var buckets: [QuotaBucketRecord]
    public var error: String?
    public var updatedAt: String

    public init(
        id: String,
        label: String,
        status: String = "ok",
        plan: String? = nil,
        creditsBalance: Double? = nil,
        buckets: [QuotaBucketRecord] = [],
        error: String? = nil,
        updatedAt: String = ""
    ) {
        self.id = id
        self.label = label
        self.status = status
        self.plan = plan
        self.creditsBalance = creditsBalance
        self.buckets = buckets
        self.error = error
        self.updatedAt = updatedAt
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decodeIfPresent(String.self, forKey: .id) ?? ""
        label = try container.decodeIfPresent(String.self, forKey: .label) ?? id
        status = try container.decodeIfPresent(String.self, forKey: .status) ?? "unavailable"
        plan = try container.decodeIfPresent(String.self, forKey: .plan)
        creditsBalance = try container.decodeIfPresent(Double.self, forKey: .creditsBalance)
        buckets = try container.decodeIfPresent([QuotaBucketRecord].self, forKey: .buckets) ?? []
        error = try container.decodeIfPresent(String.self, forKey: .error)
        updatedAt = try container.decodeIfPresent(String.self, forKey: .updatedAt) ?? ""
    }
}

public struct QuotaSnapshotRecord: Codable, Sendable, Equatable {
    public var providers: [QuotaProviderRecord]
    public var refreshedAt: String?
    public var refreshing: Bool

    public init(providers: [QuotaProviderRecord] = [], refreshedAt: String? = nil, refreshing: Bool = false) {
        self.providers = providers
        self.refreshedAt = refreshedAt
        self.refreshing = refreshing
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        providers = try container.decodeIfPresent([QuotaProviderRecord].self, forKey: .providers) ?? []
        refreshedAt = try container.decodeIfPresent(String.self, forKey: .refreshedAt)
        refreshing = try container.decodeIfPresent(Bool.self, forKey: .refreshing) ?? false
    }
}

public struct QuotaSweetspotRecord: Codable, Sendable, Equatable {
    public var ratio: Double?
    public var agyRemainingPct: Double?
    public var codexRemainingPct: Double?
    public var tier: String?
    public var guidance: String?

    public init(
        ratio: Double? = nil,
        agyRemainingPct: Double? = nil,
        codexRemainingPct: Double? = nil,
        tier: String? = nil,
        guidance: String? = nil
    ) {
        self.ratio = ratio
        self.agyRemainingPct = agyRemainingPct
        self.codexRemainingPct = codexRemainingPct
        self.tier = tier
        self.guidance = guidance
    }
}

public struct QuotaResponseRecord: Codable, Sendable, Equatable {
    public var quota: QuotaSnapshotRecord
    public var quotaSweetspot: QuotaSweetspotRecord?

    public init(quota: QuotaSnapshotRecord, quotaSweetspot: QuotaSweetspotRecord? = nil) {
        self.quota = quota
        self.quotaSweetspot = quotaSweetspot
    }
}

public struct QuotaHistoryRecord: Codable, Sendable, Equatable {
    public var capturedAt: String
    public var providers: [QuotaProviderRecord]

    public init(capturedAt: String, providers: [QuotaProviderRecord] = []) {
        self.capturedAt = capturedAt
        self.providers = providers
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        capturedAt = try container.decodeIfPresent(String.self, forKey: .capturedAt) ?? ""
        providers = try container.decodeIfPresent([QuotaProviderRecord].self, forKey: .providers) ?? []
    }
}

public struct QuotaHistoryResponseRecord: Codable, Sendable, Equatable {
    public var count: Int
    public var snapshots: [QuotaHistoryRecord]

    public init(count: Int = 0, snapshots: [QuotaHistoryRecord] = []) {
        self.count = count
        self.snapshots = snapshots
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        snapshots = try container.decodeIfPresent([QuotaHistoryRecord].self, forKey: .snapshots) ?? []
        count = try container.decodeIfPresent(Int.self, forKey: .count) ?? snapshots.count
    }
}

public struct QuotaVelocitySummary: Equatable, Sendable, Identifiable {
    public var id: String { providerId }
    public let providerId: String
    public let label: String
    public let bucketLabel: String
    public let remainingPct: Double
    public let usedPct: Double
    public let burnRatePpPerHour: Double?
    public let runwayHours: Double?
    public let resetAt: String?
    public let status: String

    public init(
        providerId: String,
        label: String,
        bucketLabel: String,
        remainingPct: Double,
        usedPct: Double,
        burnRatePpPerHour: Double? = nil,
        runwayHours: Double? = nil,
        resetAt: String? = nil,
        status: String = "ok"
    ) {
        self.providerId = providerId
        self.label = label
        self.bucketLabel = bucketLabel
        self.remainingPct = remainingPct
        self.usedPct = usedPct
        self.burnRatePpPerHour = burnRatePpPerHour
        self.runwayHours = runwayHours
        self.resetAt = resetAt
        self.status = status
    }
}
