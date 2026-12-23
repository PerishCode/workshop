use time::{Duration, OffsetDateTime};
use workshop_core::*;
use workshop_store::*;

fn make_group(title: &str, created_at: OffsetDateTime) -> Group {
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
        created_at,
        updated_at: created_at,
    }
}

fn make_agent(group_id: GroupId, name: &str, created_at: OffsetDateTime) -> Agent {
    Agent {
        id: AgentId::new(),
        group_id,
        template_id: None,
        provider_id: None,
        name: name.into(),
        tags: vec![SYSTEM_LEADER.into()],
        harness: HarnessKind::Codex,
        tier: Tier::Standard,
        model: "mock".into(),
        effort: Effort::Medium,
        context: None,
        cwd: None,
        repo_root: None,
        base_branch: None,
        worktree_path: None,
        branch: None,
        active_lease: None,
        turn_state: TurnState::Queued,
        created_at,
        retired_at: None,
        retire_reason: None,
    }
}

#[test]
fn reorder_groups_persists_and_preserves_remaining_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let now = OffsetDateTime::now_utc();
    let g1 = make_group("One", now);
    let g2 = make_group("Two", now);
    let g3 = make_group("Three", now);

    {
        let mut db = Store::open(&path).unwrap();
        db.create_group(&g1).unwrap();
        db.create_group(&g2).unwrap();
        db.create_group(&g3).unwrap();

        let reordered = db
            .reorder_groups(&[g3.id, g1.id, GroupId::new(), g3.id])
            .unwrap();
        let ids: Vec<GroupId> = reordered.iter().map(|g| g.id).collect();
        assert_eq!(ids, vec![g3.id, g1.id, g2.id]);
        assert_eq!(reordered[0].sort_order, Some(0));
        assert_eq!(reordered[1].sort_order, Some(1));
        assert_eq!(reordered[2].sort_order, Some(2));
    }

    let db = Store::open(&path).unwrap();
    let listed: Vec<GroupId> = db
        .list_groups()
        .unwrap()
        .into_iter()
        .map(|g| g.id)
        .collect();
    assert_eq!(listed, vec![g3.id, g1.id, g2.id]);

    let g4 = make_group("Four", now);
    db.create_group(&g4).unwrap();
    let listed_with_new: Vec<GroupId> = db
        .list_groups()
        .unwrap()
        .into_iter()
        .map(|g| g.id)
        .collect();
    assert_eq!(listed_with_new, vec![g3.id, g1.id, g2.id, g4.id]);
}

#[test]
fn open_work_and_last_activity_checks() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("state")).unwrap();
    let base = OffsetDateTime::now_utc() - Duration::hours(3);
    let mut g = make_group("Work", base);
    let leader = make_agent(g.id, "Leader", base);
    g.leader_agent_id = Some(leader.id);
    db.create_group(&g).unwrap();
    db.create_agent(&leader).unwrap();
    let lease = db
        .issue_lease(Lease {
            id: LeaseId::new(),
            agent_id: leader.id,
            group_id: g.id,
            generation: 0,
            harness: HarnessKind::Codex,
            model: "mock".into(),
            token_hash: "tok".into(),
            thread_ref: None,
            charter_rev: 0,
            bylaws_rev: 0,
            active: true,
            started_at: base,
            ended_at: None,
        })
        .unwrap();

    assert!(!db.group_has_open_work(g.id).unwrap());
    assert_eq!(db.group_last_activity(&g).unwrap(), base);

    let project = db.ensure_project(g.id).unwrap();
    let item = db
        .create_item(Item {
            id: ItemId::new(),
            project_id: project.id,
            group_id: g.id,
            key: String::new(),
            title: "Backlog item".into(),
            summary: String::new(),
            lane: ItemLane::Backlog,
            priority: ItemPriority::P1,
            wave: None,
            external_ref: None,
            repo_root: None,
            base_branch: None,
            checkout_id: None,
            assignee_agent_id: None,
            task_ids: Vec::new(),
            dispatch_id: None,
            verifications: Vec::new(),
            integration: None,
            created_at: base,
            updated_at: base,
        })
        .unwrap();
    assert!(!db.group_has_open_work(g.id).unwrap());

    let mut ready = item.clone();
    ready.lane = ItemLane::Ready;
    db.update_item(&ready).unwrap();
    assert!(db.group_has_open_work(g.id).unwrap());

    ready.lane = ItemLane::Done;
    db.update_item(&ready).unwrap();
    assert!(!db.group_has_open_work(g.id).unwrap());

    let task = Task {
        id: TaskId::new(),
        group_id: g.id,
        kind: TaskKind::Implement,
        assignee_agent_id: leader.id,
        issuer_agent_id: None,
        status: TaskStatus::Open,
        repair_budget: 1,
        repair_count: 0,
        title: "Open task".into(),
        summary: None,
        material_ids: Vec::new(),
        verdict: None,
        item_id: None,
        parent_task_id: None,
        phase: TaskPhase::Queued,
        progress: None,
        status_note: None,
        steps: Vec::new(),
        started_at: None,
        submitted_at: None,
        settled_at: None,
        created_at: base,
        updated_at: base,
    };
    db.create_task(&task).unwrap();
    assert!(db.group_has_open_work(g.id).unwrap());

    let _ = db
        .transition_task(task.id, TaskStatus::Submitted, lease.id, lease.generation)
        .unwrap();
    assert!(db.group_has_open_work(g.id).unwrap());
    for (status, open) in [
        (TaskStatus::Rejected, true),
        (TaskStatus::Repairing, true),
        (TaskStatus::Submitted, true),
        (TaskStatus::Verified, false),
    ] {
        db.transition_task(task.id, status, lease.id, lease.generation)
            .unwrap();
        assert_eq!(db.group_has_open_work(g.id).unwrap(), open, "{status:?}");
    }
    let settled = db
        .transition_task(task.id, TaskStatus::Cancelled, lease.id, lease.generation)
        .unwrap();
    assert_eq!(settled.status, TaskStatus::Cancelled);
    assert!(!db.group_has_open_work(g.id).unwrap());

    let hint_at = base + Duration::minutes(30);
    g.last_hint_at = Some(hint_at);
    assert_eq!(db.group_last_activity(&g).unwrap(), hint_at);

    let turn_end = base + Duration::minutes(45);
    db.create_turn(&Turn {
        id: TurnId::new(),
        group_id: g.id,
        agent_id: leader.id,
        lease_id: lease.id,
        template_id: None,
        harness: HarnessKind::Codex,
        model: "mock".into(),
        state: TurnState::Completed,
        origin: TurnOrigin::Human,
        source_label: None,
        source_ref: None,
        trigger_task_id: None,
        prompt: "hi".into(),
        steers: Vec::new(),
        output: "ok".into(),
        tools: Vec::new(),
        tool_outputs: Vec::new(),
        tool_count: 0,
        stdout_bytes: 0,
        usage: TokenUsage::default(),
        started_at: base + Duration::minutes(40),
        ended_at: Some(turn_end),
        ops_summary: None,
        error: None,
    })
    .unwrap();
    assert_eq!(db.group_last_activity(&g).unwrap(), turn_end);

    let post_at = base + Duration::minutes(60);
    db.append_post(Post {
        id: PostId::new(),
        seq: 0,
        group_id: g.id,
        author_agent_id: None,
        author_label: "Operator".into(),
        origin: PostOrigin::Human,
        system_event: None,
        body: "update".into(),
        mentions: Vec::new(),
        woke_agent_ids: Vec::new(),
        material_ids: Vec::new(),
        created_at: post_at,
    })
    .unwrap();
    assert_eq!(db.group_last_activity(&g).unwrap(), post_at);
}

#[test]
fn feedback_signals_drive_open_work_only_for_sink_group() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("state")).unwrap();
    let base = OffsetDateTime::now_utc();
    let other = make_group("Other", base);
    let sink = make_group("Feedback", base);
    db.create_group(&other).unwrap();
    db.create_group(&sink).unwrap();

    let mut sig = Signal {
        id: SignalId::new(),
        kind: SignalKind::Context,
        status: SignalStatus::Open,
        title: "Missing env note".into(),
        detail: "Needed twice".into(),
        target: Some("skill".into()),
        source_group_id: Some(other.id),
        source_agent_id: None,
        source_lease_id: None,
        source_harness: Some(HarnessKind::Codex),
        source_model: Some("mock".into()),
        source_cwd: None,
        source_repo_root: None,
        resolution: None,
        item_id: None,
        external_ref: None,
        created_at: base,
        updated_at: base,
    };
    db.create_signal(&sig).unwrap();
    assert!(db.has_open_signals().unwrap());
    assert!(!db.group_has_open_work(other.id).unwrap());
    assert!(!db.group_has_open_work(sink.id).unwrap());

    db.save_feedback_config(&FeedbackConfig {
        group_id: Some(sink.id),
    })
    .unwrap();
    assert!(!db.group_has_open_work(other.id).unwrap());
    assert!(db.group_has_open_work(sink.id).unwrap());

    sig.status = SignalStatus::Triaged;
    sig.resolution = Some("Added to skill".into());
    db.update_signal(&sig).unwrap();
    assert!(!db.has_open_signals().unwrap());
    assert!(!db.group_has_open_work(sink.id).unwrap());
}

#[test]
fn v14_to_v15_seeds_charter_and_preserves_legacy_groups_and_leases() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let db = Store::open(&state).unwrap();
    let base = OffsetDateTime::now_utc();
    let g = make_group("Legacy", base);
    db.create_group(&g).unwrap();
    drop(db);

    let conn = rusqlite::Connection::open(&state).unwrap();
    conn.execute("DELETE FROM settings WHERE key = 'charter'", [])
        .unwrap();
    conn.execute_batch("PRAGMA user_version = 14;").unwrap();
    drop(conn);

    let db = Store::open(&state).unwrap();
    let charter = db.get_charter().unwrap();
    assert_eq!(charter.rev, 1);
    assert!(!charter.body.is_empty());
    let loaded = db.get_group(g.id).unwrap().unwrap();
    assert_eq!(loaded.scope, None);
    assert_eq!(loaded.bylaws_rev, 0);
}

#[test]
fn group_labels_inspections_and_activity_since() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("state")).unwrap();
    let base = OffsetDateTime::now_utc() - Duration::hours(6);
    let mut g1 = make_group("ResidentGroup", base);
    g1.labels = normalize_labels(vec!["RESIDENT".into(), "domain:core".into()]).unwrap();
    let mut g2 = make_group("EphemeralGroup", base);
    g2.labels = normalize_labels(vec!["ephemeral".into()]).unwrap();
    let leader = make_agent(g1.id, "Leader", base);
    g1.leader_agent_id = Some(leader.id);
    db.create_group(&g1).unwrap();
    db.create_group(&g2).unwrap();
    db.create_agent(&leader).unwrap();
    let lease = db
        .issue_lease(Lease {
            id: LeaseId::new(),
            agent_id: leader.id,
            group_id: g1.id,
            generation: 0,
            harness: HarnessKind::Codex,
            model: "mock".into(),
            token_hash: "tok".into(),
            thread_ref: None,
            charter_rev: 0,
            bylaws_rev: 0,
            active: true,
            started_at: base,
            ended_at: None,
        })
        .unwrap();

    let found = db.list_groups_by_label("resident").unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, g1.id);
    assert!(db.list_groups_by_label("inspect:auto").unwrap().is_empty());

    assert!(!db.has_activity_since(g1.id, base).unwrap());
    let turn_end = base + Duration::hours(1);
    db.create_turn(&Turn {
        id: TurnId::new(),
        group_id: g1.id,
        agent_id: leader.id,
        lease_id: lease.id,
        template_id: None,
        harness: HarnessKind::Codex,
        model: "mock".into(),
        state: TurnState::Completed,
        origin: TurnOrigin::Human,
        source_label: None,
        source_ref: None,
        trigger_task_id: None,
        prompt: "hi".into(),
        steers: Vec::new(),
        output: "ok".into(),
        tools: Vec::new(),
        tool_outputs: Vec::new(),
        tool_count: 0,
        stdout_bytes: 0,
        usage: TokenUsage::default(),
        started_at: base + Duration::minutes(50),
        ended_at: Some(turn_end),
        ops_summary: None,
        error: None,
    })
    .unwrap();
    assert!(db.has_activity_since(g1.id, base).unwrap());
    assert!(!db.has_activity_since(g1.id, turn_end).unwrap());

    let task_at = base + Duration::hours(2);
    db.create_task(&Task {
        id: TaskId::new(),
        group_id: g1.id,
        kind: TaskKind::Implement,
        assignee_agent_id: leader.id,
        issuer_agent_id: None,
        status: TaskStatus::Open,
        repair_budget: 1,
        repair_count: 0,
        title: "Work".into(),
        summary: None,
        material_ids: Vec::new(),
        verdict: None,
        item_id: None,
        parent_task_id: None,
        phase: TaskPhase::Queued,
        progress: None,
        status_note: None,
        steps: Vec::new(),
        started_at: None,
        submitted_at: None,
        settled_at: None,
        created_at: task_at,
        updated_at: task_at,
    })
    .unwrap();
    assert!(db.has_activity_since(g1.id, turn_end).unwrap());
    assert!(!db.has_activity_since(g1.id, task_at).unwrap());

    let mut ins = GroupInspection {
        id: GroupInspection::new_id(),
        group_id: g1.id,
        trigger: INSPECTION_TRIGGER_PERIODIC.into(),
        status: INSPECTION_STATUS_RUNNING.into(),
        inspector_agent_id: Some(leader.id),
        material_id: None,
        summary: None,
        started_at: base + Duration::hours(3),
        ended_at: None,
    };
    assert!(!db.has_running_inspection(g1.id).unwrap());
    db.create_inspection(&ins).unwrap();
    assert!(db.has_running_inspection(g1.id).unwrap());
    assert_eq!(
        db.find_running_inspection_by_agent(leader.id).unwrap(),
        Some(ins.clone())
    );

    let mid = MaterialId::new();
    ins.status = INSPECTION_STATUS_COMPLETED.into();
    ins.material_id = Some(mid);
    ins.summary = Some("All clear".into());
    ins.ended_at = Some(base + Duration::hours(3) + Duration::minutes(2));
    db.update_inspection(&ins).unwrap();
    assert!(!db.has_running_inspection(g1.id).unwrap());
    assert_eq!(db.latest_inspection(g1.id).unwrap(), Some(ins.clone()));
    assert_eq!(db.list_recent_inspections(10).unwrap(), vec![ins]);
}
