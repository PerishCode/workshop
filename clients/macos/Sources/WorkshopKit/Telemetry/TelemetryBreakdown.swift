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

extension TelemetryMath {
    public static func workstreamStatusPriority(_ status: String) -> Int {
        switch status.lowercased() {
        case "decision": 6
        case "alert": 5
        case "working": 4
        case "review": 3
        case "queued": 2
        default: 1
        }
    }

    public static func workstreamStatus(_ records: [ActiveInitiativeGroupRecord]) -> String {
        records.max { workstreamStatusPriority($0.status) < workstreamStatusPriority($1.status) }?.status ?? "idle"
    }

    public static func workstreamDomain(_ record: ActiveInitiativeGroupRecord) -> String {
        record.domainLabel ?? record.deputyLabel ?? "General"
    }

    public static func workstreamGroups(_ records: [ActiveInitiativeGroupRecord]) -> [WorkstreamDomainGroup] {
        Dictionary(grouping: records, by: workstreamDomain)
            .map { key, values in WorkstreamDomainGroup(domain: key, records: values) }
            .sorted { $0.domain.localizedCaseInsensitiveCompare($1.domain) == .orderedAscending }
    }

    public static func workstreamCount(_ value: Int64, unit: String) -> String {
        value == 0 ? "—" : "\(value) \(unit)"
    }

    public static func workingCount(_ value: Int64) -> String { "\(value) working" }

    public static func relativeWorkstreamTime(_ raw: String?, now: Date = Date()) -> String {
        guard let raw, let date = parseWorkstreamDate(raw) else { return "—" }
        let seconds = max(0, now.timeIntervalSince(date))
        if seconds < 1 { return "Active" }
        if seconds < 60 { return "\(Int(seconds.rounded()))s ago" }
        let minutes = Int(seconds / 60)
        if minutes < 60 { return "\(minutes)m ago" }
        let hours = minutes / 60
        if hours < 24 { return "\(hours)h ago" }
        return "\(hours / 24)d ago"
    }

    public static func nextWorkstreamTimer(_ raw: String?, timeZone: TimeZone = .current) -> String {
        guard let raw, let date = parseWorkstreamDate(raw) else { return "—" }
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        return "⏰ "
            + String(
                format: "%02d:%02d", calendar.component(.hour, from: date), calendar.component(.minute, from: date))
    }

    private static func parseWorkstreamDate(_ raw: String) -> Date? {
        let fractional = ISO8601DateFormatter()
        fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let date = fractional.date(from: raw) { return date }
        let plain = ISO8601DateFormatter()
        plain.formatOptions = [.withInternetDateTime]
        return plain.date(from: raw)
    }
}
