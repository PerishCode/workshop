use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::*;
use workshop_store::*;

fn make_store() -> (tempfile::TempDir, Store, Group, OffsetDateTime) {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();
    let g = Group {
        id: GroupId::new(),
        parent_group_id: None,
        title: "Alpha".into(),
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
        created_at: now - Duration::hours(2),
        updated_at: now,
    };
    db.create_group(&g).unwrap();
    (dir, db, g, now)
}

fn make_agent(
    group_id: GroupId,
    name: &str,
    leader: bool,
    tier: Tier,
    harness: HarnessKind,
    turn_state: TurnState,
    retired_at: Option<OffsetDateTime>,
) -> Agent {
    Agent {
        id: AgentId::new(),
        group_id,
        template_id: None,
        provider_id: None,
        name: name.into(),
        tags: vec![if leader { SYSTEM_LEADER } else { SYSTEM_WORKER }.into()],
        harness,
        tier,
        model: "test-model".into(),
        effort: Effort::Medium,
        context: None,
        cwd: None,
        repo_root: None,
        base_branch: None,
        worktree_path: None,
        branch: None,
        active_lease: None,
        turn_state,
        created_at: OffsetDateTime::now_utc(),
        retired_at,
        retire_reason: retired_at.map(|_| "done".into()),
    }
}

fn make_lease(agent_id: AgentId, group_id: GroupId) -> Lease {
    Lease {
        id: LeaseId::new(),
        agent_id,
        group_id,
        generation: 1,
        harness: HarnessKind::Codex,
        model: "test-model".into(),
        token_hash: "digest".into(),
        thread_ref: None,
        charter_rev: 0,
        bylaws_rev: 0,
        active: true,
        started_at: OffsetDateTime::now_utc(),
        ended_at: None,
    }
}

fn make_turn(
    group_id: GroupId,
    agent_id: AgentId,
    lease_id: LeaseId,
    harness: HarnessKind,
    state: TurnState,
    started_at: OffsetDateTime,
    ended_at: Option<OffsetDateTime>,
    total_tokens: u64,
) -> Turn {
    Turn {
        id: TurnId::new(),
        group_id,
        agent_id,
        lease_id,
        template_id: None,
        harness,
        model: "test-model".into(),
        state,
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
        usage: TokenUsage {
            input: total_tokens / 2,
            output: total_tokens - total_tokens / 2,
            cached: 0,
            total: total_tokens,
            ..Default::default()
        },
        started_at,
        ended_at,
        ops_summary: None,
        error: None,
    }
}

fn insert_tool_event(
    dir: &tempfile::TempDir,
    group_id: GroupId,
    lease_id: LeaseId,
    at: OffsetDateTime,
    tool: &str,
    detail: &str,
) {
    let conn = rusqlite::Connection::open(dir.path().join("state")).unwrap();
    let stamp = serde_json::to_string(&at.format(&Rfc3339).unwrap()).unwrap();
    let payload = serde_json::to_string(&EventPayload::ToolActivity {
        lease_id,
        tool: tool.into(),
        detail: detail.into(),
    })
    .unwrap();
    conn.execute(
        "INSERT INTO events(group_id,at,payload) VALUES (?,?,?)",
        rusqlite::params![group_id.to_string(), stamp, payload],
    )
    .unwrap();
}

#[test]
fn fleet_retired_inbox_timeouts_and_stalled_turns() {
    let (dir, mut db, g, now) = make_store();
    let leader = make_agent(
        g.id,
        "Leader",
        true,
        Tier::Heavy,
        HarnessKind::Antigravity,
        TurnState::Streaming,
        None,
    );
    let worker = make_agent(
        g.id,
        "worker-1",
        false,
        Tier::Standard,
        HarnessKind::Codex,
        TurnState::Completed,
        None,
    );
    let retired_stream = make_agent(
        g.id,
        "old-stream",
        false,
        Tier::Light,
        HarnessKind::Codex,
        TurnState::Streaming,
        Some(now - Duration::minutes(10)),
    );
    let retired_err = make_agent(
        g.id,
        "old-err",
        false,
        Tier::Light,
        HarnessKind::Codex,
        TurnState::Failed,
        Some(now - Duration::minutes(10)),
    );
    for a in [&leader, &worker, &retired_stream, &retired_err] {
        db.create_agent(a).unwrap();
    }
    let l_leader = db.issue_lease(make_lease(leader.id, g.id)).unwrap();
    let l_worker = db.issue_lease(make_lease(worker.id, g.id)).unwrap();
    let _l_old = db.issue_lease(make_lease(retired_stream.id, g.id)).unwrap();

    for (sys, body) in [
        (Some("inbox_timeout"), "waiting"),
        (None, "  [Inbox Timeout] @Leader waiting"),
        (None, "normal mention [Inbox Timeout] later"),
    ] {
        db.append_post(Post {
            id: PostId::new(),
            seq: 0,
            group_id: g.id,
            author_agent_id: None,
            author_label: "System".into(),
            origin: PostOrigin::System,
            system_event: sys.map(str::to_string),
            body: body.into(),
            mentions: vec![],
            woke_agent_ids: vec![],
            material_ids: vec![],
            created_at: now,
        })
        .unwrap();
    }

    let t_leader = make_turn(
        g.id,
        leader.id,
        l_leader.id,
        HarnessKind::Antigravity,
        TurnState::Streaming,
        now - Duration::seconds(620),
        None,
        0,
    );
    let t_worker = make_turn(
        g.id,
        worker.id,
        l_worker.id,
        HarnessKind::Codex,
        TurnState::Streaming,
        now - Duration::seconds(500),
        None,
        0,
    );
    let t_fresh = make_turn(
        g.id,
        worker.id,
        l_worker.id,
        HarnessKind::Codex,
        TurnState::Streaming,
        now - Duration::seconds(120),
        None,
        0,
    );
    for t in [&t_leader, &t_worker, &t_fresh] {
        db.create_turn(t).unwrap();
    }
    for idx in 0..70 {
        insert_tool_event(
            &dir,
            g.id,
            l_leader.id,
            now - Duration::seconds(600 - idx),
            "read_file",
            "src/lib.rs",
        );
    }
    insert_tool_event(
        &dir,
        g.id,
        l_leader.id,
        now - Duration::seconds(10),
        "inbox",
        "timeout notice",
    );

    let dash = db.dashboard(Some(g.id)).unwrap();
    assert_eq!(dash.fleet.total_agents, 4);
    assert_eq!(dash.fleet.active_agents, 2);
    assert_eq!(dash.fleet.retired_agents, 2);
    assert_eq!(dash.fleet.live_leases, 2);
    assert_eq!(dash.fleet.streaming_agents, 1);
    assert_eq!(dash.fleet.error_agents, 0);
    assert_eq!(dash.fleet.inbox_timeouts, 2);
    assert_eq!(dash.fleet.stalled_turns.len(), 2);
    assert_eq!(dash.fleet.stalled_turns[0].turn_id, t_leader.id);
    assert_eq!(dash.fleet.stalled_turns[0].role, "leader");
    assert_eq!(dash.fleet.stalled_turns[0].agent_name, "Leader");
    assert_eq!(dash.fleet.stalled_turns[0].tool_count, 70);
    assert_eq!(dash.fleet.stalled_turns[1].turn_id, t_worker.id);
    assert_eq!(dash.fleet.stalled_turns[1].role, "worker");
}

#[test]
fn sweep_line_parallelism_and_task_cycles() {
    let (dir, mut db, g, now) = make_store();
    let a1 = make_agent(
        g.id,
        "w1",
        false,
        Tier::Standard,
        HarnessKind::Codex,
        TurnState::Completed,
        None,
    );
    let a2 = make_agent(
        g.id,
        "w2",
        false,
        Tier::Standard,
        HarnessKind::Codex,
        TurnState::Completed,
        None,
    );
    db.create_agent(&a1).unwrap();
    db.create_agent(&a2).unwrap();
    let l1 = db.issue_lease(make_lease(a1.id, g.id)).unwrap();
    let l2 = db.issue_lease(make_lease(a2.id, g.id)).unwrap();

    let t0 = now - Duration::minutes(5);
    let turns = [
        make_turn(
            g.id,
            a1.id,
            l1.id,
            HarnessKind::Codex,
            TurnState::Completed,
            t0,
            Some(t0 + Duration::seconds(10)),
            100,
        ),
        make_turn(
            g.id,
            a2.id,
            l2.id,
            HarnessKind::Codex,
            TurnState::Completed,
            t0 + Duration::seconds(4),
            Some(t0 + Duration::seconds(14)),
            100,
        ),
        make_turn(
            g.id,
            a1.id,
            l1.id,
            HarnessKind::Codex,
            TurnState::Completed,
            t0 + Duration::seconds(20),
            Some(t0 + Duration::seconds(30)),
            100,
        ),
    ];
    for t in &turns {
        db.create_turn(t).unwrap();
    }

    for i in 0..10 {
        let created = t0;
        let settled_at = created + Duration::seconds((i as i64 + 1) * 10);
        let mut task = Task {
            id: TaskId::new(),
            group_id: g.id,
            kind: TaskKind::Implement,
            assignee_agent_id: a1.id,
            issuer_agent_id: None,
            status: TaskStatus::Settled,
            repair_budget: 2,
            repair_count: 0,
            title: format!("T-{i}"),
            summary: None,
            material_ids: vec![],
            verdict: None,
            item_id: None,
            parent_task_id: None,
            phase: TaskPhase::Done,
            progress: Some(100),
            status_note: None,
            steps: vec![],
            started_at: Some(created),
            submitted_at: None,
            settled_at: Some(settled_at),
            created_at: created,
            updated_at: settled_at,
        };
        let mut open = task.clone();
        open.status = TaskStatus::Open;
        open.updated_at = created;
        db.create_task(&open).unwrap();
        let conn = rusqlite::Connection::open(dir.path().join("state")).unwrap();
        conn.execute(
            "UPDATE tasks SET data=? WHERE id=?",
            rusqlite::params![serde_json::to_string(&task).unwrap(), task.id.to_string()],
        )
        .unwrap();

        if i == 0 {
            let mut sub1 = task.clone();
            sub1.status = TaskStatus::Submitted;
            sub1.updated_at = created + Duration::seconds(2);
            db.append_event(Some(g.id), EventPayload::TaskChanged(sub1))
                .unwrap();
            let mut sub2 = task.clone();
            sub2.status = TaskStatus::Submitted;
            sub2.updated_at = created + Duration::seconds(6);
            db.append_event(Some(g.id), EventPayload::TaskChanged(sub2))
                .unwrap();
            task.updated_at = settled_at;
            db.append_event(Some(g.id), EventPayload::TaskChanged(task))
                .unwrap();
        } else {
            let mut sub = task.clone();
            sub.status = TaskStatus::Submitted;
            sub.updated_at = created + Duration::seconds((i as i64 + 1) * 8);
            db.append_event(Some(g.id), EventPayload::TaskChanged(sub))
                .unwrap();
            db.append_event(Some(g.id), EventPayload::TaskChanged(task))
                .unwrap();
        }
    }

    let dash = db.dashboard(Some(g.id)).unwrap();
    assert_eq!(dash.efficiency.total_active_ms, 30_000);
    assert_eq!(dash.efficiency.wall_clock_busy_ms, 24_000);
    assert_eq!(dash.efficiency.effective_concurrency, 1.25);
    assert_eq!(dash.efficiency.single_thread_ratio, 0.75);
    assert_eq!(dash.efficiency.avg_task_cycle_ms, 55_000);
    assert_eq!(dash.efficiency.p90_task_cycle_ms, 90_000);
    assert_eq!(dash.efficiency.avg_exec_ms, 43_400);
    assert_eq!(dash.efficiency.avg_settle_lag_ms, 11_200);
}
