use super::*;
use std::net::SocketAddrV4;

fn sample_item(group_id: GroupId, seq: i64, queued_at: Instant) -> Item {
    Item {
        group_id,
        seq,
        author: "Lead".into(),
        body: format!("msg {seq}"),
        queued_at,
        task: None,
    }
}

fn test_app(dir: &std::path::Path) -> App {
    let mut cfg = config::Config {
        runtime: None,
        dir: dir.to_path_buf(),
        bind: "127.0.0.1:0".parse::<SocketAddrV4>().unwrap(),
        host: "localhost".into(),
        web: None,
        inbox_timeout: Duration::from_secs(300),
    };
    let bridge = bridge::Runtime::new(&mut cfg);
    let upgrade = upgrade::Upgrade::new(&cfg);
    Arc::new(Context {
        config: cfg,
        db: Mutex::new(Store::open(dir.join("state")).unwrap()),
        prompts: Default::default(),
        operations: Default::default(),
        inbox: Default::default(),
        bus: broadcast::channel(64).0,
        bridge,
        browser: Default::default(),
        gui: Default::default(),
        upgrade,
        quota: Default::default(),
    })
}

#[test]
fn overdue_requires_silence_and_preserves_handoff_state() {
    let inbox = Inbox::default();
    let gid = GroupId::new();
    let aid = AgentId::new();
    let threshold = Duration::from_secs(5);
    let old = Instant::now().checked_sub(Duration::from_secs(20)).unwrap();
    let stale_act = Instant::now().checked_sub(Duration::from_secs(8)).unwrap();
    inbox.enqueue(aid, sample_item(gid, 10, old), vec![]);
    inbox.touch(aid);
    assert!(inbox.overdue_candidates(threshold).is_empty());
    inbox.state.lock().unwrap().activity.insert(aid, stale_act);
    let due = inbox.overdue_candidates(threshold);
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].oldest_seq, 10);
    assert!(due[0].silent_secs >= 8);
    assert!(inbox.claim_overdue(aid, 99, threshold).is_none());
    inbox.touch(aid);
    assert!(inbox.claim_overdue(aid, 10, threshold).is_none());
    inbox.state.lock().unwrap().activity.insert(aid, stale_act);
    assert!(inbox.claim_overdue(aid, 10, threshold).is_some());
    assert!(inbox.claim_overdue(aid, 10, threshold).is_none());
    assert!(inbox.overdue_candidates(threshold).is_empty());
    let drained = inbox.drain_all().remove(&aid).unwrap();
    assert!(drained.reminded);
    inbox.restore_items(aid, drained.items, drained.reminded);
    assert!(inbox.overdue_candidates(threshold).is_empty());
}

#[tokio::test]
async fn tick_flushes_idle_queue_even_when_reminded() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let now = "2026-01-01T00:00:00Z";
    let gid = GroupId::new();
    let group: Group = serde_json::from_value(json!({
        "id": gid, "title": "Inbox", "status": "active",
        "created_at": now, "updated_at": now
    }))
    .unwrap();
    let agent: Agent = serde_json::from_value(json!({
        "id": AgentId::new(), "group_id": gid, "name": "Worker",
        "tags": [SYSTEM_WORKER], "harness": "codex", "tier": "standard",
        "model": "test", "effort": "medium", "turn_state": "completed",
        "created_at": now
    }))
    .unwrap();
    let lease: Lease = serde_json::from_value(json!({
        "id": LeaseId::new(), "agent_id": agent.id, "group_id": gid,
        "generation": 1, "harness": "codex", "model": "test",
        "token_hash": "digest", "thread_ref": null, "active": true,
        "started_at": now, "ended_at": null
    }))
    .unwrap();
    {
        let mut db = app.db.lock().await;
        db.create_group(&group).unwrap();
        db.create_agent(&agent).unwrap();
        db.issue_lease(lease).unwrap();
    }
    app.inbox
        .restore_items(agent.id, vec![sample_item(gid, 11, Instant::now())], true);
    tick(&app).await;
    assert!(!app.inbox.has_items(agent.id));
    let posts = app.db.lock().await.list_posts(gid, 0).unwrap();
    assert!(posts.is_empty());
}

fn sample_group(labels: Vec<&str>) -> Group {
    let now = Clock::now_utc();
    Group {
        id: GroupId::new(),
        title: "Ops".into(),
        parent_group_id: None,
        goal: None,
        scope: None,
        bylaws_rev: 0,
        labels: labels.into_iter().map(String::from).collect(),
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

fn snapshot_with_pct(status: &str, pct: f64) -> QuotaSnapshot {
    QuotaSnapshot {
        providers: vec![QuotaProvider {
            id: "codex".into(),
            label: "Codex".into(),
            status: status.into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
            buckets: vec![QuotaBucket {
                id: "primary".into(),
                label: "5h".into(),
                window: "5h".into(),
                remaining_pct: pct,
                used_pct: 100.0 - pct,
                reset_at: None,
                detail: None,
            }],
            ..Default::default()
        }],
        refreshed_at: Some("2026-01-01T00:00:00Z".into()),
        refreshing: false,
    }
}

#[test]
fn eligibility_gate_enforces_all_zero_token_conditions() {
    let now = Clock::now_utc();
    let interval = time::Duration::seconds(14_400);
    let sec = GroupId::new();
    let resident = sample_group(vec!["resident"]);
    let auto = sample_group(vec!["inspect:auto"]);
    let plain = sample_group(vec!["ephemeral"]);
    fn make<'a>(
        group: &'a Group,
        sec: GroupId,
        now: Clock,
        interval: time::Duration,
    ) -> inspect::EligibilityInput<'a> {
        inspect::EligibilityInput {
            group,
            secretary_group_id: Some(sec),
            draining: false,
            has_running: false,
            latest_started_at: Some(now - time::Duration::seconds(14_401)),
            has_activity: true,
            quota_healthy: true,
            now,
            interval,
        }
    }
    assert!(inspect::eligible_for_inspection(&make(
        &resident, sec, now, interval
    )));
    assert!(inspect::eligible_for_inspection(&make(
        &auto, sec, now, interval
    )));
    assert!(!inspect::eligible_for_inspection(&make(
        &plain, sec, now, interval
    )));
    let mut draining = make(&resident, sec, now, interval);
    draining.draining = true;
    assert!(!inspect::eligible_for_inspection(&draining));
    let mut running = make(&resident, sec, now, interval);
    running.has_running = true;
    assert!(!inspect::eligible_for_inspection(&running));
    let mut idle = make(&resident, sec, now, interval);
    idle.has_activity = false;
    assert!(!inspect::eligible_for_inspection(&idle));
    let mut recent = make(&resident, sec, now, interval);
    recent.latest_started_at = Some(now - time::Duration::seconds(100));
    assert!(!inspect::eligible_for_inspection(&recent));
    let mut low_quota = make(&resident, sec, now, interval);
    low_quota.quota_healthy = inspect::quota_healthy(&snapshot_with_pct("ok", 24.9));
    assert!(!inspect::eligible_for_inspection(&low_quota));
    let mut sec_self = make(&resident, sec, now, interval);
    sec_self.secretary_group_id = Some(resident.id);
    assert!(!inspect::eligible_for_inspection(&sec_self));
    assert!(inspect::quota_healthy(&QuotaSnapshot::default()));
    assert!(inspect::quota_healthy(&snapshot_with_pct("ok", 25.0)));
    assert!(!inspect::quota_healthy(&snapshot_with_pct("stale", 10.0)));
    assert!(inspect::quota_healthy(&snapshot_with_pct("error", 5.0)));
}

#[tokio::test]
async fn inspect_on_agent_idle_records_material_and_retires_inspector() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let now = Clock::now_utc();
    let sec = sample_group(vec![]);
    let target = sample_group(vec!["resident"]);
    let inspector = Agent {
        id: AgentId::new(),
        group_id: sec.id,
        template_id: None,
        provider_id: None,
        name: "inspect-deadbeef".into(),
        tags: vec![SYSTEM_WORKER.into(), "inspector".into()],
        harness: HarnessKind::Pi,
        tier: Tier::Light,
        model: "test".into(),
        effort: Effort::Low,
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
    let lid = LeaseId::new();
    let lease = Lease {
        id: lid,
        agent_id: inspector.id,
        group_id: sec.id,
        generation: 1,
        harness: HarnessKind::Pi,
        model: "test".into(),
        token_hash: "h".into(),
        thread_ref: None,
        charter_rev: 1,
        bylaws_rev: 0,
        active: true,
        started_at: now,
        ended_at: None,
    };
    let turn = Turn {
        id: TurnId::new(),
        group_id: sec.id,
        agent_id: inspector.id,
        lease_id: lid,
        template_id: None,
        harness: HarnessKind::Pi,
        model: "test".into(),
        state: TurnState::Completed,
        origin: TurnOrigin::System,
        source_label: None,
        source_ref: None,
        prompt: "inspect".into(),
        steers: vec![],
        output: "## Findings\n- Missing error code on timeout path".into(),
        tools: vec![],

        tool_count: 0,
        usage: TokenUsage::default(),
        started_at: now,
        ended_at: Some(now),
        ops_summary: None,
        error: None,
    };
    let insp = GroupInspection {
        id: GroupInspection::new_id(),
        group_id: target.id,
        trigger: INSPECTION_TRIGGER_MANUAL.into(),
        status: INSPECTION_STATUS_RUNNING.into(),
        inspector_agent_id: Some(inspector.id),
        material_id: None,
        summary: None,
        started_at: now,
        ended_at: None,
    };
    {
        let mut db = app.db.lock().await;
        db.create_group(&sec).unwrap();
        db.create_group(&target).unwrap();
        db.create_agent(&inspector).unwrap();
        db.issue_lease(lease).unwrap();
        db.create_turn(&turn).unwrap();
        db.create_inspection(&insp).unwrap();
    }
    inspect::on_agent_idle(&app, inspector.id).await;
    let db = app.db.lock().await;
    let updated = db.get_inspection(&insp.id).unwrap().unwrap();
    assert_eq!(updated.status, INSPECTION_STATUS_COMPLETED);
    assert!(updated.material_id.is_some());
    assert!(updated.ended_at.is_some());
    assert!(updated.summary.unwrap().contains("Missing error code"));
    let mat = db
        .get_material(updated.material_id.unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(mat.group_id, sec.id);
    assert_eq!(mat.name, "blindspot-inspection");
    assert_eq!(mat.kind, MaterialKind::Report);
    let retired = db.get_agent(inspector.id).unwrap().unwrap();
    assert!(retired.is_retired());
}

#[test]
fn inspection_summary_skips_conversational_preamble() {
    let output = "I'll inspect the target group's telemetry and alert setup...\n\n# Blindspot Audit\n- Alert rule lacks dedup";
    let summary = inspect::extract_summary(output, 160);
    assert_eq!(summary, "Alert rule lacks dedup");
    assert!(!summary.starts_with("I'll "));
}

#[test]
fn inspection_summary_uses_first_finding_without_heading() {
    let output = "Let me review the report.\n\nThe alert is stale and unowned.";
    assert_eq!(
        inspect::extract_summary(output, 160),
        "The alert is stale and unowned."
    );
}

#[test]
fn enqueue_deduplicates_matching_group_seq() {
    let inbox = Inbox::default();
    let gid = GroupId::new();
    let aid = AgentId::new();
    let now = Instant::now();
    inbox.enqueue(aid, sample_item(gid, 5, now), vec![]);
    inbox.enqueue(aid, sample_item(gid, 5, now), vec![]);
    inbox.enqueue(aid, sample_item(gid, 6, now), vec![]);
    let (items, _) = inbox.take(aid).unwrap();
    let seqs: Vec<i64> = items.iter().map(|e| e.item.seq).collect();
    assert_eq!(seqs, vec![5, 6]);
}

#[test]
fn coalesce_delay_bounds_quiet_gap_and_caps_starvation() {
    let start = Instant::now();
    let win = Duration::from_millis(2500);
    assert_eq!(
        coalesce::delay(start, start, start, win),
        Some(Duration::from_millis(2500))
    );
    let mid = start + Duration::from_millis(1200);
    assert_eq!(
        coalesce::delay(start, mid, start + Duration::from_millis(2500), win),
        Some(Duration::from_millis(1200))
    );
    let late = start + Duration::from_millis(4000);
    assert_eq!(
        coalesce::delay(start, late, start + Duration::from_millis(4000), win),
        Some(Duration::from_millis(1000))
    );
    assert_eq!(
        coalesce::delay(start, late, start + Duration::from_millis(5000), win),
        None
    );
    assert_eq!(coalesce::delay(start, start, start, Duration::ZERO), None);
}

fn seed_seat(db: &mut Store, gid: GroupId, name: &str, tags: Vec<&str>) -> Agent {
    let now = Clock::now_utc();
    let agent = Agent {
        id: AgentId::new(),
        group_id: gid,
        template_id: None,
        provider_id: None,
        name: name.into(),
        tags: tags.into_iter().map(String::from).collect(),
        harness: HarnessKind::Codex,
        tier: Tier::Standard,
        model: "test".into(),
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
    let lease = Lease {
        id: LeaseId::new(),
        agent_id: agent.id,
        group_id: gid,
        generation: 1,
        harness: HarnessKind::Codex,
        model: "test".into(),
        token_hash: "h".into(),
        thread_ref: None,
        charter_rev: 1,
        bylaws_rev: 0,
        active: true,
        started_at: now,
        ended_at: None,
    };
    db.create_agent(&agent).unwrap();
    db.issue_lease(lease).unwrap();
    db.get_agent(agent.id).unwrap().unwrap()
}

fn append_origin_post(db: &mut Store, gid: GroupId, origin: PostOrigin, author: &str) -> Post {
    db.append_post(Post {
        id: PostId::new(),
        seq: 0,
        group_id: gid,
        author_agent_id: None,
        author_label: author.into(),
        origin,
        system_event: None,
        body: format!("{author} ping"),
        mentions: vec![],
        woke_agent_ids: vec![],
        material_ids: vec![],
        created_at: Clock::now_utc(),
    })
    .unwrap()
}

#[tokio::test]
async fn non_leaf_debounces_agent_wakes_and_flushes_human_or_leaf_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let group = sample_group(vec![]);
    let (leader, deputy, worker, agent_post, human_post) = {
        let mut db = app.db.lock().await;
        db.create_group(&group).unwrap();
        let leader = seed_seat(&mut db, group.id, "Leader", vec![SYSTEM_LEADER]);
        let deputy = seed_seat(
            &mut db,
            group.id,
            "Deputy",
            vec![SYSTEM_WORKER, "secretary:deputy"],
        );
        let worker = seed_seat(&mut db, group.id, "Worker", vec![SYSTEM_WORKER]);
        let ap = append_origin_post(&mut db, group.id, PostOrigin::Agent, "Worker");
        let hp = append_origin_post(&mut db, group.id, PostOrigin::Human, HUMAN_HANDLE);
        (leader, deputy, worker, ap, hp)
    };
    let win = Duration::from_millis(90);
    app.inbox.enqueue(
        leader.id,
        sample_item(group.id, agent_post.seq, Instant::now()),
        vec![],
    );
    flush_window(&app, leader.id, win).await;
    assert!(app.inbox.has_items(leader.id));
    assert!(app.inbox.arm_timer(leader.id).is_none());

    app.inbox.enqueue(
        deputy.id,
        sample_item(group.id, agent_post.seq, Instant::now()),
        vec![],
    );
    flush_window(&app, deputy.id, win).await;
    assert!(app.inbox.has_items(deputy.id));

    app.inbox.enqueue(
        leader.id,
        sample_item(group.id, human_post.seq, Instant::now()),
        vec![],
    );
    flush_window(&app, leader.id, win).await;
    assert!(!app.inbox.has_items(leader.id));

    app.inbox.enqueue(
        worker.id,
        sample_item(group.id, agent_post.seq, Instant::now()),
        vec![],
    );
    flush_window(&app, worker.id, win).await;
    assert!(!app.inbox.has_items(worker.id));

    tokio::time::sleep(Duration::from_millis(140)).await;
    assert!(!app.inbox.has_items(deputy.id));
}
