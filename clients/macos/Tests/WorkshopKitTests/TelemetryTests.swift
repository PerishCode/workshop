import Foundation
import Testing

@testable import WorkshopKit

struct TelemetryTests {
    @Test func windowParsingAndTrailingFlags() {
        #expect(TelemetryWindow.parse("1h") == .hours1)
        #expect(TelemetryWindow.parse("6h") == .hours6)
        #expect(TelemetryWindow.parse("24h") == .hours24)
        #expect(TelemetryWindow.parse("7d") == .days7)
        #expect(TelemetryWindow.parse("5h") == nil)
        #expect(TelemetryWindow.hours1.isTrailingHistorical == false)
        #expect(TelemetryWindow.hours6.isTrailingHistorical == false)
        #expect(TelemetryWindow.hours24.isTrailingHistorical == true)
        #expect(TelemetryWindow.days7.isTrailingHistorical == true)
        #expect(TelemetryWindow.hours24.trailingCaption?.contains("pre-upgrade") == true)
    }

    @Test func dashboardAndQuotaDecoding() throws {
        let dashboardJSON = """
            {"window":"6h","usage":{"total":{"input":1000,"output":200,"cached":900,"total":1200},"cache_hit_rate":0.9,"turns":5,"uncached_input":100,"billable_tokens":300,"by_model":[{"key":"codex:model-a","label":"model-a","turns":5,"usage":{"input":1000,"output":200,"cached":900,"total":1200},"billable_tokens":300}],"by_harness":[],"by_group":[]}}
            """
        let dashboard = try makeDecoder().decode(DashboardRecord.self, from: Data(dashboardJSON.utf8))
        #expect(dashboard.window == "6h")
        #expect(dashboard.usage.billableTokens == 300)
        #expect(dashboard.usage.byModel.first?.key == "codex:model-a")

        let quotaJSON = """
            {"quota":{"providers":[{"id":"codex","label":"Codex","status":"ok","buckets":[{"id":"codex-5h","label":"5h","window":"5h","remaining_pct":70.0,"used_pct":30.0}],"updated_at":"2026-12-23T10:00:00Z"}],"refreshed_at":"2026-12-23T10:00:00Z","refreshing":false},"quota_sweetspot":{"tier":"G1","guidance":"balanced","codex_remaining_pct":70.0,"agy_remaining_pct":65.0}}
            """
        let quota = try makeDecoder().decode(QuotaResponseRecord.self, from: Data(quotaJSON.utf8))
        #expect(quota.quota.providers.first?.id == "codex")
        #expect(quota.quota.providers.first?.buckets.first?.remainingPct == 70.0)
        #expect(quota.quotaSweetspot?.tier == "G1")
    }

    @Test func billableAndCacheHitMath() {
        let usage = TokenUsageRecord(input: 1_000_000, output: 18_000, cached: 960_000, total: 1_018_000)
        #expect(TelemetryMath.uncachedInput(usage) == 40_000)
        #expect(TelemetryMath.billableTokens(usage) == 58_000)
        #expect(abs(TelemetryMath.cacheHitPct(usage) - 96.0) < 0.001)

        let zeroInput = TokenUsageRecord(input: 0, output: 500, cached: 0, total: 500)
        #expect(TelemetryMath.cacheHitPct(zeroInput) == 0)
        #expect(TelemetryMath.billableTokens(zeroInput) == 500)

        let clamped = TokenUsageRecord(input: 100, output: 20, cached: 150, total: 120)
        #expect(TelemetryMath.uncachedInput(clamped) == 0)
        #expect(TelemetryMath.cacheHitPct(clamped) == 100.0)
    }

    @Test func modelRowsSortBySelectedMode() {
        let lowBillableHighCache = UsageBucketRecord(
            key: "agy:model-cache",
            label: "model-cache",
            turns: 10,
            usage: TokenUsageRecord(input: 1_000_000, output: 10_000, cached: 960_000, total: 1_010_000),
            billableTokens: 50_000
        )
        let highBillableLowCache = UsageBucketRecord(
            key: "codex:model-fresh",
            label: "model-fresh",
            turns: 4,
            usage: TokenUsageRecord(input: 120_000, output: 20_000, cached: 10_000, total: 140_000),
            billableTokens: 130_000
        )
        let metrics = UsageMetricsRecord(byModel: [lowBillableHighCache, highBillableLowCache])

        let billableSorted = TelemetryMath.modelRows(from: metrics, mode: .billable)
        #expect(billableSorted.first?.key == "codex:model-fresh")
        #expect(billableSorted.last?.harness == "agy")

        let allSorted = TelemetryMath.modelRows(from: metrics, mode: .all)
        #expect(allSorted.first?.key == "agy:model-cache")
    }

    @Test func quotaVelocityBurnRateAndRunway() {
        let current = makeQuotaSnapshot(remainingPct: 60.0, at: "2026-12-23T12:00:00Z")
        let history = [makeQuotaHistory(remainingPct: 70.0, at: "2026-12-23T10:00:00Z")]

        let summaries = TelemetryMath.quotaVelocities(current: current, history: history)
        #expect(summaries.count == 1)
        #expect(abs((summaries[0].burnRatePpPerHour ?? 0) - 5.0) < 0.001)
        #expect(abs((summaries[0].runwayHours ?? 0) - 12.0) < 0.001)
        #expect(TelemetryMath.formatBurnRate(summaries[0].burnRatePpPerHour) == "5.0 pp/h")
        #expect(TelemetryMath.formatRunway(summaries[0].runwayHours) == "12.0h")

        let emptyHistory = TelemetryMath.quotaVelocities(current: current, history: [])
        #expect(emptyHistory[0].burnRatePpPerHour == nil)
        #expect(emptyHistory[0].runwayHours == nil)

        let risingHistory = [makeQuotaHistory(remainingPct: 50.0, at: "2026-12-23T10:00:00Z")]
        let resetSummaries = TelemetryMath.quotaVelocities(current: current, history: risingHistory)
        #expect(resetSummaries[0].burnRatePpPerHour == nil)
        #expect(resetSummaries[0].runwayHours == nil)
    }

    private func makeQuotaSnapshot(remainingPct: Double, at: String) -> QuotaSnapshotRecord {
        let bucket = QuotaBucketRecord(id: "b1", label: "5h", window: "5h", remainingPct: remainingPct, usedPct: 40.0)
        let provider = QuotaProviderRecord(id: "codex", label: "Codex", status: "ok", buckets: [bucket], updatedAt: at)
        return QuotaSnapshotRecord(providers: [provider], refreshedAt: at)
    }

    private func makeQuotaHistory(remainingPct: Double, at: String) -> QuotaHistoryRecord {
        let bucket = QuotaBucketRecord(id: "b1", label: "5h", window: "5h", remainingPct: remainingPct)
        let provider = QuotaProviderRecord(id: "codex", label: "Codex", buckets: [bucket])
        return QuotaHistoryRecord(capturedAt: at, providers: [provider])
    }

    @Test @MainActor func telemetryStoreLoadsAndDegradesOnHistoryForbidden() async {
        let recorder = RequestRecorder()
        let client = makeStubClient { req in
            recorder.record(req)
            return Self.stubTelemetryResponse(for: req.url!)
        }

        let store = TelemetryStore(client: client)
        await store.selectWindow(.hours1)
        #expect(recorder.seen.contains("GET /api/v1/dashboard?window=1h"))
        #expect(recorder.seen.contains("GET /api/v1/quota"))
        #expect(recorder.seen.contains("GET /api/v1/quota/snapshots?limit=12"))
        #expect(store.lastError == nil)
        #expect(store.dashboard?.window == "1h")
        #expect(store.quotaVelocities.first?.remainingPct == 82.0)
        #expect(store.quotaVelocities.first?.burnRatePpPerHour == nil)
    }

    private static func stubTelemetryResponse(for url: URL) -> (delayMs: Int, HTTPURLResponse, Data) {
        if url.path.hasSuffix("/dashboard") {
            return stubJSON(
                url,
                #"{"dashboard":{"window":"1h","usage":{"total":{"input":500,"output":100,"cached":400,"total":600},"cache_hit_rate":0.8,"turns":2,"uncached_input":100,"billable_tokens":200,"by_model":[{"key":"codex:m1","label":"m1","turns":2,"usage":{"input":500,"output":100,"cached":400,"total":600},"billable_tokens":200}],"by_harness":[],"by_group":[]}}}"#
            )
        }
        if url.path.hasSuffix("/quota/snapshots") {
            return stubJSON(url, #"{"error":"forbidden"}"#, status: 403)
        }
        if url.path.hasSuffix("/quota") {
            return stubJSON(
                url,
                #"{"quota":{"providers":[{"id":"codex","label":"Codex","status":"ok","buckets":[{"id":"b1","label":"5h","window":"5h","remaining_pct":82.0,"used_pct":18.0}],"updated_at":"2026-12-23T12:00:00Z"}],"refreshed_at":"2026-12-23T12:00:00Z","refreshing":false}}"#
            )
        }
        return stubJSON(url, "{}", status: 404)
    }
}
