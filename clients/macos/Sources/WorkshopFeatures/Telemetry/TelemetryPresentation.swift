import Foundation
import WorkshopKit
import WorkshopUI

enum TelemetryPresentation {
    static func usageItem(_ row: ModelUsageRow, isBillable: Bool) -> UsageBarItem {
        let primary = isBillable ? row.billable : row.total
        return UsageBarItem(
            id: row.id,
            harness: row.harness,
            model: row.model,
            turns: row.turns,
            uncachedInput: row.uncachedInput,
            cached: row.cached,
            output: row.output,
            total: row.total,
            billable: row.billable,
            cacheHitPct: row.cacheHitPct,
            primaryLabel: TelemetryMath.formatTokens(primary),
            uncachedLabel: TelemetryMath.formatTokens(row.uncachedInput),
            cachedLabel: TelemetryMath.formatTokens(row.cached),
            outputLabel: TelemetryMath.formatTokens(row.output),
            cacheHitLabel: TelemetryMath.formatPercent(row.cacheHitPct)
        )
    }

    static func badgeItem(_ summary: QuotaVelocitySummary) -> QuotaVelocityItem {
        QuotaVelocityItem(
            id: summary.providerId,
            providerLabel: summary.label,
            bucketLabel: summary.bucketLabel,
            remainingPct: summary.remainingPct,
            remainingLabel: TelemetryMath.formatPercent(summary.remainingPct),
            burnRateLabel: TelemetryMath.formatBurnRate(summary.burnRatePpPerHour),
            runwayLabel: TelemetryMath.formatRunway(summary.runwayHours),
            status: summary.status
        )
    }

    static func nextTokenMode(action: String, value: String?, current: TokenDisplayMode) -> TokenDisplayMode? {
        switch action {
        case "select":
            return value.flatMap(TokenDisplayMode.init(rawValue:))
        case "toggle":
            return current == .billable ? .all : .billable
        case "billable", "all":
            return TokenDisplayMode(rawValue: action)
        default:
            return nil
        }
    }
}
