import Foundation

public enum TelemetryMath {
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

    public static func modelRows(from usage: UsageMetricsRecord, mode: TokenDisplayMode) -> [ModelUsageRow] {
        let rows = usage.byModel.map { bucket -> ModelUsageRow in
            let parts = bucket.key.split(separator: ":", maxSplits: 1)
            let harness = parts.count > 1 ? String(parts[0]) : "unknown"
            let model = parts.count > 1 ? String(parts[1]) : bucket.label
            let uncached = uncachedInput(bucket.usage)
            let cached = max(0, bucket.usage.cached)
            let output = max(0, bucket.usage.output)
            let computedBillable = uncached + output
            let billable = bucket.billableTokens > 0 ? bucket.billableTokens : computedBillable
            let total = bucket.usage.total > 0 ? bucket.usage.total : uncached + cached + output
            return ModelUsageRow(
                key: bucket.key,
                harness: harness,
                model: model,
                turns: bucket.turns,
                uncachedInput: uncached,
                cached: cached,
                output: output,
                total: total,
                billable: billable,
                cacheHitPct: cacheHitPct(bucket.usage)
            )
        }
        return rows.sorted { lhs, rhs in
            let leftValue = mode == .billable ? lhs.billable : lhs.total
            let rightValue = mode == .billable ? rhs.billable : rhs.total
            if leftValue != rightValue { return leftValue > rightValue }
            return lhs.key < rhs.key
        }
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
