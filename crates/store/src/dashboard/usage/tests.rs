use super::breakdown::*;
use crate::store::Store;
use time::OffsetDateTime;
use workshop_core::*;

fn make_group(title: &str, now: OffsetDateTime) -> Group {
    Group {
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
    }
}

fn make_agent(
    group_id: GroupId,
    name: &str,
    tags: Vec<&str>,
    harness: HarnessKind,
    model: &str,
    tier: Tier,
    now: OffsetDateTime,
) -> Agent {
    Agent {
        id: AgentId::new(),
        group_id,
        template_id: None,
        provider_id: None,
        name: name.into(),
        tags: tags.into_iter().map(Into::into).collect(),
        harness,
        tier,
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
    }
}

fn record_turn(
    db: &mut Store,
    agent: &Agent,
    generation: u64,
    model: &str,
    source_label: Option<&str>,
    usage: TokenUsage,
    tool_count: u64,
    now: OffsetDateTime,
) {
    let start = now - time::Duration::minutes(5);
    let lease = db
        .issue_lease(Lease {
            id: LeaseId::new(),
            agent_id: agent.id,
            group_id: agent.group_id,
            generation,
            harness: agent.harness,
            model: model.into(),
            token_hash: LeaseId::new().to_string(),
            thread_ref: None,
            charter_rev: 0,
            bylaws_rev: 0,
            active: false,
            started_at: start,
            ended_at: Some(now),
        })
        .unwrap();
    let turn = Turn {
        id: TurnId::new(),
        group_id: agent.group_id,
        agent_id: agent.id,
        lease_id: lease.id,
        template_id: None,
        harness: agent.harness,
        model: model.into(),
        state: TurnState::Completed,
        origin: TurnOrigin::System,
        source_label: source_label.map(Into::into),
        source_ref: None,
        trigger_task_id: None,
        prompt: String::new(),
        steers: Vec::new(),
        output: String::new(),
        tools: Vec::new(),
        tool_outputs: Vec::new(),
        tool_count,
        stdout_bytes: 0,
        usage,
        started_at: start,
        ended_at: Some(now),
        ops_summary: Some(TurnOpsSummary::default()),
        error: None,
    };
    db.create_turn(&turn).unwrap();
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
fn quota_weight_matches_web_table() {
    assert_eq!(
        quota_weight(Some("pi:deepseek-flash"), None, None, None),
        1.0
    );
    assert_eq!(
        quota_weight(None, Some("pi-light"), Some("pi"), Some("micro")),
        1.0
    );
    assert_eq!(
        quota_weight(None, Some("deepseek"), Some("codex"), Some("light")),
        1.0
    );
    assert_eq!(
        quota_weight(Some("codex:gpt-6.3-astra"), None, None, None),
        25.0
    );
    assert_eq!(
        quota_weight(None, Some("gemini-4-neon-high"), Some("antigravity"), None),
        25.0
    );
    assert_eq!(
        quota_weight(
            None,
            Some("gemini-4-carbon-high"),
            Some("antigravity"),
            None
        ),
        25.0
    );
    assert_eq!(
        quota_weight(None, Some("custom-model"), Some("codex"), Some("heavy")),
        25.0
    );
    assert_eq!(
        quota_weight(None, Some("neon"), Some("antigravity"), None),
        25.0
    );
    assert_eq!(
        quota_weight(None, Some("carbon"), Some("antigravity"), None),
        25.0
    );
    assert_eq!(
        quota_weight(
            None,
            Some("gemini-helium-medium"),
            Some("antigravity"),
            None
        ),
        3.0
    );
    assert_eq!(
        quota_weight(None, Some("gpt-6.2-sol"), Some("codex"), None),
        3.0
    );
    assert_eq!(
        quota_weight(None, Some("custom"), Some("codex"), Some("light")),
        3.0
    );
    assert_eq!(
        quota_weight(None, Some("gemini-helium-high"), Some("antigravity"), None),
        8.0
    );
    assert_eq!(
        quota_weight(None, Some("custom"), Some("antigravity"), Some("standard")),
        8.0
    );
    assert_eq!(
        quota_weight(None, Some("unknown-model"), Some("codex"), None),
        8.0
    );
    assert_eq!(
        quota_weight(None, Some("my-pi-runner"), Some("custom"), None),
        1.0
    );
}

#[test]
fn normalizes_all_canonical_origins() {
    let cases = [
        (Some("Task · W3-A"), "task_system"),
        (Some("task"), "task_system"),
        (Some("Board #4 · Task · Build"), "task_system"),
        (Some("Dispatch · Ship"), "dispatch_relay"),
        (Some("Board #8 · Dispatch · Ship"), "dispatch_relay"),
        (Some("Secretary · Root"), "dispatch_relay"),
        (Some("Parent · Core"), "dispatch_relay"),
        (Some("dispatch_ready"), "dispatch_relay"),
        (Some("Board #12 · Alice"), "board_single"),
        (Some("Board Inbox · 3 messages"), "board_batch"),
        (Some("auto_compact"), "auto_compact"),
        (Some("idle_hint"), "idle_hint"),
        (Some("Ingress Callback"), "channel"),
        (Some("Board #2 · Ingress Callback"), "channel"),
        (Some("Board #3 · Channel · chat-ops"), "channel"),
        (Some("Board #5 · Channel Alert"), "channel"),
        (Some("Operator"), "operator"),
        (Some("Board #9 · Internal Alert"), "alert"),
        (Some("Internal Alert"), "alert"),
        (Some("Board #10 · Timer"), "timer"),
        (Some("timer_fired"), "timer"),
        (Some("scheduled_wake"), "scheduled_wake"),
        (Some("Board #11 · Interact · Review"), "interact"),
        (Some("interact"), "interact"),
        (Some("Meta-Inspection · Alpha"), "other"),
        (None, "other"),
    ];
    for (input, expected) in cases {
        assert_eq!(normalize_origin(input).0, expected, "{input:?}");
    }
}

#[test]
fn dashboard_builds_three_dimensional_breakdown_and_buckets() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();
    let mut sec = make_group("RootSec", now);
    let mut team = make_group("TeamA", now);
    let root = make_agent(
        sec.id,
        "Root",
        vec![SYSTEM_LEADER],
        HarnessKind::Antigravity,
        "gemini-4-neon-high",
        Tier::Heavy,
        now,
    );
    let deputy = make_agent(
        sec.id,
        "Deputy",
        vec!["secretary:deputy"],
        HarnessKind::Antigravity,
        "gemini-4-carbon-high",
        Tier::Standard,
        now,
    );
    let envoy = make_agent(
        sec.id,
        "Envoy",
        vec!["secretary:envoy"],
        HarnessKind::Antigravity,
        "gemini-helium-medium",
        Tier::Light,
        now,
    );
    let leader = make_agent(
        team.id,
        "Lead",
        vec![],
        HarnessKind::Codex,
        "gpt-6.3-astra",
        Tier::Heavy,
        now,
    );
    let worker = make_agent(
        team.id,
        "Leaf",
        vec![SYSTEM_WORKER],
        HarnessKind::Pi,
        "deepseek-flash",
        Tier::Micro,
        now,
    );
    sec.leader_agent_id = Some(root.id);
    team.leader_agent_id = Some(leader.id);
    db.create_group(&sec).unwrap();
    db.create_group(&team).unwrap();
    for a in [&root, &deputy, &envoy, &leader, &worker] {
        db.create_agent(a).unwrap();
    }
    db.save_secretary_config(&SecretaryConfig {
        group_id: Some(sec.id),
        alert_on_decide: true,
    })
    .unwrap();

    record_turn(
        &mut db,
        &root,
        1,
        "gemini-4-neon-high",
        Some("Operator"),
        tok(1000, 800, 100),
        0,
        now,
    );
    record_turn(
        &mut db,
        &deputy,
        1,
        "gemini-4-carbon-high",
        Some("Board #7 · Internal Alert"),
        tok(500, 300, 50),
        1,
        now,
    );
    record_turn(
        &mut db,
        &envoy,
        1,
        "gemini-helium-medium",
        Some("Board #4 · Channel · chat"),
        tok(200, 50, 20),
        2,
        now,
    );
    record_turn(
        &mut db,
        &leader,
        1,
        "gpt-6.3-astra",
        Some("Task · Plan"),
        tok(400, 200, 40),
        1,
        now,
    );
    record_turn(
        &mut db,
        &worker,
        1,
        "deepseek-flash",
        Some("auto_compact"),
        tok(600, 300, 30),
        0,
        now,
    );

    let dash = db
        .dashboard_in_window(None, DashboardWindow::Hours24)
        .unwrap();
    let roles = &dash.usage.breakdown.by_role;
    assert_eq!(
        roles.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(),
        [
            "coord:root_leader",
            "coord:sec_deputy",
            "coord:group_leader",
            "exec:leaf_worker"
        ]
    );
    assert_eq!(
        (
            roles[0].turns,
            roles[0].billable_tokens,
            roles[0].weighted_quota_units,
            roles[0].zero_tool_turns,
            roles[0].zero_tool_billable
        ),
        (1, 300, 7500, 1, 300)
    );
    assert_eq!(
        (
            roles[1].turns,
            roles[1].billable_tokens,
            roles[1].weighted_quota_units,
            roles[1].one_tool_turns,
            roles[1].one_tool_billable
        ),
        (2, 420, 6760, 1, 250)
    );
    assert_eq!(
        (
            roles[2].turns,
            roles[2].billable_tokens,
            roles[2].weighted_quota_units,
            roles[2].one_tool_turns
        ),
        (1, 240, 6000, 1)
    );
    assert_eq!(
        (
            roles[3].turns,
            roles[3].billable_tokens,
            roles[3].weighted_quota_units,
            roles[3].zero_tool_turns
        ),
        (1, 330, 330, 1)
    );

    let coord_origins: Vec<&str> = dash
        .usage
        .breakdown
        .coordination_by_origin
        .iter()
        .map(|o| o.origin.as_str())
        .collect();
    assert_eq!(
        coord_origins,
        ["operator", "alert", "task_system", "channel"]
    );
    let heavy_origins: Vec<&str> = dash
        .usage
        .breakdown
        .heavy_by_origin
        .iter()
        .map(|o| o.origin.as_str())
        .collect();
    assert_eq!(heavy_origins, ["operator", "alert", "task_system"]);
    assert_eq!(
        dash.usage.breakdown.coordination_by_origin[0].zero_or_one_tool_turns,
        1
    );
    assert_eq!(
        dash.usage.breakdown.coordination_by_origin[0].zero_or_one_tool_billable,
        300
    );

    let agy = dash
        .usage
        .by_harness
        .iter()
        .find(|b| b.key == "antigravity")
        .unwrap();
    assert_eq!(
        (
            agy.coord_turns,
            agy.exec_turns,
            agy.coord_billable,
            agy.exec_billable
        ),
        (3, 0, 720, 0)
    );
    assert_eq!((agy.zero_tool_turns, agy.one_tool_turns), (1, 1));
    assert_eq!(agy.cache_hit_pct, 67.6);
    assert_eq!(agy.weighted_quota_units, 14_260);
    let pi = dash
        .usage
        .by_harness
        .iter()
        .find(|b| b.key == "pi")
        .unwrap();
    assert_eq!(
        (
            pi.coord_turns,
            pi.exec_turns,
            pi.quota_weight,
            pi.weighted_quota_units
        ),
        (0, 1, 1.0, 330)
    );

    let legacy = serde_json::json!({"total": TokenUsage::default(), "cache_hit_rate": 0.0, "turns": 0, "by_harness": [], "by_model": [], "by_group": []});
    let parsed: UsageMetrics = serde_json::from_value(legacy).unwrap();
    assert!(parsed.breakdown.by_role.is_empty());
}

#[test]
fn quota_weight_aligns_sol_standard_and_pi_check() {
    use super::weight::quota_weight as qw;
    let s = Some;
    assert_eq!(qw(None, s("gpt-6.2-sol"), s("codex"), s("standard")), 8.0);
    assert_eq!(
        qw(s("codex-sol-standard"), s("gpt-6.2-sol"), s("codex"), None),
        8.0
    );
    assert_eq!(qw(None, s("gpt-6.2-sol"), s("codex"), s("light")), 3.0);
    assert_eq!(
        qw(s("pi-check"), s("deepseek-flash"), s("pi"), s("micro")),
        1.0
    );
}
