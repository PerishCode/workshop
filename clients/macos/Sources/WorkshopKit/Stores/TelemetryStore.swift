import Foundation
import Observation

@Observable @MainActor
public final class TelemetryStore {
    private let client: DaemonClient

    public var window: TelemetryWindow = .hours6
    public var tokenMode: TokenDisplayMode = .billable
    public var modelMetric: ModelMetricMode = .quota
    public private(set) var dashboard: DashboardRecord?
    public private(set) var quota: QuotaSnapshotRecord?
    public private(set) var quotaSweetspot: QuotaSweetspotRecord?
    public private(set) var quotaHistory: [QuotaHistoryRecord] = []
    public private(set) var isLoading = false
    public private(set) var lastError: String?
    public private(set) var lastLoadedAt: Date?

    public init(client: DaemonClient) {
        self.client = client
    }

    public var modelRows: [ModelUsageRow] {
        guard let usage = dashboard?.usage else { return [] }
        return TelemetryMath.modelRows(from: usage, metric: modelMetric)
    }

    public var coordExecSplit: CoordExecSplitSummary {
        guard let usage = dashboard?.usage else { return CoordExecSplitSummary() }
        return TelemetryMath.coordExecSplit(from: usage)
    }

    public var originRelayRows: [OriginRelayRow] {
        guard let usage = dashboard?.usage else { return [] }
        return TelemetryMath.originRelayRows(from: usage)
    }

    public var quotaVelocities: [QuotaVelocitySummary] {
        TelemetryMath.quotaVelocities(current: quota, history: quotaHistory)
    }

    public func selectWindow(_ next: TelemetryWindow) async {
        window = next
        await load()
    }

    public func selectTokenMode(_ next: TokenDisplayMode) {
        tokenMode = next
        modelMetric = next == .billable ? .billable : .raw
    }

    public func selectModelMetric(_ next: ModelMetricMode) {
        modelMetric = next
        tokenMode = next == .raw ? .all : .billable
    }

    public func loadIfNeeded() async {
        guard dashboard == nil, !isLoading else { return }
        await load()
    }

    public func load() async {
        isLoading = true
        lastError = nil
        defer { isLoading = false }
        do {
            async let dashboardTask = client.fetchDashboard(window: window)
            async let quotaTask = client.fetchQuota()
            async let historyTask = fetchHistorySafely()
            let (loadedDashboard, loadedQuota, loadedHistory) = try await (dashboardTask, quotaTask, historyTask)
            dashboard = loadedDashboard
            quota = loadedQuota.quota
            quotaSweetspot = loadedQuota.quotaSweetspot
            quotaHistory = loadedHistory
            lastLoadedAt = Date()
        } catch is CancellationError {
            return
        } catch {
            lastError = error.localizedDescription
        }
    }

    private func fetchHistorySafely() async -> [QuotaHistoryRecord] {
        do {
            return try await client.fetchQuotaSnapshots(limit: 12).snapshots
        } catch {
            return []
        }
    }
}
