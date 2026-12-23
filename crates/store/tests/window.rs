use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::*;
use workshop_store::*;

struct Fixture {
    dir: tempfile::TempDir,
    db: Store,
    group: Group,
    agent: Agent,
    lease: Lease,
    now: OffsetDateTime,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();
    let group = Group {
        id: GroupId::new(),
        parent_group_id: None,
        title: "Window".into(),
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
        created_at: now - Duration::days(60),
        updated_at: now,
    };
    db.create_group(&group).unwrap();
    let agent = Agent {
        id: AgentId::new(),
        group_id: group.id,
        template_id: None,
        provider_id: None,
        name: "Runner".into(),
        tags: vec![SYSTEM_WORKER.into()],
        harness: HarnessKind::Codex,
        tier: Tier::Standard,
        model: "m".into(),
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
    let lease = db
        .issue_lease(Lease {
            id: LeaseId::new(),
            agent_id: agent.id,
            group_id: group.id,
            generation: 1,
            harness: HarnessKind::Codex,
            model: "m".into(),
            token_hash: "digest".into(),
            thread_ref: None,
            charter_rev: 0,
            bylaws_rev: 0,
            active: true,
            started_at: now,
            ended_at: None,
        })
        .unwrap();
    Fixture {
        dir,
        db,
        group,
        agent,
        lease,
        now,
    }
}

fn turn(
    f: &Fixture,
    start: OffsetDateTime,
    end: Option<OffsetDateTime>,
    usage: TokenUsage,
) -> Turn {
    Turn {
        id: TurnId::new(),
        group_id: f.group.id,
        agent_id: f.agent.id,
        lease_id: f.lease.id,
        template_id: None,
        harness: HarnessKind::Codex,
        model: "m".into(),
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
        started_at: start,
        ended_at: end,
        ops_summary: None,
        error: None,
    }
}

fn insert_tool(f: &Fixture, at: OffsetDateTime, tool: &str, detail: &str) {
    let conn = rusqlite::Connection::open(f.dir.path().join("state")).unwrap();
    let stamp = serde_json::to_string(&at.format(&Rfc3339).unwrap()).unwrap();
    let payload = serde_json::to_string(&EventPayload::ToolActivity {
        lease_id: f.lease.id,
        tool: tool.into(),
        detail: detail.into(),
    })
    .unwrap();
    conn.execute(
        "INSERT INTO events(group_id,at,payload) VALUES (?,?,?)",
        rusqlite::params![f.group.id.to_string(), stamp, payload],
    )
    .unwrap();
}

fn task(f: &Fixture, status: TaskStatus, settled: Option<OffsetDateTime>) -> Task {
    let created = f.now - Duration::days(40);
    Task {
        id: TaskId::new(),
        group_id: f.group.id,
        kind: TaskKind::Implement,
        assignee_agent_id: f.agent.id,
        issuer_agent_id: None,
        status,
        repair_budget: 2,
        repair_count: 0,
        title: "t".into(),
        summary: None,
        material_ids: vec![],
        verdict: None,
        item_id: None,
        parent_task_id: None,
        phase: TaskPhase::Done,
        progress: None,
        status_note: None,
        steps: vec![],
        started_at: Some(created),
        submitted_at: settled.map(|at| at - Duration::seconds(30)),
        settled_at: settled,
        created_at: created,
        updated_at: settled.unwrap_or(created),
    }
}

fn put(f: &Fixture, item: &Task) {
    let conn = rusqlite::Connection::open(f.dir.path().join("state")).unwrap();
    conn.execute(
        "INSERT INTO tasks(data) VALUES (?)",
        [serde_json::to_string(item).unwrap()],
    )
    .unwrap();
}

fn usage(input: u64, output: u64, cached: u64, context: u64) -> TokenUsage {
    TokenUsage {
        input,
        output,
        cached,
        total: input + output,
        context_used: context,
        ..Default::default()
    }
}

#[test]
fn tail_after_last_tool_is_bounded() {
    let f = fixture();
    let start = f.now - Duration::minutes(10);
    insert_tool(&f, start + Duration::seconds(1), "read_file", "a");
    insert_tool(&f, start + Duration::seconds(2), "read_file", "b");
    insert_tool(&f, start + Duration::seconds(3), "run_command", "ls");
    let retry_end = start + Duration::minutes(5);
    let summary =
        f.db.summarize_turn_ops(f.lease.id, start, retry_end)
            .unwrap();
    assert_eq!(summary.streaks.len(), 2);
    assert_eq!(summary.streaks[0].duration_ms, 2000);
    assert_eq!(summary.streaks[1].category, "shell");
    assert_eq!(summary.streaks[1].duration_ms, 10_000);
    let quick_end = start + Duration::seconds(4);
    let quick =
        f.db.summarize_turn_ops(f.lease.id, start, quick_end)
            .unwrap();
    assert_eq!(quick.streaks[1].duration_ms, 1000);
    insert_tool(&f, start + Duration::seconds(4), "run_command", "pwd");
    let longer =
        f.db.summarize_turn_ops(f.lease.id, start, retry_end)
            .unwrap();
    assert_eq!(longer.streaks[1].ops, 2);
    assert_eq!(longer.streaks[1].duration_ms, 1000 + 10_000);
}

#[test]
fn pi_web_and_browser_tools_are_classified() {
    let f = fixture();
    let start = f.now - Duration::minutes(10);
    let tools = [
        ("read", "x"),
        ("edit", "x"),
        ("write", "x"),
        ("bash", "cargo test"),
        ("search_web", "q"),
        ("read_url_content", "u"),
        ("browser_click", "b"),
        ("mcp_thing", "m"),
    ];
    for (i, (tool, detail)) in tools.iter().enumerate() {
        insert_tool(&f, start + Duration::seconds(i as i64 * 5), tool, detail);
    }
    let end = start + Duration::minutes(1);
    let summary = f.db.summarize_turn_ops(f.lease.id, start, end).unwrap();
    let cats: Vec<(&str, u64)> = summary
        .streaks
        .iter()
        .map(|s| (s.category.as_str(), s.ops))
        .collect();
    assert_eq!(
        cats,
        [
            ("read", 1),
            ("edit", 2),
            ("verify", 1),
            ("read", 2),
            ("verify", 1),
            ("other", 1)
        ]
    );
}

#[test]
fn window_filters_turns_tasks_and_keeps_live_counts() {
    let f = fixture();
    let old = f.now - Duration::days(10);
    let recent = f.now - Duration::hours(2);
    let mut finished = turn(
        &f,
        old,
        Some(old + Duration::minutes(5)),
        usage(100, 10, 40, 500),
    );
    finished.ops_summary = Some(TurnOpsSummary::default());
    let mut fresh = turn(
        &f,
        recent,
        Some(recent + Duration::minutes(5)),
        usage(200, 20, 50, 900),
    );
    fresh.ops_summary = Some(TurnOpsSummary::default());
    f.db.create_turn(&finished).unwrap();
    f.db.create_turn(&fresh).unwrap();
    put(&f, &task(&f, TaskStatus::Settled, Some(old)));
    put(&f, &task(&f, TaskStatus::Settled, Some(recent)));
    put(&f, &task(&f, TaskStatus::Open, None));

    let all = f.db.dashboard(Some(f.group.id)).unwrap();
    assert_eq!(all.window, "all");
    assert_eq!(all.usage.turns, 2);
    assert_eq!(all.quality.total_tasks, 3);

    let day =
        f.db.dashboard_in_window(Some(f.group.id), DashboardWindow::Hours24)
            .unwrap();
    assert_eq!(day.window, "24h");
    assert_eq!(day.usage.turns, 1);
    assert_eq!(day.usage.total.input, 200);
    assert_eq!(day.quality.total_tasks, 2);
    assert_eq!(day.quality.settled_tasks, 1);
    assert_eq!(day.quality.open_tasks, 1);
    assert_eq!(day.fleet.total_agents, 1);

    let week =
        f.db.dashboard_in_window(Some(f.group.id), DashboardWindow::Days7)
            .unwrap();
    assert_eq!(week.usage.turns, 1);
    let month =
        f.db.dashboard_in_window(Some(f.group.id), DashboardWindow::Days30)
            .unwrap();
    assert_eq!(month.usage.turns, 2);
    assert_eq!(month.window, "30d");
}

#[test]
fn billable_and_context_kpis() {
    let f = fixture();
    let base = f.now - Duration::hours(1);
    let loads = [
        (1000u64, 100u64, 400u64, 7_000u64),
        (500, 50, 500, 9_000),
        (300, 30, 0, 100),
    ];
    for (i, (input, output, cached, ctx)) in loads.iter().enumerate() {
        let start = base + Duration::minutes(i as i64);
        let mut item = turn(
            &f,
            start,
            Some(start + Duration::seconds(30)),
            usage(*input, *output, *cached, *ctx),
        );
        item.ops_summary = Some(TurnOpsSummary {
            total_ops: (i as u64 + 1) * 2,
            edit_ops: 0,
            streaks: vec![],
        });
        f.db.create_turn(&item).unwrap();
    }
    let dash = f.db.dashboard(Some(f.group.id)).unwrap();
    assert_eq!(dash.usage.total.input, 1800);
    assert_eq!(dash.usage.uncached_input, 1800 - 900);
    assert_eq!(dash.usage.billable_tokens, 900 + 180);
    assert_eq!(dash.usage.max_context_tokens, 9_000);
    assert_eq!(dash.usage.p90_tokens_per_step, 550);
    let empty = fixture().db.dashboard(None).unwrap();
    assert_eq!(empty.usage.p90_tokens_per_step, 0);
    assert_eq!(empty.usage.max_context_tokens, 0);
}

#[test]
fn ended_turns_persist_summaries_and_skip_event_scans() {
    let f = fixture();
    let start = f.now - Duration::minutes(30);
    let end = start + Duration::minutes(2);
    let legacy = turn(&f, start, Some(end), usage(10, 5, 0, 0));
    f.db.create_turn(&legacy).unwrap();
    insert_tool(&f, start + Duration::seconds(5), "read_file", "a");
    insert_tool(&f, start + Duration::seconds(6), "edit_file", "b");
    let first = f.db.dashboard(Some(f.group.id)).unwrap();
    assert_eq!(first.operations.total_ops, 2);
    let stored = f.db.list_turns(Some(f.group.id)).unwrap();
    let sealed = stored[0].ops_summary.clone().expect("summary persisted");
    assert_eq!(sealed.total_ops, 2);
    assert_eq!(sealed.edit_ops, 1);

    let conn = rusqlite::Connection::open(f.dir.path().join("state")).unwrap();
    conn.execute(
        "DELETE FROM events WHERE json_extract(payload,'$.type')='tool_activity'",
        [],
    )
    .unwrap();
    let second = f.db.dashboard(Some(f.group.id)).unwrap();
    assert_eq!(second.operations.total_ops, 2);
    assert_eq!(second.operations.by_category.len(), 2);

    let running = turn(&f, start, None, usage(1, 1, 0, 0));
    f.db.create_turn(&running).unwrap();
    f.db.dashboard(Some(f.group.id)).unwrap();
    let running_row =
        f.db.list_turns(Some(f.group.id))
            .unwrap()
            .into_iter()
            .find(|t| t.id == running.id)
            .unwrap();
    assert!(running_row.ops_summary.is_none());
}

#[test]
fn events_type_index_exists_and_cycles_skip_event_scan() {
    let f = fixture();
    let conn = rusqlite::Connection::open(f.dir.path().join("state")).unwrap();
    let found: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name='idx_events_type_group_seq'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(found, 1);
    let settled = f.now - Duration::days(1);
    put(&f, &task(&f, TaskStatus::Settled, Some(settled)));
    conn.execute("UPDATE events SET payload='{bad json'", [])
        .unwrap();
    let dash = f.db.dashboard(Some(f.group.id)).unwrap();
    assert_eq!(dash.quality.settled_tasks, 1);
    assert_eq!(dash.efficiency.avg_task_cycle_ms, 39 * 86_400_000);
    assert_eq!(
        dash.efficiency.avg_exec_ms,
        40 * 86_400_000 - 86_400_000 - 30_000
    );
    assert_eq!(dash.efficiency.avg_settle_lag_ms, 30_000);
}

#[test]
fn inbox_timeouts_respect_window() {
    let mut f = fixture();
    for (age, body) in [
        (Duration::days(9), "[Inbox Timeout] old"),
        (Duration::hours(1), "[Inbox Timeout] new"),
    ] {
        let post = Post {
            id: PostId::new(),
            seq: 0,
            group_id: f.group.id,
            author_agent_id: None,
            author_label: "system".into(),
            origin: PostOrigin::System,
            system_event: None,
            body: body.into(),
            mentions: vec![],
            woke_agent_ids: vec![],
            material_ids: vec![],
            created_at: f.now - age,
        };
        f.db.append_post(post).unwrap();
    }
    let all = f.db.dashboard(Some(f.group.id)).unwrap();
    assert_eq!(all.fleet.inbox_timeouts, 2);
    let day =
        f.db.dashboard_in_window(Some(f.group.id), DashboardWindow::Hours24)
            .unwrap();
    assert_eq!(day.fleet.inbox_timeouts, 1);
}

#[test]
fn human_turn_latency_percentiles_slow_turns_and_window() {
    let f = fixture();
    let (h, b) = (TurnOrigin::Human, TurnOrigin::Board);
    let (ok, err) = (TurnState::Completed, TurnState::Failed);
    let specs = [
        (4320i64, 300_000i64, h, ok, 2u64),
        (300, 10_000, h, ok, 1),
        (240, 30_000, h, ok, 2),
        (180, 60_000, h, ok, 3),
        (120, 130_000, h, ok, 4),
        (60, 200_000, h, ok, 9),
        (30, 250_000, b, ok, 5),
        (20, 180_000, h, err, 6),
    ];
    let mut ids = Vec::new();
    for (age_m, dur_ms, origin, state, ops) in specs {
        let start = f.now - Duration::minutes(age_m);
        let end = start + Duration::milliseconds(dur_ms);
        let mut t = turn(&f, start, Some(end), usage(100, 20, 0, 1000));
        t.origin = origin;
        t.state = state;
        t.ops_summary = Some(TurnOpsSummary {
            total_ops: ops,
            ..Default::default()
        });
        ids.push(t.id);
        f.db.create_turn(&t).unwrap();
    }
    let day =
        f.db.dashboard_in_window(Some(f.group.id), DashboardWindow::Hours24)
            .unwrap();
    let lat = &day.human_turn_latency;
    assert_eq!(
        (lat.sample_count, lat.p50_ms, lat.p90_ms, lat.max_ms),
        (5, 60_000, 200_000, 200_000)
    );
    assert_eq!(
        (lat.threshold_ms, lat.slow_count, lat.slow_turns.len()),
        (SLOW_HUMAN_TURN_MS, 2, 2)
    );
    assert_eq!(lat.slow_turns[0].turn_id, ids[5]);
    assert_eq!(lat.slow_turns[0].agent_name, "Runner");
    assert_eq!(
        (lat.slow_turns[0].duration_ms, lat.slow_turns[0].tool_calls),
        (200_000, 9)
    );
    assert_eq!(lat.slow_turns[1].turn_id, ids[4]);
    assert!(!lat.slow_turns[0].started_at.is_empty());
    let all = f.db.dashboard(Some(f.group.id)).unwrap();
    assert_eq!(
        (
            all.human_turn_latency.sample_count,
            all.human_turn_latency.max_ms,
            all.human_turn_latency.slow_count
        ),
        (6, 300_000, 3)
    );
}
