import SwiftUI
import WorkshopKit

struct TelemetryMetricBadgesView: View {
    let dashboard: DashboardRecord?
    let split: CoordExecSplitSummary

    var body: some View {
        let coordTax = dashboard?.efficiency?.coordinationQuotaShare ?? split.quotaCoordPct
        let execPerTask = dashboard?.efficiency?.execTokensPerCompletedTask
        let badges = [
            ("Coord Tax %", TelemetryMath.formatPercent(coordTax)),
            ("Exec / Completed Task", execPerTask.map(TelemetryMath.formatQuotaUnits) ?? "—"),
            ("Active Open", dashboard?.quality?.activeOpenTasks.map(String.init) ?? "—"),
            ("Awaiting Review", dashboard?.quality?.awaitingReviewTasks.map(String.init) ?? "—"),
            ("Verified", dashboard?.quality?.verifiedTasks.map(String.init) ?? "—"),
            (
                "Terminal Settlement %",
                dashboard?.quality?.terminalSettlementRate.map(TelemetryMath.formatPercent) ?? "—"
            ),
            ("Working Agents", dashboard?.fleet?.workingAgents.map(String.init) ?? "—"),
            ("Idle Agents", dashboard?.fleet?.idleAgents.map(String.init) ?? "—"),
        ]
        let prefixBadges = [
            ("Prefix Alerts (24h)", dashboard?.operations?.repeatedPrefixAlerts24h),
            ("Firing Prefix Alerts", dashboard?.operations?.firingPrefixAlerts),
        ].compactMap { label, value in
            value.flatMap { $0 > 0 ? (label, String($0)) : nil }
        }
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xs) {
            HStack(spacing: WorkshopTokens.Spacing.xs) {
                ForEach(Array(badges.enumerated()), id: \.offset) { _, item in badge(item.0, item.1) }
            }
            if !prefixBadges.isEmpty {
                ForEach(Array(prefixBadges.enumerated()), id: \.offset) { _, item in badge(item.0, item.1) }
            }
        }
    }

    private func badge(_ label: String, _ value: String) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xxs) {
            Text(label)
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
            Text(value)
                .font(WorkshopTokens.Typography.caption.weight(.semibold))
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .monospacedDigit()
        }
        .padding(.horizontal, WorkshopTokens.Spacing.sm)
        .padding(.vertical, WorkshopTokens.Spacing.xs)
        .background(WorkshopTokens.Surface.card, in: Capsule())
        .overlay(Capsule().strokeBorder(WorkshopTokens.Surface.border, lineWidth: 1))
    }
}
