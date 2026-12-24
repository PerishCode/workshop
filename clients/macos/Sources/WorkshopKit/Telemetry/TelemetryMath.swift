import Foundation

public enum TelemetryMath {
    public static let quotaLegend = "1x micro (Lathe light/check) · 3x light · 8x standard (agy/sol) · 25x heavy"
    private static let coordinationRoles: Set<String> = [
        "root_leader", "root", "secretary", "deputy", "group_leader", "leader", "coordinator",
    ]
    public static func uncachedInput(_ usage: TokenUsageRecord) -> Int64 {
        max(0, usage.input - usage.cached)
    }
    public static func billableTokens(_ usage: TokenUsageRecord) -> Int64 {
        uncachedInput(usage) + max(0, usage.output)
    }
    public static func cacheHitPct(_ usage: TokenUsageRecord) -> Double {
        guard usage.input > 0 else { return 0 }
        let clamped = min(max(0, usage.cached), usage.input)
        return (Double(clamped) / Double(usage.input)) * 100.0
    }
    public static func fallbackQuotaWeight(_ key: String) -> Double {
        let lower = key.lowercased()
        if lower.contains("lathe-gemini-standard") { return 8.0 }
        if lower.contains("lathe-gemini-light") { return 3.0 }
        if lower.contains("pi-check") || lower.contains("pi-light") || lower.contains("lathe-check")
            || lower.contains("lathe-light")
        {
            return 1.0
        }
        if lower.contains("codex-sol-standard") || lower.contains("gpt-6.2-sol") && lower.contains("standard") {
            return 8.0
        }
        if lower.contains("codex-light") { return 3.0 }
        if lower.contains("codex-standard") { return 25.0 }
        if lower.contains("neon") { return 25.0 }
        if lower.contains("opus") { return 15.0 }
        if lower.contains("pro") { return 5.0 }
        if lower.contains("sol") { return 3.0 }
        if lower.contains("deepseek") { return 1.0 }
        if lower.contains("flash") { return 1.0 }
        return 1.0
    }
    public static func quotaWeight(for bucket: UsageBucketRecord) -> Double {
        if let weight = bucket.quotaWeight, weight > 0 { return weight }
        return fallbackQuotaWeight(bucket.key)
    }
    public static func effectiveWeight(for bucket: UsageBucketRecord) -> Double {
        if let weight = bucket.effectiveWeight, weight > 0 { return weight }
        return quotaWeight(for: bucket)
    }
    public static func weightedQuotaUnits(for bucket: UsageBucketRecord) -> Double {
        if let units = bucket.weightedQuotaUnits, units >= 0 { return units }
        return Double(max(0, bucket.turns)) * effectiveWeight(for: bucket)
    }
    public static func totalQuotaUnits(for usage: UsageMetricsRecord) -> Double {
        if let exact = usage.exactQuotaUnits, exact >= 0 { return exact }
        return usage.byModel.reduce(0) { $0 + weightedQuotaUnits(for: $1) }
    }
    public static func isCoordinationRole(_ key: String) -> Bool {
        coordinationRoles.contains(key.trimmingCharacters(in: .whitespacesAndNewlines).lowercased())
    }
    public static func sharePct(part: Double, total: Double) -> Double {
        guard total > 0, part > 0 else { return 0 }
        return min(100.0, (part / total) * 100.0)
    }
    public static func coordExecSplit(from usage: UsageMetricsRecord) -> CoordExecSplitSummary {
        if !usage.byRole.isEmpty {
            return splitFromRoles(usage.byRole)
        }
        return splitFromModels(usage.byModel)
    }
    public static func originRelayRows(from usage: UsageMetricsRecord) -> [OriginRelayRow] {
        let items = usage.coordinationByOrigin.map { bucket -> (bucket: UsageBucketRecord, billable: Int64) in
            let computed = billableTokens(bucket.usage)
            let billable = bucket.billableTokens > 0 ? bucket.billableTokens : computed
            return (bucket, billable)
        }
        let totalBillable = Double(items.reduce(Int64(0)) { $0 + max(0, $1.billable) })
        let rows = items.map { entry -> OriginRelayRow in
            let b = entry.bucket
            let zero = max(0, b.zeroToolTurns ?? 0)
            let one = max(0, b.oneToolTurns ?? 0)
            let hasRelay = b.zeroToolTurns != nil || b.oneToolTurns != nil
            let relayPct = b.turns > 0 ? min(100.0, Double(zero + one) / Double(b.turns) * 100.0) : 0
            return OriginRelayRow(
                key: b.key,
                label: b.label,
                turns: b.turns,
                billable: entry.billable,
                billableSharePct: sharePct(part: Double(entry.billable), total: totalBillable),
                zeroToolTurns: zero,
                oneToolTurns: one,
                lowToolRelayPct: relayPct,
                hasRelayCounts: hasRelay
            )
        }
        return rows.sorted { lhs, rhs in
            if lhs.billable != rhs.billable { return lhs.billable > rhs.billable }
            if lhs.turns != rhs.turns { return lhs.turns > rhs.turns }
            return lhs.key < rhs.key
        }
    }
    public static func modelRows(from usage: UsageMetricsRecord, mode: TokenDisplayMode) -> [ModelUsageRow] {
        modelRows(from: usage, metric: mode == .billable ? .billable : .raw)
    }
    public static func modelRows(from usage: UsageMetricsRecord, metric: ModelMetricMode) -> [ModelUsageRow] {
        let prepared = usage.byModel.map { prepareModelEntry($0) }
        let totalTurns = Double(prepared.reduce(Int64(0)) { $0 + max(0, $1.turns) })
        let totalBillable = Double(prepared.reduce(Int64(0)) { $0 + max(0, $1.billable) })
        let totalRaw = Double(prepared.reduce(Int64(0)) { $0 + max(0, $1.total) })
        let totalQuota = prepared.reduce(0.0) { $0 + max(0, $1.weightedQuotaUnits) }
        let rows = prepared.map { entry in
            ModelUsageRow(
                key: entry.key,
                harness: entry.harness,
                model: entry.model,
                turns: entry.turns,
                uncachedInput: entry.uncachedInput,
                cached: entry.cached,
                output: entry.output,
                total: entry.total,
                billable: entry.billable,
                cacheHitPct: entry.cacheHitPct,
                turnsSharePct: sharePct(part: Double(entry.turns), total: totalTurns),
                billableSharePct: sharePct(part: Double(entry.billable), total: totalBillable),
                rawSharePct: sharePct(part: Double(entry.total), total: totalRaw),
                quotaWeight: entry.quotaWeight,
                effectiveWeight: entry.effectiveWeight,
                weightedQuotaUnits: entry.weightedQuotaUnits,
                quotaSharePct: sharePct(part: entry.weightedQuotaUnits, total: totalQuota),
                coordTurns: entry.coordTurns,
                execTurns: entry.execTurns,
                coordBillable: entry.coordBillable,
                execBillable: entry.execBillable
            )
        }
        return rows.sorted { compareModelRows($0, $1, metric: metric) }
    }
    public static func quotaVelocities(
        current: QuotaSnapshotRecord?,
        history: [QuotaHistoryRecord]
    ) -> [QuotaVelocitySummary] {
        guard let current else { return [] }
        let datedHistory = parseHistory(history)
        let currentDate = current.refreshedAt.flatMap(parseISO8601)
        return current.providers.compactMap { provider in
            guard let bucket = limitingBucket(in: provider) else { return nil }
            let latestDate = currentDate ?? parseISO8601(provider.updatedAt)
            let rate = computeBurnRate(
                providerId: provider.id,
                bucketId: bucket.id,
                latestPct: bucket.remainingPct,
                latestDate: latestDate,
                history: datedHistory
            )
            let runway = rate.flatMap { r in r > 0 ? bucket.remainingPct / r : nil }
            return QuotaVelocitySummary(
                providerId: provider.id,
                label: provider.label,
                bucketLabel: bucket.label,
                remainingPct: bucket.remainingPct,
                usedPct: bucket.usedPct,
                burnRatePpPerHour: rate,
                runwayHours: runway,
                resetAt: bucket.resetAt,
                status: provider.status
            )
        }
    }
    public static func formatTokens(_ value: Int64) -> String {
        let absValue = abs(Double(value))
        if absValue >= 1_000_000 { return String(format: "%.2fM", Double(value) / 1_000_000.0) }
        if absValue >= 1_000 { return String(format: "%.1fK", Double(value) / 1_000.0) }
        return String(value)
    }
    public static func formatQuotaUnits(_ value: Double) -> String {
        let absValue = abs(value)
        if absValue >= 1_000_000 { return String(format: "%.2fM", value / 1_000_000.0) }
        if absValue >= 1_000 { return String(format: "%.1fK", value / 1_000.0) }
        if absValue.rounded() == absValue { return String(format: "%.0f", value) }
        return String(format: "%.1f", value)
    }
    public static func formatQuotaWeight(_ value: Double) -> String {
        if value.rounded() == value { return "\(Int(value))x" }
        return String(format: "%.1fx", value)
    }
    public static func formatPercent(_ value: Double) -> String {
        String(format: "%.1f%%", value)
    }
    public static func formatBurnRate(_ value: Double?) -> String? {
        guard let value, value.isFinite, value > 0 else { return nil }
        return String(format: "%.1f pp/h", value)
    }
    public static func formatRunway(_ hours: Double?) -> String? {
        guard let hours, hours.isFinite, hours >= 0 else { return nil }
        if hours >= 48 { return String(format: "%.1fd", hours / 24.0) }
        return String(format: "%.1fh", hours)
    }
    private struct PreparedModel {
        let key: String
        let harness: String
        let model: String
        let turns: Int64
        let uncachedInput: Int64
        let cached: Int64
        let output: Int64
        let total: Int64
        let billable: Int64
        let cacheHitPct: Double
        let quotaWeight: Double
        let effectiveWeight: Double
        let weightedQuotaUnits: Double
        let coordTurns: Int64?
        let execTurns: Int64?
        let coordBillable: Int64?
        let execBillable: Int64?
    }
    private static func prepareModelEntry(_ bucket: UsageBucketRecord) -> PreparedModel {
        let parts = bucket.key.split(separator: ":", maxSplits: 1)
        let harness = parts.count > 1 ? String(parts[0]) : "unknown"
        let model = parts.count > 1 ? String(parts[1]) : bucket.label
        let uncached = uncachedInput(bucket.usage)
        let cached = max(0, bucket.usage.cached)
        let output = max(0, bucket.usage.output)
        let billable = bucket.billableTokens > 0 ? bucket.billableTokens : uncached + output
        let total = bucket.usage.total > 0 ? bucket.usage.total : uncached + cached + output
        let hitPct = bucket.cacheHitPct ?? cacheHitPct(bucket.usage)
        return PreparedModel(
            key: bucket.key,
            harness: harness,
            model: model,
            turns: bucket.turns,
            uncachedInput: uncached,
            cached: cached,
            output: output,
            total: total,
            billable: billable,
            cacheHitPct: hitPct,
            quotaWeight: quotaWeight(for: bucket),
            effectiveWeight: effectiveWeight(for: bucket),
            weightedQuotaUnits: weightedQuotaUnits(for: bucket),
            coordTurns: bucket.coordTurns,
            execTurns: bucket.execTurns,
            coordBillable: bucket.coordBillable,
            execBillable: bucket.execBillable
        )
    }
    private static func compareModelRows(_ lhs: ModelUsageRow, _ rhs: ModelUsageRow, metric: ModelMetricMode) -> Bool {
        switch metric {
        case .quota:
            if lhs.weightedQuotaUnits != rhs.weightedQuotaUnits {
                return lhs.weightedQuotaUnits > rhs.weightedQuotaUnits
            }
        case .billable:
            if lhs.billable != rhs.billable { return lhs.billable > rhs.billable }
        case .raw:
            if lhs.total != rhs.total { return lhs.total > rhs.total }
        case .turns:
            if lhs.turns != rhs.turns { return lhs.turns > rhs.turns }
        }
        return lhs.key < rhs.key
    }
    private static func splitFromRoles(_ roles: [UsageBucketRecord]) -> CoordExecSplitSummary {
        var cTurns: Int64 = 0
        var eTurns: Int64 = 0
        var cBill: Int64 = 0
        var eBill: Int64 = 0
        var cQuota = 0.0
        var eQuota = 0.0
        for bucket in roles {
            let bill = bucket.billableTokens > 0 ? bucket.billableTokens : billableTokens(bucket.usage)
            let units = weightedQuotaUnits(for: bucket)
            if isCoordinationRole(bucket.key) {
                cTurns += max(0, bucket.turns)
                cBill += max(0, bill)
                cQuota += max(0, units)
            } else {
                eTurns += max(0, bucket.turns)
                eBill += max(0, bill)
                eQuota += max(0, units)
            }
        }
        return buildSplitSummary(
            coordTurns: cTurns,
            execTurns: eTurns,
            coordBillable: cBill,
            execBillable: eBill,
            coordQuota: cQuota,
            execQuota: eQuota,
            source: "by_role"
        )
    }
    private static func splitFromModels(_ models: [UsageBucketRecord]) -> CoordExecSplitSummary {
        var cTurns: Int64 = 0
        var eTurns: Int64 = 0
        var cBill: Int64 = 0
        var eBill: Int64 = 0
        var cQuota = 0.0
        var eQuota = 0.0
        for bucket in models {
            let ct = max(0, bucket.coordTurns ?? 0)
            let et = max(0, bucket.execTurns ?? 0)
            let cb = max(0, bucket.coordBillable ?? 0)
            let eb = max(0, bucket.execBillable ?? 0)
            cTurns += ct
            eTurns += et
            cBill += cb
            eBill += eb
            let units = weightedQuotaUnits(for: bucket)
            let billSum = cb + eb
            let turnSum = ct + et
            if billSum > 0 {
                let ratio = Double(cb) / Double(billSum)
                cQuota += units * ratio
                eQuota += units * (1.0 - ratio)
            } else if turnSum > 0 {
                let ratio = Double(ct) / Double(turnSum)
                cQuota += units * ratio
                eQuota += units * (1.0 - ratio)
            }
        }
        let source = (cTurns + eTurns > 0 || cBill + eBill > 0) ? "by_model" : "none"
        return buildSplitSummary(
            coordTurns: cTurns,
            execTurns: eTurns,
            coordBillable: cBill,
            execBillable: eBill,
            coordQuota: cQuota,
            execQuota: eQuota,
            source: source
        )
    }

    private static func buildSplitSummary(
        coordTurns: Int64,
        execTurns: Int64,
        coordBillable: Int64,
        execBillable: Int64,
        coordQuota: Double,
        execQuota: Double,
        source: String
    ) -> CoordExecSplitSummary {
        CoordExecSplitSummary(
            coordTurns: coordTurns,
            execTurns: execTurns,
            coordBillable: coordBillable,
            execBillable: execBillable,
            coordQuotaUnits: coordQuota,
            execQuotaUnits: execQuota,
            turnsCoordPct: sharePct(part: Double(coordTurns), total: Double(coordTurns + execTurns)),
            billableCoordPct: sharePct(part: Double(coordBillable), total: Double(coordBillable + execBillable)),
            quotaCoordPct: sharePct(part: coordQuota, total: coordQuota + execQuota),
            source: source
        )
    }

    private static func limitingBucket(in provider: QuotaProviderRecord) -> QuotaBucketRecord? {
        provider.buckets.min { $0.remainingPct < $1.remainingPct }
    }

    private static func parseHistory(_ history: [QuotaHistoryRecord]) -> [(date: Date, record: QuotaHistoryRecord)] {
        history
            .compactMap { item -> (Date, QuotaHistoryRecord)? in
                guard let date = parseISO8601(item.capturedAt) else { return nil }
                return (date, item)
            }
            .sorted { $0.0 < $1.0 }
    }

    private static func computeBurnRate(
        providerId: String,
        bucketId: String,
        latestPct: Double,
        latestDate: Date?,
        history: [(date: Date, record: QuotaHistoryRecord)]
    ) -> Double? {
        guard let endDate = latestDate ?? history.last?.date else { return nil }
        let matched = history.compactMap { entry -> (date: Date, pct: Double)? in
            guard let provider = entry.record.providers.first(where: { $0.id == providerId }),
                let bucket = provider.buckets.first(where: { $0.id == bucketId })
            else { return nil }
            return (entry.date, bucket.remainingPct)
        }
        guard let earliest = matched.first else { return nil }
        let elapsedHours = endDate.timeIntervalSince(earliest.date) / 3600.0
        guard elapsedHours >= 0.05 else { return nil }
        let drop = earliest.pct - latestPct
        guard drop > 0 else { return nil }
        return drop / elapsedHours
    }

    private static func parseISO8601(_ raw: String) -> Date? {
        let fractional = ISO8601DateFormatter()
        fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let date = fractional.date(from: raw) { return date }
        let plain = ISO8601DateFormatter()
        plain.formatOptions = [.withInternetDateTime]
        return plain.date(from: raw)
    }
}
