use super::*;

mod tests {

    use super::*;

    fn sample_turn(harness: HarnessKind, usage: TokenUsage) -> Turn {
        let now = OffsetDateTime::now_utc();
        Turn {
            id: TurnId::new(),
            group_id: GroupId::new(),
            agent_id: AgentId::new(),
            lease_id: LeaseId::new(),
            template_id: None,
            harness,
            model: "test".into(),
            state: TurnState::Completed,
            origin: TurnOrigin::Human,
            source_label: None,
            source_ref: None,
            prompt: String::new(),
            steers: Vec::new(),
            output: String::new(),
            tools: Vec::new(),
            tool_count: 0,
            usage,
            started_at: now,
            ended_at: Some(now),
            ops_summary: None,
            error: None,
        }
    }

    #[test]
    fn normalizes_antigravity_and_codex_cache_accounting() {
        let agy_legacy = sample_turn(
            HarnessKind::Antigravity,
            TokenUsage {
                input: 66_769,
                output: 15_569,
                cached: 1_522_328,
                total: 1_604_666,
                ..Default::default()
            },
        );
        let fixed = normalized_usage(&agy_legacy);
        assert_eq!(fixed.input, 1_589_097);
        assert_eq!(fixed.cached, 1_522_328);
        assert!(ratio(fixed.cached.min(fixed.input), fixed.input) <= 1.0);

        let agy_norm = sample_turn(HarnessKind::Antigravity, fixed.clone());
        assert_eq!(normalized_usage(&agy_norm), fixed);

        let codex = sample_turn(
            HarnessKind::Codex,
            TokenUsage {
                input: 584_498,
                output: 4_681,
                cached: 475_410,
                total: 589_179,
                ..Default::default()
            },
        );
        assert_eq!(normalized_usage(&codex).input, 584_498);
    }

    #[test]
    fn control_telemetry_percentiles_and_backward_compat_defaults() {
        assert_eq!(control::sorted_percentile(&[], 50), 0);
        assert_eq!(control::sorted_percentile(&[42], 50), 42);
        assert_eq!(control::sorted_percentile(&[42], 90), 42);
        let vals = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100];
        assert_eq!(control::sorted_percentile(&vals, 50), 50);
        assert_eq!(control::sorted_percentile(&vals, 90), 90);

        let legacy = serde_json::json!({
            "fleet": FleetMetrics::default(),
            "usage": UsageMetrics::default(),
            "efficiency": EfficiencyMetrics::default(),
            "quality": QualityMetrics::default()
        });
        let dash: Dashboard = serde_json::from_value(legacy).unwrap();
        assert_eq!(dash.human_turn_latency.threshold_ms, SLOW_HUMAN_TURN_MS);
        assert_eq!(dash.human_turn_latency.sample_count, 0);
        assert_eq!(
            dash.leader_tool_streak_alerts.tool_budget,
            LEADER_TOOL_BUDGET
        );
        assert_eq!(dash.leader_tool_streak_alerts.over_budget_turns, 0);
        assert_eq!(dash.compact_recovery_overhead.compact_count, 0);
        assert_eq!(dash.compact_recovery_overhead.recovery_read_ratio, 0.0);
    }

    #[test]
    fn lane_uses_turn_harness_after_rebind() {
        let agy = sample_turn(HarnessKind::Antigravity, TokenUsage::default());
        let pi = sample_turn(HarnessKind::Pi, TokenUsage::default());
        assert_eq!(lane(None, Some(&agy)).0, "subscription");
        assert_eq!(lane(None, Some(&pi)).0, "external_api");
        assert!(provider_key(None, Some(&agy)).is_none());
    }

    #[test]
    fn empty_canary_cohort_has_zero_averages() {
        let value = canary::aggregate(&[], &[], &[], &[], OffsetDateTime::now_utc()).0;
        assert_eq!(value.canary.avg_duration_ms, 0);
        assert_eq!(value.canary.avg_billable_per_task, 0);
    }
}
