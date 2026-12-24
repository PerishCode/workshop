import Foundation
import Testing

@testable import WorkshopKit

struct TelemetryBreakdownTests {
    @Test func p119BFallbackQuotaWeights() {
        #expect(TelemetryMath.fallbackQuotaWeight("pi-check") == 1.0)
        #expect(TelemetryMath.fallbackQuotaWeight("lathe-gemini-light") == 3.0)
        #expect(TelemetryMath.fallbackQuotaWeight("lathe-gemini-standard") == 8.0)
        #expect(TelemetryMath.fallbackQuotaWeight("codex-sol-standard") == 8.0)
        #expect(TelemetryMath.fallbackQuotaWeight("gpt-6.2-sol:standard") == 8.0)
        #expect(TelemetryMath.fallbackQuotaWeight("codex-light") == 3.0)
        #expect(TelemetryMath.fallbackQuotaWeight("codex-standard") == 25.0)
        #expect(TelemetryMath.fallbackQuotaWeight("gpt-6.2-sol") == 3.0)
    }
    @Test func decodeNestedBreakdownTakesPrecedenceOverTopLevel() throws {
        let json = """
            {"window":"6h","usage":{"total":{"input":1000,"output":200,"cached":800,"total":1200},"turns":10,"billable_tokens":400,"by_role":[{"key":"worker","label":"Worker","turns":99,"billable_tokens":9999}],"coordination_by_origin":[{"key":"board","label":"board","turns":99,"billable_tokens":9999}],"breakdown":{"by_role":[{"key":"leader","label":"Leader","turns":4,"billable_tokens":150,"quota_weight":25.0,"weighted_quota_units":100.0},{"key":"worker","label":"Worker","turns":6,"billable_tokens":250,"quota_weight":3.0,"weighted_quota_units":18.0}],"coordination_by_origin":[{"key":"dispatch_relay","label":"dispatch_relay","turns":4,"billable_tokens":120,"zero_tool_turns":2,"one_tool_turns":1}]}}}
            """
        let dashboard = try makeDecoder().decode(DashboardRecord.self, from: Data(json.utf8))
        #expect(dashboard.usage.byRole.count == 2)
        #expect(dashboard.usage.byRole.first?.key == "leader")
        #expect(dashboard.usage.byRole.first?.weightedQuotaUnits == 100.0)
        #expect(dashboard.usage.coordinationByOrigin.count == 1)
        #expect(dashboard.usage.coordinationByOrigin.first?.key == "dispatch_relay")
        #expect(dashboard.usage.coordinationByOrigin.first?.zeroToolTurns == 2)
        #expect(dashboard.usage.coordinationByOrigin.first?.oneToolTurns == 1)
    }

    @Test func decodeTopLevelFallbackWhenBreakdownAbsent() throws {
        let json = """
            {"window":"1h","usage":{"total":{"input":500,"output":100,"cached":400,"total":600},"turns":5,"billable_tokens":200,"by_role":[{"key":"secretary","label":"Secretary","turns":2,"billable_tokens":80},{"key":"leaf_worker","label":"Leaf","turns":3,"billable_tokens":120}],"coordination_by_origin":[{"key":"task_system","label":"task_system","turns":2,"billable_tokens":80,"zero_tool_turns":1,"one_tool_turns":0}]}}
            """
        let dashboard = try makeDecoder().decode(DashboardRecord.self, from: Data(json.utf8))
        #expect(dashboard.usage.byRole.count == 2)
        #expect(dashboard.usage.byRole.first?.key == "secretary")
        #expect(dashboard.usage.coordinationByOrigin.count == 1)
        #expect(dashboard.usage.coordinationByOrigin.first?.key == "task_system")
    }

    @Test func decodeLegacyPayloadWithoutP117AFields() throws {
        let json = """
            {"window":"6h","usage":{"total":{"input":500,"output":100,"cached":400,"total":600},"turns":2,"by_model":[{"key":"agy:neon","label":"neon","turns":2,"usage":{"input":500,"output":100,"cached":400,"total":600}}]}}
            """
        let dashboard = try makeDecoder().decode(DashboardRecord.self, from: Data(json.utf8))
        #expect(dashboard.usage.byRole.isEmpty)
        #expect(dashboard.usage.coordinationByOrigin.isEmpty)
        let bucket = try #require(dashboard.usage.byModel.first)
        #expect(bucket.cacheHitPct == nil)
        #expect(bucket.quotaWeight == nil)
        #expect(bucket.weightedQuotaUnits == nil)
        #expect(bucket.coordTurns == nil)
        #expect(bucket.execTurns == nil)
        #expect(bucket.zeroToolTurns == nil)
        #expect(bucket.oneToolTurns == nil)
        #expect(TelemetryMath.fallbackQuotaWeight(bucket.key) == 25.0)
        #expect(TelemetryMath.weightedQuotaUnits(for: bucket) == 50.0)
    }

    @Test func decodeP118AFieldsAndExactQuotaUnits() throws {
        let json = """
            {"window":"24h","fleet":{"working_agents":5,"idle_agents":3},"usage":{"exact_quota_units":321.5,"by_model":[{"key":"agy:pro","turns":10,"quota_weight":5.0,"effective_weight":5.3}]},"quality":{"active_open_tasks":7,"awaiting_review_tasks":2,"verified_tasks":11,"terminal_settlement_rate":87.5},"efficiency":{"coordination_quota_share":12.5,"exec_tokens_per_completed_task":420.0},"operations":{"repeated_prefix_alerts_24h":4,"firing_prefix_alerts":1}}
            """
        let dashboard = try makeDecoder().decode(DashboardRecord.self, from: Data(json.utf8))
        #expect(dashboard.fleet?.workingAgents == 5)
        #expect(dashboard.fleet?.idleAgents == 3)
        #expect(dashboard.quality?.activeOpenTasks == 7)
        #expect(dashboard.quality?.awaitingReviewTasks == 2)
        #expect(dashboard.quality?.verifiedTasks == 11)
        #expect(dashboard.quality?.terminalSettlementRate == 87.5)
        #expect(dashboard.efficiency?.coordinationQuotaShare == 12.5)
        #expect(dashboard.efficiency?.execTokensPerCompletedTask == 420.0)
        #expect(dashboard.operations?.repeatedPrefixAlerts24h == 4)
        #expect(dashboard.operations?.firingPrefixAlerts == 1)
        let bucket = try #require(dashboard.usage.byModel.first)
        #expect(bucket.effectiveWeight == 5.3)
        #expect(TelemetryMath.weightedQuotaUnits(for: bucket) == 53.0)
        #expect(TelemetryMath.totalQuotaUnits(for: dashboard.usage) == 321.5)
    }

    @Test func legacyExactQuotaFallbackUsesEffectiveWeight() throws {
        let json = """
            {"usage":{"by_model":[{"key":"agy:pro","turns":4,"quota_weight":5.0,"effective_weight":5.3}]}}
            """
        let dashboard = try makeDecoder().decode(DashboardRecord.self, from: Data(json.utf8))
        let bucket = try #require(dashboard.usage.byModel.first)
        #expect(dashboard.fleet == nil)
        #expect(dashboard.quality == nil)
        #expect(bucket.weightedQuotaUnits == nil)
        #expect(TelemetryMath.weightedQuotaUnits(for: bucket) == 21.2)
        #expect(TelemetryMath.totalQuotaUnits(for: dashboard.usage) == 21.2)
    }

    @Test func coordExecSplitFromRolesAndModelFallback() {
        let roleUsage = UsageMetricsRecord(byRole: [
            UsageBucketRecord(
                key: "root_leader",
                label: "Root",
                turns: 2,
                billableTokens: 100,
                quotaWeight: 25.0,
                weightedQuotaUnits: 50.0
            ),
            UsageBucketRecord(
                key: "coordinator",
                label: "Coord",
                turns: 2,
                billableTokens: 100,
                quotaWeight: 10.0,
                weightedQuotaUnits: 20.0
            ),
            UsageBucketRecord(
                key: "worker",
                label: "Worker",
                turns: 6,
                billableTokens: 300,
                quotaWeight: 5.0,
                weightedQuotaUnits: 30.0
            ),
        ])
        let fromRoles = TelemetryMath.coordExecSplit(from: roleUsage)
        #expect(fromRoles.source == "by_role")
        #expect(fromRoles.coordTurns == 4)
        #expect(fromRoles.execTurns == 6)
        #expect(abs(fromRoles.turnsCoordPct - 40.0) < 0.001)
        #expect(abs(fromRoles.billableCoordPct - 40.0) < 0.001)
        #expect(abs(fromRoles.quotaCoordPct - 70.0) < 0.001)

        let modelUsage = UsageMetricsRecord(byModel: [
            UsageBucketRecord(
                key: "agy:neon",
                label: "neon",
                turns: 10,
                billableTokens: 1000,
                quotaWeight: 25.0,
                coordTurns: 6,
                execTurns: 4,
                coordBillable: 750,
                execBillable: 250
            ),
            UsageBucketRecord(
                key: "agy:sol",
                label: "sol",
                turns: 10,
                billableTokens: 200,
                quotaWeight: 3.0,
                coordTurns: 2,
                execTurns: 8,
                coordBillable: 50,
                execBillable: 150
            ),
        ])
        let fromModels = TelemetryMath.coordExecSplit(from: modelUsage)
        #expect(fromModels.source == "by_model")
        #expect(fromModels.coordTurns == 8)
        #expect(fromModels.execTurns == 12)
        #expect(abs(fromModels.turnsCoordPct - 40.0) < 0.001)
        #expect(abs(fromModels.billableCoordPct - (800.0 / 1200.0 * 100.0)) < 0.001)
        #expect(abs(fromModels.coordQuotaUnits - (250.0 * 0.75 + 30.0 * 0.25)) < 0.001)
    }

    @Test func fourMetricModelSortingAndShareCalculations() {
        let neon = UsageBucketRecord(
            key: "agy:neon",
            label: "neon",
            turns: 2,
            usage: TokenUsageRecord(input: 100_000, output: 10_000, cached: 50_000, total: 110_000),
            billableTokens: 60_000,
            cacheHitPct: 50.0,
            quotaWeight: 25.0,
            coordTurns: 2,
            execTurns: 0
        )
        let sol = UsageBucketRecord(
            key: "agy:sol",
            label: "sol",
            turns: 10,
            usage: TokenUsageRecord(input: 500_000, output: 20_000, cached: 450_000, total: 520_000),
            billableTokens: 70_000,
            cacheHitPct: 90.0,
            quotaWeight: 3.0,
            coordTurns: 2,
            execTurns: 8
        )
        let deepseek = UsageBucketRecord(
            key: "codex:deepseek",
            label: "deepseek",
            turns: 8,
            usage: TokenUsageRecord(input: 1_000_000, output: 40_000, cached: 950_000, total: 1_040_000),
            billableTokens: 90_000,
            cacheHitPct: 95.0,
            quotaWeight: 1.0,
            coordTurns: 0,
            execTurns: 8
        )
        let usage = UsageMetricsRecord(byModel: [neon, sol, deepseek])

        let byQuota = TelemetryMath.modelRows(from: usage, metric: .quota)
        #expect(byQuota.map(\.key) == ["agy:neon", "agy:sol", "codex:deepseek"])
        #expect(abs(byQuota[0].weightedQuotaUnits - 50.0) < 0.001)
        #expect(abs(byQuota[1].weightedQuotaUnits - 30.0) < 0.001)
        #expect(abs(byQuota[2].weightedQuotaUnits - 8.0) < 0.001)
        #expect(abs(byQuota[0].quotaSharePct - (50.0 / 88.0 * 100.0)) < 0.001)
        #expect(abs(byQuota[1].turnsSharePct - 50.0) < 0.001)

        let byBillable = TelemetryMath.modelRows(from: usage, metric: .billable)
        #expect(byBillable.map(\.key) == ["codex:deepseek", "agy:sol", "agy:neon"])

        let byRaw = TelemetryMath.modelRows(from: usage, metric: .raw)
        #expect(byRaw.map(\.key) == ["codex:deepseek", "agy:sol", "agy:neon"])

        let byTurns = TelemetryMath.modelRows(from: usage, metric: .turns)
        #expect(byTurns.map(\.key) == ["agy:sol", "codex:deepseek", "agy:neon"])
    }

    @Test func originRelayRowsSortDescendingAndComputeLowToolRate() {
        let usage = UsageMetricsRecord(coordinationByOrigin: [
            UsageBucketRecord(
                key: "board",
                label: "board",
                turns: 4,
                billableTokens: 200,
                zeroToolTurns: 3,
                oneToolTurns: 1
            ),
            UsageBucketRecord(
                key: "task_system",
                label: "task_system",
                turns: 10,
                billableTokens: 500,
                zeroToolTurns: 2,
                oneToolTurns: 3
            ),
            UsageBucketRecord(
                key: "idle_hint",
                label: "idle_hint",
                turns: 2,
                billableTokens: 100
            ),
        ])
        let rows = TelemetryMath.originRelayRows(from: usage)
        #expect(rows.map(\.key) == ["task_system", "board", "idle_hint"])
        #expect(abs(rows[0].billableSharePct - 62.5) < 0.001)
        #expect(abs(rows[0].lowToolRelayPct - 50.0) < 0.001)
        #expect(rows[0].hasRelayCounts == true)
        #expect(abs(rows[1].lowToolRelayPct - 100.0) < 0.001)
        #expect(rows[2].hasRelayCounts == false)
    }

    @Test func decodeInitiativesFullPayloadAndLegacyFallback() throws {
        let json =
            #"{"usage":{},"command":{"initiatives":{"pending_interactions":2,"queued_dispatches":3,"active_timers":1,"idle_groups_count":1,"active_groups":[{"group_id":"g1","title":"Core","status":"working","current_focus":"Ship","current_focus_kind":"task","deputy_label":"D","domain_label":"Platform","queued_dispatches":2,"pending_decisions":1,"next_timer_at":"2026-12-24T09:30:00Z","last_activity_at":"2026-12-24T09:00:00Z","latest_dispatch_summary":"Old","active_open_tasks":4,"working_agents":2,"blocked_tasks":1,"firing_alerts":0,"awaiting_review_tasks":1}],"idle_groups":[]}}}"#
        let dashboard = try makeDecoder().decode(DashboardRecord.self, from: Data(json.utf8))
        let initiatives = try #require(dashboard.command?.initiatives)
        let group = try #require(initiatives.activeGroups.first)
        #expect(initiatives.queuedDispatches == 3)
        #expect(group.currentFocus == "Ship")
        #expect(group.hasExplicitCurrentFocus)
        #expect(group.blockedTasks == 1)

        let legacy = #"{"usage":{}}"#
        let old = try makeDecoder().decode(DashboardRecord.self, from: Data(legacy.utf8))
        #expect(old.command == nil)
    }

    @Test func explicitNullCurrentFocusDoesNotUseLegacySummary() throws {
        let json =
            #"{"group_id":"g1","title":"Core","status":"working","current_focus":null,"latest_dispatch_summary":"Stale"}"#
        let group = try makeDecoder().decode(ActiveInitiativeGroupRecord.self, from: Data(json.utf8))
        #expect(group.hasExplicitCurrentFocus)
        #expect(group.currentFocus == nil)
        #expect(TelemetryMath.workstreamStatus([group]) == "working")
    }

    @Test func workstreamPriorityGroupingCountsAndTimes() {
        let first = ActiveInitiativeGroupRecord(
            groupId: "a", title: "A", status: "working", domainLabel: "Ops", activeOpenTasks: 2, workingAgents: 1)
        let second = ActiveInitiativeGroupRecord(
            groupId: "b", title: "B", status: "decision", domainLabel: "Ops", activeOpenTasks: 0, workingAgents: 0)
        let third = ActiveInitiativeGroupRecord(groupId: "c", title: "C", status: "idle", deputyLabel: "Deputy")
        #expect(TelemetryMath.workstreamStatus([first, second]) == "decision")
        #expect(TelemetryMath.workstreamGroups([first, second, third]).map(\.domain) == ["Deputy", "Ops"])
        #expect(TelemetryMath.workstreamGroups([first, second])[1].activeOpenTasks == 2)
        #expect(TelemetryMath.workstreamCount(0, unit: "tasks") == "—")
        #expect(TelemetryMath.workingCount(0) == "0 working")
        let now = Date(timeIntervalSince1970: 1_735_026_000)
        #expect(TelemetryMath.relativeWorkstreamTime(nil, now: now) == "—")
        #expect(TelemetryMath.relativeWorkstreamTime("2024-12-24T09:00:00Z", now: now) == "Active")
        #expect(TelemetryMath.relativeWorkstreamTime("2024-12-24T08:58:00Z", now: now) == "2m ago")
        #expect(
            TelemetryMath.nextWorkstreamTimer("2024-12-24T09:30:00Z", timeZone: TimeZone(secondsFromGMT: 0)!)
                == "⏰ 09:30")
    }
}
