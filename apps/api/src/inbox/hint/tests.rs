use super::*;
use crate::bridge::log::tests::test_app;

fn fixture(now: time::OffsetDateTime) -> (HintConfig, Group, Agent) {
    let gid = GroupId::new();
    let aid = AgentId::new();
    let cfg = HintConfig::default();
    let group = Group {
        id: gid,
        parent_group_id: None,
        title: "Test".into(),
        goal: None,
        scope: None,
        bylaws_rev: 0,
        labels: Vec::new(),
        leader_agent_id: Some(aid),
        status: GroupStatus::Active,
        sort_order: None,
        hint_muted: false,
        hint_snoozed_until: None,
        hint_until_human: false,
        hint_interval_mins: None,
        hint_consecutive: 0,
        last_hint_at: None,
        retired_at: None,
        retire_reason: None,
        created_at: now - time::Duration::hours(2),
        updated_at: now - time::Duration::hours(2),
    };
    let leader = Agent {
        id: aid,
        group_id: gid,
        template_id: None,
        provider_id: None,
        name: "Leader".into(),
        tags: vec![SYSTEM_LEADER.into()],
        harness: HarnessKind::Codex,
        tier: Tier::Heavy,
        model: "gpt".into(),
        effort: Effort::Medium,
        context: None,
        cwd: None,
        repo_root: None,
        base_branch: None,
        worktree_path: None,
        branch: None,
        active_lease: Some(LeaseId::new()),
        turn_state: TurnState::Completed,
        created_at: now - time::Duration::hours(2),
        retired_at: None,
        retire_reason: None,
    };
    (cfg, group, leader)
}

fn seed_world(now: time::OffsetDateTime) -> (tempfile::TempDir, App, Group, Agent) {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let (_, group, mut leader) = fixture(now);
    leader.active_lease = None;
    let mut db = app.db.blocking_lock();
    db.create_group(&group).unwrap();
    db.create_agent(&leader).unwrap();
    let lease = Lease {
        id: LeaseId::new(),
        agent_id: leader.id,
        group_id: group.id,
        generation: 1,
        harness: HarnessKind::Codex,
        model: "gpt".into(),
        token_hash: "hash".into(),
        thread_ref: None,
        charter_rev: 1,
        bylaws_rev: 0,
        active: true,
        started_at: now - time::Duration::hours(2),
        ended_at: None,
    };
    db.issue_lease(lease).unwrap();
    let leader = db.get_agent(leader.id).unwrap().unwrap();
    drop(db);
    (dir, app, group, leader)
}

fn seed_task(
    db: &Store,
    gid: GroupId,
    assignee: AgentId,
    kind: TaskKind,
    phase: TaskPhase,
    now: time::OffsetDateTime,
) -> Task {
    let task = Task {
        id: TaskId::new(),
        group_id: gid,
        kind,
        assignee_agent_id: assignee,
        issuer_agent_id: None,
        status: TaskStatus::Open,
        repair_budget: 1,
        repair_count: 0,
        title: "Work".into(),
        summary: Some("details".into()),
        material_ids: Vec::new(),
        verdict: None,
        item_id: None,
        parent_task_id: None,
        phase,
        progress: None,
        status_note: None,
        steps: Vec::new(),
        started_at: None,
        submitted_at: None,
        settled_at: None,
        created_at: now - time::Duration::hours(1),
        updated_at: now - time::Duration::hours(1),
    };
    db.create_task(&task).unwrap();
    task
}

fn seed_dispatch(
    db: &Store,
    issuer: GroupId,
    target: GroupId,
    status: DispatchStatus,
    completed_at: Option<time::OffsetDateTime>,
    now: time::OffsetDateTime,
) {
    let dispatch = Dispatch {
        id: DispatchId::new(),
        target_group_id: target,
        summary: "Sync".into(),
        body: "Check".into(),
        source_ingress_id: None,
        material_ids: Vec::new(),
        trigger: DispatchTrigger::Immediate,
        deliver_after: None,
        auto_deliver: true,
        wake_target: true,
        status,
        note: None,
        delivered_post_id: None,
        created_at: now - time::Duration::hours(1),
        updated_at: now - time::Duration::hours(1),
        issuer_group_id: Some(issuer),
        issuer_agent_id: None,
        delivered_at: None,
        completed_at,
        preauthorized_reply: false,
        reply_agent_id: None,
        direct_readonly: false,
        readonly_template: None,
        direct_agent_id: None,
        direct_task_id: None,
    };
    db.create_dispatch(&dispatch).unwrap();
}

#[test]
fn eligibility_respects_kill_switch_silencers_open_work_and_cap() {
    let now = Clock::now_utc();
    let old = now - time::Duration::minutes(35);
    let (mut cfg, mut group, mut leader) = fixture(now);

    assert!(group_eligible(&cfg, &group, &leader, true, old, now, None));

    cfg.enabled = false;
    assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
    cfg.enabled = true;

    assert!(!group_eligible(
        &cfg, &group, &leader, false, old, now, None
    ));
    cfg.condition = HintCondition::Always;
    assert!(group_eligible(&cfg, &group, &leader, false, old, now, None));
    cfg.condition = HintCondition::OpenWork;

    group.hint_muted = true;
    assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
    group.hint_muted = false;

    group.hint_until_human = true;
    assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
    group.hint_until_human = false;

    group.hint_snoozed_until = Some(now + time::Duration::minutes(5));
    assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
    group.hint_snoozed_until = Some(now - time::Duration::minutes(1));
    assert!(group_eligible(&cfg, &group, &leader, true, old, now, None));

    group.hint_consecutive = cfg.max_consecutive;
    assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
    group.hint_consecutive = 0;

    leader.turn_state = TurnState::Streaming;
    assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
    leader.turn_state = TurnState::Completed;

    let recent = now - time::Duration::minutes(20);
    assert!(!group_eligible(
        &cfg, &group, &leader, true, recent, now, None
    ));
    group.hint_interval_mins = Some(5);
    assert_eq!(
        effective_interval(&cfg, &group, None),
        time::Duration::minutes(15)
    );
    assert!(group_eligible(
        &cfg, &group, &leader, true, recent, now, None
    ));
    group.last_hint_at = Some(now - time::Duration::minutes(10));
    assert!(!group_eligible(
        &cfg, &group, &leader, true, recent, now, None
    ));
    group.last_hint_at = Some(now - time::Duration::minutes(16));
    assert!(group_eligible(
        &cfg, &group, &leader, true, recent, now, None
    ));

    let msg = hint_message(&cfg, &group);
    assert!(msg.contains("cadence: 15m"));
    assert!(msg.contains("workshop group hint cadence <15m|30m|1h|2h|6h|24h|off|until-human>"));

    group.retired_at = Some(now);
    assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
}

#[test]
fn suppresses_with_active_timer_and_emits_for_unblocked_local_task() {
    let now = Clock::now_utc();
    let cfg = HintConfig::default();
    let (_dir, app, group, leader) = seed_world(now);
    let db = app.db.blocking_lock();
    seed_task(
        &db,
        group.id,
        leader.id,
        TaskKind::Implement,
        TaskPhase::Queued,
        now,
    );
    assert_eq!(
        check_group(&app, &db, &cfg, &group, now, None),
        Some((group.id, leader.id))
    );
    let timer = Timer {
        id: TimerId::new(),
        group_id: group.id,
        target_agent_id: leader.id,
        created_by_agent_id: Some(leader.id),
        kind: TimerKind::OneShot,
        prompt: "poll".into(),
        interval_secs: None,
        next_fire_at: now + time::Duration::minutes(5),
        max_runs: 1,
        run_count: 0,
        quota_deferred_count: 0,
        active_hours: None,
        status: TimerStatus::Active,
        last_fired_at: None,
        last_deferred_at: None,
        last_defer_reason: None,
        created_at: now,
        updated_at: now,
    };
    db.create_timer(&timer).unwrap();
    assert_eq!(suppression_reason(&db, group.id), Some("active_timer"));
    assert_eq!(check_group(&app, &db, &cfg, &group, now, None), None);
}

#[test]
fn suppresses_when_waiting_on_dispatch_or_active_watcher() {
    let now = Clock::now_utc();
    let cfg = HintConfig::default();
    let (_dir, app, group, leader) = seed_world(now);
    let db = app.db.blocking_lock();
    seed_task(
        &db,
        group.id,
        leader.id,
        TaskKind::Implement,
        TaskPhase::Queued,
        now,
    );
    let other = GroupId::new();
    let mut other_group = group.clone();
    other_group.id = other;
    other_group.leader_agent_id = None;
    db.create_group(&other_group).unwrap();

    seed_dispatch(&db, group.id, other, DispatchStatus::Delivered, None, now);
    assert_eq!(
        suppression_reason(&db, group.id),
        Some("waiting_on_dispatch")
    );
    assert_eq!(check_group(&app, &db, &cfg, &group, now, None), None);

    let (_dir2, app2, group2, leader2) = seed_world(now);
    let db2 = app2.db.blocking_lock();
    seed_task(
        &db2,
        group2.id,
        leader2.id,
        TaskKind::Implement,
        TaskPhase::Queued,
        now,
    );
    let watcher = Agent {
        id: AgentId::new(),
        group_id: group2.id,
        template_id: None,
        provider_id: None,
        name: "Watcher".into(),
        tags: vec![SYSTEM_WORKER.into(), "watch-pr".into()],
        harness: HarnessKind::Codex,
        tier: Tier::Light,
        model: "gpt".into(),
        effort: Effort::Low,
        context: None,
        cwd: None,
        repo_root: None,
        base_branch: None,
        worktree_path: None,
        branch: None,
        active_lease: None,
        turn_state: TurnState::Completed,
        created_at: now - time::Duration::hours(1),
        retired_at: None,
        retire_reason: None,
    };
    db2.create_agent(&watcher).unwrap();
    assert_eq!(suppression_reason(&db2, group2.id), Some("active_watcher"));
    assert_eq!(check_group(&app2, &db2, &cfg, &group2, now, None), None);

    let mut retired = watcher;
    retired.retired_at = Some(now);
    db2.update_agent(&retired).unwrap();
    assert_eq!(suppression_reason(&db2, group2.id), None);
    assert_eq!(
        check_group(&app2, &db2, &cfg, &group2, now, None),
        Some((group2.id, leader2.id))
    );
}

#[test]
fn suppresses_when_only_review_backlog_or_blocked_tasks_exist() {
    let now = Clock::now_utc();
    let cfg = HintConfig::default();
    let (_dir, app, group, leader) = seed_world(now);
    let mut db = app.db.blocking_lock();
    let task = seed_task(
        &db,
        group.id,
        leader.id,
        TaskKind::Implement,
        TaskPhase::Working,
        now,
    );
    let lease_id = leader.active_lease.unwrap();
    db.transition_task(task.id, TaskStatus::Submitted, lease_id, 1)
        .unwrap();
    assert_eq!(
        suppression_reason(&db, group.id),
        Some("review_backlog_only")
    );
    assert_eq!(check_group(&app, &db, &cfg, &group, now, None), None);

    let (_dir2, app2, group2, leader2) = seed_world(now);
    let db2 = app2.db.blocking_lock();
    seed_task(
        &db2,
        group2.id,
        leader2.id,
        TaskKind::Implement,
        TaskPhase::Blocked,
        now,
    );
    assert_eq!(
        suppression_reason(&db2, group2.id),
        Some("no_unblocked_local_work")
    );
    assert_eq!(check_group(&app2, &db2, &cfg, &group2, now, None), None);
}
