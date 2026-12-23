use super::*;
use crate::bridge::log::tests::test_app;

fn seed_seat(app: &App, tags: &[&str]) -> (GroupId, AgentId, LeaseId) {
    let now = Clock::now_utc().format(&Rfc3339).unwrap();
    let (gid, aid, lid) = (GroupId::new(), AgentId::new(), LeaseId::new());
    let g: Group = serde_json::from_value(json!({
        "id": gid, "title": "CompactTest", "status": "active",
        "created_at": now, "updated_at": now
    }))
    .unwrap();
    let a: Agent = serde_json::from_value(json!({
        "id": aid, "group_id": gid, "name": "Seat", "tags": tags,
        "harness": "antigravity", "tier": "standard", "model": "gemini-4-neon-high",
        "effort": "high", "turn_state": "completed", "created_at": now
    }))
    .unwrap();
    let l: Lease = serde_json::from_value(json!({
        "id": lid, "agent_id": aid, "group_id": gid, "generation": 1,
        "harness": "antigravity", "model": "gemini-4-neon-high", "token_hash": "hash",
        "thread_ref": "thr-1", "active": true, "started_at": now, "ended_at": null
    }))
    .unwrap();
    let mut db = app.db.try_lock().unwrap();
    db.create_group(&g).unwrap();
    db.create_agent(&a).unwrap();
    let issued = db.issue_lease(l).unwrap();
    (gid, aid, issued.id)
}

fn seed_peer(app: &App, gid: GroupId, tags: &[&str]) -> AgentId {
    let now = Clock::now_utc().format(&Rfc3339).unwrap();
    let aid = AgentId::new();
    let a: Agent = serde_json::from_value(json!({
        "id": aid, "group_id": gid, "name": "Peer", "tags": tags,
        "harness": "antigravity", "tier": "standard", "model": "gemini-helium-medium",
        "effort": "medium", "turn_state": "completed", "created_at": now
    }))
    .unwrap();
    app.db.try_lock().unwrap().create_agent(&a).unwrap();
    aid
}

fn seed_turn(
    app: &App,
    ids: (GroupId, AgentId, LeaseId),
    ctx: u64,
    age_secs: i64,
    origin: TurnOrigin,
    compact_reason: Option<&str>,
) {
    let (gid, aid, lid) = ids;
    let end = Clock::now_utc() - time::Duration::seconds(age_secs);
    let ended = origin != TurnOrigin::Human;
    let turn = Turn {
        id: TurnId::new(),
        group_id: gid,
        agent_id: aid,
        lease_id: lid,
        template_id: None,
        harness: HarnessKind::Antigravity,
        model: "gemini-4-neon-high".into(),
        state: if ended {
            TurnState::Completed
        } else {
            TurnState::Started
        },
        origin,
        source_label: compact_reason.map(|_| AUTO_COMPACT_LABEL.into()),
        source_ref: compact_reason.map(String::from),
        trigger_task_id: None,
        prompt: if compact_reason.is_some() {
            MILESTONE_COMPACT_PROMPT
        } else {
            "work"
        }
        .into(),
        steers: Vec::new(),
        output: String::new(),
        tools: Vec::new(),
        tool_outputs: Vec::new(),
        tool_count: 0,
        stdout_bytes: 0,
        usage: TokenUsage {
            context_used: ctx,
            ..Default::default()
        },
        started_at: end - time::Duration::seconds(5),
        ended_at: ended.then_some(end),
        ops_summary: None,
        error: None,
    };
    app.db.try_lock().unwrap().create_turn(&turn).unwrap();
}

fn seed_task(app: &App, gid: GroupId, assignee: AgentId, status: TaskStatus) {
    let now = Clock::now_utc();
    let mut task = Task {
        id: TaskId::new(),
        group_id: gid,
        kind: TaskKind::Implement,
        assignee_agent_id: assignee,
        issuer_agent_id: None,
        status: TaskStatus::Open,
        repair_budget: 1,
        repair_count: 0,
        title: "work".into(),
        summary: None,
        material_ids: Vec::new(),
        verdict: None,
        item_id: None,
        parent_task_id: None,
        phase: TaskPhase::Working,
        progress: None,
        status_note: None,
        steps: Vec::new(),
        started_at: Some(now),
        submitted_at: None,
        settled_at: None,
        created_at: now,
        updated_at: now,
    };
    let db = app.db.try_lock().unwrap();
    db.create_task(&task).unwrap();
    if status != TaskStatus::Open {
        task.status = status;
        db.overwrite_task(&task).unwrap();
    }
}

fn queue_item(app: &App, gid: GroupId, aid: AgentId) {
    app.inbox.enqueue(
        aid,
        inbox::Item {
            group_id: gid,
            seq: 1,
            author: "Worker".into(),
            body: "waiting".into(),
            queued_at: std::time::Instant::now(),
            task: None,
        },
        Vec::new(),
    );
}

#[test]
fn default_compact_tightens_non_leaf_and_keeps_leaf() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let (_, leader, _) = seed_seat(&app, &[SYSTEM_LEADER]);
    let (_, deputy, _) = seed_seat(&app, &[SYSTEM_WORKER, "secretary:deputy"]);
    let (_, envoy, _) = seed_seat(&app, &[SYSTEM_WORKER, "secretary:envoy"]);
    let (_, custom, _) = seed_seat(&app, &[SYSTEM_WORKER, "secretary:watcher"]);
    let (_, leaf, _) = seed_seat(&app, &[SYSTEM_WORKER]);
    let db = app.db.try_lock().unwrap();
    for id in [leader, deputy, envoy, custom] {
        let a = db.get_agent(id).unwrap().unwrap();
        assert_eq!(default_for(&a, &HierarchyHint::None), "120K");
    }
    let leaf_a = db.get_agent(leaf).unwrap().unwrap();
    assert_eq!(default_for(&leaf_a, &HierarchyHint::None), "180K");
    assert_eq!(default_for(&leaf_a, &HierarchyHint::L1Leader), "120K");
    assert_eq!(default_for(&leaf_a, &HierarchyHint::Secretary), "120K");
}

#[tokio::test]
async fn hard_tier_fires_with_open_tasks_and_pending_inbox_for_non_leaf_and_leaf() {
    for tags in [
        vec![SYSTEM_LEADER],
        vec![SYSTEM_WORKER, "secretary:deputy"],
        vec![SYSTEM_WORKER, "secretary:envoy"],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let ids = seed_seat(&app, &tags);
        seed_task(&app, ids.0, ids.1, TaskStatus::Open);
        queue_item(&app, ids.0, ids.1);
        seed_turn(&app, ids, 110_000, 2, TurnOrigin::Board, None);
        assert!(maybe_trigger_milestone(&app, ids.1).await);
        assert!(app.inbox.has_items(ids.1));
        let db = app.db.lock().await;
        let turns = db
            .list_turns_page(ids.0, Some(ids.1), None, None, 10)
            .unwrap()
            .items;
        let compact = turns.last().unwrap();
        assert_eq!(compact.source_label.as_deref(), Some(AUTO_COMPACT_LABEL));
        assert_eq!(compact.source_ref.as_deref(), Some(HARD_COMPACT_REASON));
        let summary = db
            .telemetry_summary(Some("24h"), None, Some(&ids.0.to_string()))
            .unwrap();
        assert_eq!(summary.actions.get(AUTO_COMPACT_LABEL).copied(), Some(1));
    }

    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let leaf = seed_seat(&app, &[SYSTEM_WORKER]);
    seed_task(&app, leaf.0, leaf.1, TaskStatus::Open);
    queue_item(&app, leaf.0, leaf.1);
    seed_turn(&app, leaf, 179_999, 2, TurnOrigin::Board, None);
    assert!(!maybe_trigger_hard(&app, leaf.1).await);

    seed_turn(&app, leaf, 180_000, 1, TurnOrigin::Board, None);
    assert!(maybe_trigger_hard(&app, leaf.1).await);
    assert!(app.inbox.has_items(leaf.1));
    let db = app.db.lock().await;
    let turns = db
        .list_turns_page(leaf.0, Some(leaf.1), None, None, 10)
        .unwrap()
        .items;
    assert_eq!(
        turns.last().unwrap().source_ref.as_deref(),
        Some(HARD_COMPACT_REASON)
    );
}

#[tokio::test]
async fn soft_tier_ignores_other_agents_open_tasks_and_respects_own_gates() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let seat = seed_seat(&app, &[SYSTEM_WORKER, "secretary:deputy"]);
    let peer = seed_peer(&app, seat.0, &[SYSTEM_WORKER]);
    seed_task(&app, seat.0, peer, TaskStatus::Open);
    seed_turn(&app, seat, 80_000, 2, TurnOrigin::Board, None);
    assert!(maybe_trigger_milestone(&app, seat.1).await);
    let db = app.db.lock().await;
    let turns = db
        .list_turns_page(seat.0, Some(seat.1), None, None, 10)
        .unwrap()
        .items;
    assert_eq!(
        turns.last().unwrap().source_ref.as_deref(),
        Some(SOFT_COMPACT_REASON)
    );
    drop(db);

    let low = seed_seat(&app, &[SYSTEM_LEADER]);
    seed_turn(&app, low, 79_999, 2, TurnOrigin::Board, None);
    assert!(!maybe_trigger_milestone(&app, low.1).await);

    let busy = seed_seat(&app, &[SYSTEM_LEADER]);
    seed_task(&app, busy.0, busy.1, TaskStatus::Open);
    seed_turn(&app, busy, 95_000, 2, TurnOrigin::Board, None);
    assert!(!maybe_trigger_milestone(&app, busy.1).await);

    let queued = seed_seat(&app, &[SYSTEM_LEADER]);
    queue_item(&app, queued.0, queued.1);
    seed_turn(&app, queued, 95_000, 2, TurnOrigin::Board, None);
    assert!(!maybe_trigger_milestone(&app, queued.1).await);

    let human = seed_seat(&app, &[SYSTEM_LEADER]);
    seed_turn(&app, human, 120_000, 10, TurnOrigin::Board, None);
    seed_turn(&app, human, 0, 1, TurnOrigin::Human, None);
    assert!(!maybe_trigger_milestone(&app, human.1).await);
    assert!(!maybe_trigger_hard(&app, human.1).await);
}

#[tokio::test]
async fn queued_agent_above_hard_ceiling_triggers_compact() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let ids = seed_seat(&app, &[SYSTEM_LEADER]);
    {
        let db = app.db.lock().await;
        let mut agent = db.get_agent(ids.1).unwrap().unwrap();
        agent.turn_state = TurnState::Queued;
        db.update_agent(&agent).unwrap();
    }
    queue_item(&app, ids.0, ids.1);
    seed_turn(&app, ids, 110_000, 2, TurnOrigin::Board, None);
    assert!(maybe_trigger_hard(&app, ids.1).await);
    assert!(app.inbox.has_items(ids.1));
}

#[tokio::test]
async fn cooldowns_and_reentry_prevent_compact_loops() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let s1 = seed_seat(&app, &[SYSTEM_LEADER]);
    seed_turn(
        &app,
        s1,
        200_000,
        181,
        TurnOrigin::System,
        Some(HARD_COMPACT_REASON),
    );
    assert!(!maybe_trigger_milestone(&app, s1.1).await);

    seed_turn(&app, s1, 130_000, 1, TurnOrigin::Board, None);
    assert!(maybe_trigger_hard(&app, s1.1).await);

    let s2 = seed_seat(&app, &[SYSTEM_LEADER]);
    seed_turn(
        &app,
        s2,
        30_000,
        120,
        TurnOrigin::System,
        Some(HARD_COMPACT_REASON),
    );
    seed_turn(&app, s2, 140_000, 1, TurnOrigin::Board, None);
    assert!(!maybe_trigger_hard(&app, s2.1).await);

    let s3 = seed_seat(&app, &[SYSTEM_LEADER]);
    seed_turn(
        &app,
        s3,
        30_000,
        200,
        TurnOrigin::System,
        Some(SOFT_COMPACT_REASON),
    );
    seed_turn(&app, s3, 95_000, 1, TurnOrigin::Board, None);
    assert!(!maybe_trigger_milestone(&app, s3.1).await);

    let s4 = seed_seat(&app, &[SYSTEM_LEADER]);
    seed_turn(
        &app,
        s4,
        30_000,
        200,
        TurnOrigin::System,
        Some(SOFT_COMPACT_REASON),
    );
    seed_turn(&app, s4, 115_000, 1, TurnOrigin::Board, None);
    assert!(maybe_trigger_milestone(&app, s4.1).await);

    let s5 = seed_seat(&app, &[SYSTEM_LEADER]);
    seed_turn(
        &app,
        s5,
        25_000,
        301,
        TurnOrigin::System,
        Some(SOFT_COMPACT_REASON),
    );
    seed_turn(&app, s5, 85_000, 1, TurnOrigin::Board, None);
    assert!(maybe_trigger_milestone(&app, s5.1).await);
}
