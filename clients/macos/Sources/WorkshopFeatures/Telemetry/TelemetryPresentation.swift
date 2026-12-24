import Foundation
import WorkshopKit
import WorkshopUI

enum TelemetryPresentation {
    static func workstreamItems(_ dashboard: DashboardRecord?) -> [WorkstreamCardItem] {
        guard let initiatives = dashboard?.command?.initiatives else { return [] }
        return initiatives.activeGroups.map { workstreamItem($0, idle: false) }
            + initiatives.idleGroups.map { workstreamItem($0, idle: true) }
    }

    private static func workstreamItem(_ record: ActiveInitiativeGroupRecord, idle: Bool) -> WorkstreamCardItem {
        let focus =
            record.hasExplicitCurrentFocus
            ? record.currentFocus ?? "—"
            : record.currentFocus ?? record.latestDispatchSummary ?? "—"
        return WorkstreamCardItem(
            id: record.id,
            title: record.title,
            status: record.status.capitalized,
            focus: focus,
            seats: TelemetryMath.workingCount(record.workingAgents),
            tasks: TelemetryMath.workstreamCount(record.activeOpenTasks, unit: "tasks"),
            activity: TelemetryMath.relativeWorkstreamTime(record.lastActivityAt),
            timer: TelemetryMath.nextWorkstreamTimer(record.nextTimerAt),
            domain: TelemetryMath.workstreamDomain(record),
            isIdle: idle,
            isDecision: record.status.lowercased() == "decision" || record.pendingDecisions > 0,
            isQueued: record.status.lowercased() == "queued" || record.queuedDispatches > 0
        )
    }

    static func usageItem(_ row: ModelUsageRow, isBillable: Bool) -> UsageBarItem {
        usageItem(
            row,
            metric: isBillable ? .billable : .raw,
            maxQuotaUnits: max(1.0, row.weightedQuotaUnits),
            maxTurns: max(1, row.turns)
        )
    }

    static func usageItem(
        _ row: ModelUsageRow,
        metric: ModelMetricMode,
        maxQuotaUnits: Double,
        maxTurns: Int64
    ) -> UsageBarItem {
        let primaryLabel: String
        let barFraction: Double?
        switch metric {
        case .quota:
            primaryLabel = "\(TelemetryMath.formatQuotaUnits(row.weightedQuotaUnits)) u"
            barFraction = maxQuotaUnits > 0 ? row.weightedQuotaUnits / maxQuotaUnits : 0
        case .billable:
            primaryLabel = TelemetryMath.formatTokens(row.billable)
            barFraction = nil
        case .raw:
            primaryLabel = TelemetryMath.formatTokens(row.total)
            barFraction = nil
        case .turns:
            primaryLabel = "\(row.turns) turns"
            barFraction = maxTurns > 0 ? Double(row.turns) / Double(maxTurns) : 0
        }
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
            primaryLabel: primaryLabel,
            uncachedLabel: TelemetryMath.formatTokens(row.uncachedInput),
            cachedLabel: TelemetryMath.formatTokens(row.cached),
            outputLabel: TelemetryMath.formatTokens(row.output),
            cacheHitLabel: TelemetryMath.formatPercent(row.cacheHitPct),
            turnsShareLabel: TelemetryMath.formatPercent(row.turnsSharePct),
            rawLabel: TelemetryMath.formatTokens(row.total),
            billableShareLabel: TelemetryMath.formatPercent(row.billableSharePct),
            quotaUnitsLabel: TelemetryMath.formatQuotaUnits(row.weightedQuotaUnits),
            quotaShareLabel: TelemetryMath.formatPercent(row.quotaSharePct),
            quotaWeightLabel: TelemetryMath.formatQuotaWeight(row.effectiveWeight),
            coordExecLabel: formatCoordExec(row),
            barFraction: barFraction
        )
    }

    static func coordExecItem(_ split: CoordExecSplitSummary) -> CoordExecSplitItem {
        CoordExecSplitItem(
            hasData: split.hasData,
            sourceLabel: split.source == "by_role" ? "roles" : (split.source == "by_model" ? "models" : "legacy"),
            turnsCoordPct: split.turnsCoordPct,
            billableCoordPct: split.billableCoordPct,
            quotaCoordPct: split.quotaCoordPct,
            coordTurnsLabel: "\(split.coordTurns)t",
            execTurnsLabel: "\(split.execTurns)t",
            coordBillableLabel: TelemetryMath.formatTokens(split.coordBillable),
            execBillableLabel: TelemetryMath.formatTokens(split.execBillable),
            coordQuotaLabel: TelemetryMath.formatQuotaUnits(split.coordQuotaUnits),
            execQuotaLabel: TelemetryMath.formatQuotaUnits(split.execQuotaUnits)
        )
    }

    static func originItem(_ row: OriginRelayRow) -> OriginRelayItem {
        let relayLabel = row.hasRelayCounts ? TelemetryMath.formatPercent(row.lowToolRelayPct) : nil
        let tooltip =
            row.hasRelayCounts
            ? "\(row.label): \(row.zeroToolTurns) zero-tool, \(row.oneToolTurns) one-tool of \(row.turns) turns"
            : "\(row.label): \(row.turns) turns, \(TelemetryMath.formatTokens(row.billable)) billable"
        return OriginRelayItem(
            id: row.key,
            label: row.label,
            turnsLabel: "\(row.turns)t",
            billableLabel: TelemetryMath.formatTokens(row.billable),
            shareLabel: TelemetryMath.formatPercent(row.billableSharePct),
            shareFraction: row.billableSharePct / 100.0,
            relayLabel: relayLabel,
            relayPct: row.lowToolRelayPct,
            relayTooltip: tooltip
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

    static func nextModelMetric(action: String, value: String?, current: ModelMetricMode) -> ModelMetricMode? {
        switch action {
        case "select":
            return value.flatMap(ModelMetricMode.init(rawValue:))
        case "quota", "billable", "raw", "turns":
            return ModelMetricMode(rawValue: action)
        case "toggle":
            let all = ModelMetricMode.allCases
            guard let idx = all.firstIndex(of: current) else { return .quota }
            return all[(idx + 1) % all.count]
        default:
            return nil
        }
    }

    private static func formatCoordExec(_ row: ModelUsageRow) -> String? {
        let ct = row.coordTurns ?? 0
        let et = row.execTurns ?? 0
        if row.coordTurns == nil && row.execTurns == nil { return nil }
        let total = ct + et
        guard total > 0 else { return nil }
        let cPct = Int((Double(ct) / Double(total) * 100.0).rounded())
        return "C \(cPct)% / E \(100 - cPct)%"
    }
}
