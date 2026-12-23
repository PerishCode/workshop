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
            trigger_task_id: None,
            prompt: String::new(),
            steers: Vec::new(),
            output: String::new(),
            tools: Vec::new(),
            tool_outputs: Vec::new(),
            tool_count: 0,
            stdout_bytes: 0,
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

    fn make_group(db: &Store, title: &str, now: OffsetDateTime) -> Group {
        let group = Group {
            id: GroupId::new(),
            parent_group_id: None,
            title: title.into(),
            goal: None,
            scope: None,
            bylaws_rev: 0,
            labels: Vec::new(),
            leader_agent_id: None,
            status: GroupStatus::Active,
            sort_order: None,
            retired_at: None,
            retire_reason: None,
            hint_muted: false,
            hint_until_human: false,
            hint_snoozed_until: None,
            hint_interval_mins: None,
            hint_consecutive: 0,
            last_hint_at: None,
            created_at: now,
            updated_at: now,
        };
        db.create_group(&group).unwrap();
        group
    }

    fn make_agent(
        db: &Store,
        group_id: GroupId,
        harness: HarnessKind,
        model: &str,
        provider_id: Option<ProviderId>,
        now: OffsetDateTime,
    ) -> Agent {
        let agent = Agent {
            id: AgentId::new(),
            group_id,
            template_id: None,
            provider_id,
            name: model.into(),
            tags: vec![SYSTEM_WORKER.into()],
            harness,
            tier: Tier::Standard,
            model: model.into(),
            effort: Effort::Medium,
            context: None,
            cwd: None,
            repo_root: None,
            base_branch: None,
            worktree_path: None,
            branch: None,
            active_lease: None,
            turn_state: TurnState::Completed,
            created_at: now,
            retired_at: None,
            retire_reason: None,
        };
        db.create_agent(&agent).unwrap();
        agent
    }

    fn make_turn(
        db: &mut Store,
        agent: &Agent,
        generation: u64,
        harness: HarnessKind,
        model: &str,
        usage: TokenUsage,
        start: OffsetDateTime,
        end: OffsetDateTime,
    ) {
        let lease = db
            .issue_lease(Lease {
                id: LeaseId::new(),
                agent_id: agent.id,
                group_id: agent.group_id,
                generation,
                harness,
                model: model.into(),
                token_hash: LeaseId::new().to_string(),
                thread_ref: None,
                charter_rev: 0,
                bylaws_rev: 0,
                active: false,
                started_at: start,
                ended_at: Some(end),
            })
            .unwrap();
        let mut turn = sample_turn(harness, usage);
        turn.group_id = agent.group_id;
        turn.agent_id = agent.id;
        turn.lease_id = lease.id;
        turn.model = model.into();
        turn.started_at = start;
        turn.ended_at = Some(end);
        turn.ops_summary = Some(TurnOpsSummary::default());
        db.create_turn(&turn).unwrap();
    }

    fn make_task(db: &Store, agent: &Agent, start: OffsetDateTime, end: OffsetDateTime) {
        let task = Task {
            id: TaskId::new(),
            group_id: agent.group_id,
            kind: TaskKind::Implement,
            assignee_agent_id: agent.id,
            issuer_agent_id: None,
            status: TaskStatus::Settled,
            repair_budget: 1,
            repair_count: 0,
            title: "t".into(),
            summary: None,
            material_ids: Vec::new(),
            verdict: None,
            item_id: None,
            parent_task_id: None,
            phase: TaskPhase::Done,
            progress: None,
            status_note: None,
            steps: Vec::new(),
            started_at: Some(start),
            submitted_at: Some(end),
            settled_at: Some(end),
            created_at: start,
            updated_at: end,
        };
        db.0.execute("INSERT INTO tasks(data) VALUES (?)", [json(&task).unwrap()])
            .unwrap();
    }

    fn tok(input: u64, cached: u64, output: u64) -> TokenUsage {
        TokenUsage {
            input,
            cached,
            output,
            total: input + output,
            ..Default::default()
        }
    }

    #[test]
    fn dashboard_reports_all_three_tracks_sorted_by_usage() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Store::open(dir.path().join("state")).unwrap();
        let now = OffsetDateTime::now_utc();
        let group = make_group(&db, "Tracks", now);
        let provider = Provider {
            id: ProviderId::new(),
            name: "deepseek".into(),
            harness: HarnessKind::Pi,
            base_url: "https://example.invalid/v1".into(),
            wire_api: WireApi::Responses,
            has_api_key: false,
            api_key_hint: String::new(),
            created_at: now,
            updated_at: now,
        };
        db.create_provider(&provider).unwrap();
        let agy = make_agent(
            &db,
            group.id,
            HarnessKind::Antigravity,
            "gemini-4-neon-high",
            None,
            now,
        );
        let codex = make_agent(
            &db,
            group.id,
            HarnessKind::Codex,
            "gpt-6.3-astra",
            None,
            now,
        );
        let pi = make_agent(
            &db,
            group.id,
            HarnessKind::Pi,
            "deepseek-flash",
            Some(provider.id),
            now,
        );
        let start = now - time::Duration::minutes(10);
        let end = start + time::Duration::minutes(1);
        make_turn(
            &mut db,
            &agy,
            1,
            HarnessKind::Antigravity,
            "gemini-4-neon-high",
            tok(200, 100, 20),
            start,
            end,
        );
        make_turn(
            &mut db,
            &codex,
            1,
            HarnessKind::Codex,
            "gpt-6.3-astra",
            tok(1000, 900, 50),
            start,
            end,
        );
        make_turn(
            &mut db,
            &pi,
            1,
            HarnessKind::Pi,
            "deepseek-flash",
            tok(500, 400, 30),
            start,
            end,
        );
        let dash = db
            .dashboard_in_window(Some(group.id), DashboardWindow::Hours24)
            .unwrap();
        let harnesses: Vec<&str> = dash
            .usage
            .by_harness
            .iter()
            .map(|b| b.key.as_str())
            .collect();
        assert_eq!(harnesses, ["antigravity", "codex", "pi"]);
        let models: Vec<&str> = dash.usage.by_model.iter().map(|b| b.key.as_str()).collect();
        assert_eq!(
            models,
            [
                "codex:gpt-6.3-astra",
                "pi:deepseek-flash",
                "antigravity:gemini-4-neon-high"
            ]
        );
        assert_eq!(dash.usage.by_lane.len(), 2);
        assert_eq!(dash.usage.by_provider.len(), 1);
        assert_eq!(dash.usage.by_provider[0].label, "deepseek");
        assert_eq!(dash.usage.total.total, 1050 + 530 + 220);
    }

    #[test]
    fn rebind_preserves_turn_and_task_harness_attribution() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Store::open(dir.path().join("state")).unwrap();
        let now = OffsetDateTime::now_utc();
        let group = make_group(&db, "Rebind", now);
        let provider = Provider {
            id: ProviderId::new(),
            name: "deepseek".into(),
            harness: HarnessKind::Pi,
            base_url: "https://example.invalid/v1".into(),
            wire_api: WireApi::Responses,
            has_api_key: false,
            api_key_hint: String::new(),
            created_at: now,
            updated_at: now,
        };
        db.create_provider(&provider).unwrap();
        let agent = make_agent(
            &db,
            group.id,
            HarnessKind::Codex,
            "gpt-6.3-astra",
            None,
            now,
        );
        let first_start = now - time::Duration::hours(2);
        let first_end = first_start + time::Duration::minutes(5);
        make_turn(
            &mut db,
            &agent,
            1,
            HarnessKind::Codex,
            "gpt-6.3-astra",
            tok(900, 600, 40),
            first_start,
            first_end,
        );
        make_task(&db, &agent, first_start, first_end);
        let mut agent = db.get_agent(agent.id).unwrap().unwrap();
        agent.harness = HarnessKind::Pi;
        agent.model = "deepseek-flash".into();
        agent.provider_id = Some(provider.id);
        db.update_agent(&agent).unwrap();
        let second_start = now - time::Duration::minutes(10);
        let second_end = second_start + time::Duration::minutes(2);
        make_turn(
            &mut db,
            &agent,
            2,
            HarnessKind::Pi,
            "deepseek-flash",
            tok(300, 100, 20),
            second_start,
            second_end,
        );
        make_task(&db, &agent, second_start, second_end);
        let dash = db
            .dashboard_in_window(Some(group.id), DashboardWindow::Hours24)
            .unwrap();
        let codex = dash
            .usage
            .by_harness
            .iter()
            .find(|b| b.key == "codex")
            .unwrap();
        let pi = dash
            .usage
            .by_harness
            .iter()
            .find(|b| b.key == "pi")
            .unwrap();
        assert_eq!((codex.turns, codex.settled_tasks), (1, 1));
        assert_eq!((pi.turns, pi.settled_tasks), (1, 1));
        assert_eq!(dash.usage.by_provider[0].settled_tasks, 1);
        let models: Vec<(&str, u64)> = dash
            .usage
            .by_model
            .iter()
            .map(|b| (b.key.as_str(), b.settled_tasks))
            .collect();
        assert_eq!(
            models,
            [("codex:gpt-6.3-astra", 1), ("pi:deepseek-flash", 1)]
        );
    }

    #[test]
    fn scratch_paths_are_excluded_from_edit_category() {
        for path in [
            "/tmp/plan.md",
            "/private/tmp/note.txt",
            "/var/folders/ab/cd/T/out.json",
            "$TMPDIR/draft.md",
            "/repo/scratch/notes.md",
            "/repo/.system_generated/log.txt",
            "/home/u/brain/item/plan.md",
            "/repo/artifacts/out.md",
            "/home/u/.local/state/workshop/cache/x.rs",
            "/home/u/.gemini/tmp/a.txt",
            "/home/u/.codex/skills/x.md",
            "scratch/temp.md",
        ] {
            assert_eq!(ops::classify("write_file", path), Some("other"), "{path}");
            assert_eq!(ops::classify("edit_file", path), Some("other"), "{path}");
        }
        for path in ["c.rs", "", "/repo/src/lib.rs", "/worktrees/a/src/lib.rs"] {
            assert_eq!(ops::classify("edit_file", path), Some("edit"), "{path}");
        }
        assert_eq!(
            ops::classify("run_command", "cd /tmp/workshop && cargo test"),
            Some("verify")
        );
    }
}
