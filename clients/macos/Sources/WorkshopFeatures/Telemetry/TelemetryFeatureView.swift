import SwiftUI
import WorkshopKit
import WorkshopUI

public struct TelemetryFeatureView: View {
    @Environment(WorkshopContainer.self) private var container

    public init() {}

    public var body: some View {
        ScrollView { scrollContent }
            .background(.background)
            .task { await container.telemetry.loadIfNeeded() }
    }

    private var scrollContent: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.lg) {
            headerRow
            if let caption = container.telemetry.window.trailingCaption {
                trailingCaptionBanner(caption)
            }
            summaryRow
            workstreamsSection
            additiveMetrics
            coordExecSection
            usageSection
            coordOriginSection
        }
        .padding(WorkshopTokens.Spacing.xl)
        .frame(maxWidth: 960, alignment: .leading)
    }

    private var headerRow: some View {
        HStack(alignment: .center, spacing: WorkshopTokens.Spacing.md) {
            headerTitle
            Spacer(minLength: WorkshopTokens.Spacing.sm)
            windowPicker
            refreshButton
        }
    }

    private var headerTitle: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            Text("Telemetry")
                .font(WorkshopTokens.Typography.title)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
            Text("On-demand snapshot · 5h maps to daemon 6h window")
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
        }
    }

    private var refreshButton: some View {
        ActionButton(
            "Refresh",
            icon: "arrow.clockwise",
            style: .secondary,
            isLoading: container.telemetry.isLoading
        ) {
            Task { await container.telemetry.load() }
        }
        .uiAnchor(
            id: "telemetry.refresh",
            role: "button",
            label: "Refresh telemetry",
            onAction: { action, _ in handleRefreshAction(action) }
        )
    }

    private var windowPicker: some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            ForEach(TelemetryWindow.allCases) { windowButton($0) }
        }
    }

    private func windowButton(_ item: TelemetryWindow) -> some View {
        let active = container.telemetry.window == item
        return Button(item.label) {
            Task { await container.telemetry.selectWindow(item) }
        }
        .buttonStyle(.borderedProminent)
        .tint(active ? WorkshopTokens.Surface.accent : WorkshopTokens.Surface.textSecondary)
        .controlSize(.small)
        .uiAnchor(
            id: "telemetry.window.\(item.rawValue)",
            role: "tab",
            label: "Window \(item.label)",
            onAction: { action, _ in handleWindowAction(action, window: item) }
        )
    }

    private func trailingCaptionBanner(_ text: String) -> some View {
        HStack(spacing: WorkshopTokens.Spacing.xs) {
            Image(systemName: "clock.arrow.circlepath")
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
            Text(text)
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, WorkshopTokens.Spacing.sm)
        .padding(.vertical, WorkshopTokens.Spacing.xs)
        .background(WorkshopTokens.Surface.subtle, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.sm))
    }

    private var summaryRow: some View {
        let usage = container.telemetry.dashboard?.usage
        let billable =
            usage.map {
                $0.billableTokens > 0 ? $0.billableTokens : TelemetryMath.billableTokens($0.total)
            } ?? 0
        let total = usage?.total.total ?? 0
        let hitRate = usage.map { $0.cacheHitRate * 100.0 } ?? 0
        let turns = usage?.turns ?? 0
        return HStack(spacing: WorkshopTokens.Spacing.sm) {
            metricTile("Billable", TelemetryMath.formatTokens(billable))
            metricTile("All Tokens", TelemetryMath.formatTokens(total))
            metricTile("Cache Hit", TelemetryMath.formatPercent(hitRate))
            metricTile("Turns", String(turns))
            metricTile("Quota Units", TelemetryMath.formatQuotaUnits(usage.map(TelemetryMath.totalQuotaUnits) ?? 0))
        }
    }

    private var additiveMetrics: some View {
        TelemetryMetricBadgesView(
            dashboard: container.telemetry.dashboard,
            split: container.telemetry.coordExecSplit
        )
    }

    private var workstreamsSection: some View {
        WorkstreamsBaseCardView(items: TelemetryPresentation.workstreamItems(container.telemetry.dashboard))
            .accessibilityIdentifier("telemetry.workstreams")
    }

    private func metricTile(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.xxs) {
            Text(label)
                .font(WorkshopTokens.Typography.caption)
                .foregroundStyle(WorkshopTokens.Surface.textSecondary)
            Text(value)
                .font(WorkshopTokens.Typography.title)
                .foregroundStyle(WorkshopTokens.Surface.textPrimary)
                .monospacedDigit()
        }
        .padding(WorkshopTokens.Spacing.md)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(WorkshopTokens.Surface.card, in: RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md))
        .overlay(
            RoundedRectangle(cornerRadius: WorkshopTokens.Radius.md)
                .strokeBorder(WorkshopTokens.Surface.border, lineWidth: 1)
        )
    }

    private var coordExecSection: some View {
        CoordExecSplitCardView(item: TelemetryPresentation.coordExecItem(container.telemetry.coordExecSplit))
            .accessibilityIdentifier("telemetry.coordExecSplit")
            .uiAnchor(id: "telemetry.coordExecSplit", role: "group", label: "Coordination vs Execution split")
    }

    private var coordOriginSection: some View {
        CoordOriginCardView(items: container.telemetry.originRelayRows.map(TelemetryPresentation.originItem))
            .accessibilityIdentifier("telemetry.coordOrigin")
            .uiAnchor(id: "telemetry.coordOrigin", role: "group", label: "Coordination trigger origins")
    }

    private var usageSection: some View {
        VStack(alignment: .leading, spacing: WorkshopTokens.Spacing.md) {
            usageHeader
            metricModeToggle
            usageContent
        }
    }

    private var usageHeader: some View {
        HStack(alignment: .center, spacing: WorkshopTokens.Spacing.sm) {
            SectionHeader("Usage by Harness & Model")
            Spacer(minLength: WorkshopTokens.Spacing.sm)
            quotaBadges
        }
    }

    @ViewBuilder
    private var quotaBadges: some View {
        let items = container.telemetry.quotaVelocities
        if !items.isEmpty {
            HStack(spacing: WorkshopTokens.Spacing.xs) {
                ForEach(items) { QuotaVelocityBadgeView(item: TelemetryPresentation.badgeItem($0)) }
            }
        }
    }

    private var metricModeToggle: some View {
        Picker("Model metric", selection: modelMetricBinding) {
            ForEach(ModelMetricMode.allCases) { Text($0.label).tag($0) }
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        .frame(maxWidth: 520)
        .accessibilityIdentifier("telemetry.modelMetricPicker")
        .uiAnchor(
            id: "telemetry.modelMetricPicker",
            role: "switcher",
            label: "Model metric switcher",
            onAction: { action, value in handleModelMetricAction(action: action, value: value) }
        )
    }

    @ViewBuilder
    private var usageContent: some View {
        if let error = container.telemetry.lastError, container.telemetry.dashboard == nil {
            EmptyStateView(
                icon: "exclamationmark.triangle",
                title: "Telemetry unavailable",
                message: error,
                actionTitle: "Retry"
            ) {
                Task { await container.telemetry.load() }
            }
        } else if container.telemetry.isLoading && container.telemetry.dashboard == nil {
            EmptyStateView(
                icon: "chart.bar",
                title: "Loading telemetry…",
                message: "Fetching dashboard and quota snapshot for \(container.telemetry.window.label)."
            )
        } else if container.telemetry.modelRows.isEmpty {
            EmptyStateView(
                icon: "chart.bar",
                title: "No usage in window",
                message: "No model turns recorded in the trailing \(container.telemetry.window.label) window."
            )
        } else {
            usageRows
        }
    }

    private var usageRows: some View {
        let rows = container.telemetry.modelRows
        let metric = container.telemetry.modelMetric
        let isBillable = metric != .raw
        let maxValue = rows.map { isBillable ? $0.billable : $0.total }.max() ?? 1
        let maxQuota = rows.map(\.weightedQuotaUnits).max() ?? 1
        let maxTurns = rows.map(\.turns).max() ?? 1
        return VStack(spacing: WorkshopTokens.Spacing.sm) {
            ForEach(rows) {
                rowView($0, metric: metric, maxValue: maxValue, maxQuota: maxQuota, maxTurns: maxTurns)
            }
        }
    }

    private func rowView(
        _ row: ModelUsageRow,
        metric: ModelMetricMode,
        maxValue: Int64,
        maxQuota: Double,
        maxTurns: Int64
    ) -> some View {
        let item = TelemetryPresentation.usageItem(row, metric: metric, maxQuotaUnits: maxQuota, maxTurns: maxTurns)
        return UsageBarCardView(item: item, maxValue: maxValue, isBillableMode: metric != .raw)
    }

    private var modelMetricBinding: Binding<ModelMetricMode> {
        Binding(
            get: { container.telemetry.modelMetric },
            set: { container.telemetry.selectModelMetric($0) }
        )
    }

    private func handleWindowAction(_ action: String, window: TelemetryWindow) -> Bool {
        guard action == "select" || action == "activate" || action == "click" else { return false }
        Task { await container.telemetry.selectWindow(window) }
        return true
    }

    private func handleModelMetricAction(action: String, value: String?) -> Bool {
        guard
            let next = TelemetryPresentation.nextModelMetric(
                action: action, value: value, current: container.telemetry.modelMetric)
        else { return false }
        container.telemetry.selectModelMetric(next)
        return true
    }

    private func handleRefreshAction(_ action: String) -> Bool {
        guard action == "activate" || action == "click" || action == "select" else { return false }
        Task { await container.telemetry.load() }
        return true
    }
}
