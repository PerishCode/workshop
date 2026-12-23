use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::{Status, *};
use workshop_store::*;

#[test]
fn ready() {
    assert_eq!(workshop_store::health(), Status::Ready);
}

fn seed_group(db: &Store, title: &str, now: OffsetDateTime) -> Group {
    let g = Group {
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
    db.create_group(&g).unwrap();
    g
}

fn seed_agent(db: &Store, g: GroupId, name: &str, tags: Vec<&str>, now: OffsetDateTime) -> Agent {
    let a = Agent {
        id: AgentId::new(),
        group_id: g,
        template_id: None,
        provider_id: None,
        name: name.into(),
        tags: tags.into_iter().map(str::to_string).collect(),
        harness: HarnessKind::Codex,
        tier: Tier::Standard,
        model: "gpt-6.3-astra".into(),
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
    db.create_agent(&a).unwrap();
    a
}

fn seed_turn(
    db: &mut Store,
    a: &Agent,
    start: OffsetDateTime,
    end: OffsetDateTime,
    ops: Option<TurnOpsSummary>,
) -> LeaseId {
    let lease = db
        .issue_lease(Lease {
            id: LeaseId::new(),
            agent_id: a.id,
            group_id: a.group_id,
            generation: 1,
            harness: a.harness,
            model: a.model.clone(),
            token_hash: LeaseId::new().to_string(),
            thread_ref: None,
            charter_rev: 0,
            bylaws_rev: 0,
            active: false,
            started_at: start,
            ended_at: Some(end),
        })
        .unwrap();
    db.create_turn(&Turn {
        id: TurnId::new(),
        group_id: a.group_id,
        agent_id: a.id,
        lease_id: lease.id,
        template_id: None,
        harness: a.harness,
        model: a.model.clone(),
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
        usage: TokenUsage {
            input: 100,
            output: 10,
            total: 110,
            ..Default::default()
        },
        started_at: start,
        ended_at: Some(end),
        ops_summary: ops,
        error: None,
    })
    .unwrap();
    lease.id
}

fn push_tool(
    dir: &tempfile::TempDir,
    gid: GroupId,
    lid: LeaseId,
    at: OffsetDateTime,
    tool: &str,
    detail: &str,
) {
    let conn = rusqlite::Connection::open(dir.path().join("state")).unwrap();
    let stamp = serde_json::to_string(&at.format(&Rfc3339).unwrap()).unwrap();
    let payload = serde_json::to_string(&EventPayload::ToolActivity {
        lease_id: lid,
        tool: tool.into(),
        detail: detail.into(),
    })
    .unwrap();
    conn.execute(
        "INSERT INTO events(group_id,at,payload) VALUES (?,?,?)",
        rusqlite::params![gid.to_string(), stamp, payload],
    )
    .unwrap();
}

#[test]
fn four_roles_deputy_alerts_scratch_edits_and_short_windows() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();
    let sec = seed_group(&db, "Secretary", now);
    let team = seed_group(&db, "Team", now);
    db.save_secretary_config(&SecretaryConfig {
        group_id: Some(sec.id),
        ..Default::default()
    })
    .unwrap();
    let chief = seed_agent(&db, sec.id, "Chief", vec![SYSTEM_LEADER], now);
    let deputy = seed_agent(
        &db,
        sec.id,
        "Deputy",
        vec![SYSTEM_WORKER, "secretary:deputy"],
        now,
    );
    let leader = seed_agent(&db, team.id, "Leader", vec![SYSTEM_LEADER], now);
    let worker = seed_agent(&db, team.id, "Worker", vec![SYSTEM_WORKER], now);
    let t1 = now - Duration::minutes(30);
    let t2 = now - Duration::hours(3);
    let t3 = now - Duration::hours(12);
    let cl = seed_turn(&mut db, &chief, t1, t1 + Duration::seconds(20), None);
    push_tool(
        &dir,
        sec.id,
        cl,
        t1 + Duration::seconds(1),
        "write_file",
        "/tmp/notes.md",
    );
    push_tool(
        &dir,
        sec.id,
        cl,
        t1 + Duration::seconds(2),
        "edit_file",
        "/var/folders/x/a.rs",
    );
    push_tool(
        &dir,
        sec.id,
        cl,
        t1 + Duration::seconds(3),
        "write_file",
        "/repo/scratch/d.md",
    );
    push_tool(
        &dir,
        sec.id,
        cl,
        t1 + Duration::seconds(4),
        "write_file",
        "/u/brain/p/out.md",
    );
    push_tool(
        &dir,
        sec.id,
        cl,
        t1 + Duration::seconds(5),
        "edit_file",
        "/u/.local/state/workshop/x.rs",
    );
    let over = Some(TurnOpsSummary {
        total_ops: 7,
        edit_ops: 2,
        streaks: vec![TurnStreak {
            category: "read".into(),
            ops: 5,
            serial_waves: 1,
            duration_ms: 1000,
        }],
    });
    seed_turn(&mut db, &deputy, t1, t1 + Duration::seconds(20), over);
    let ll = seed_turn(&mut db, &leader, t2, t2 + Duration::seconds(20), None);
    push_tool(
        &dir,
        team.id,
        ll,
        t2 + Duration::seconds(1),
        "edit_file",
        "/worktrees/a/src/lib.rs",
    );
    seed_turn(
        &mut db,
        &worker,
        t3,
        t3 + Duration::seconds(20),
        Some(TurnOpsSummary::default()),
    );

    let all = db.dashboard(None).unwrap();
    let roles: Vec<(&str, &str)> = all
        .usage
        .by_role
        .iter()
        .map(|b| (b.key.as_str(), b.label.as_str()))
        .collect();
    assert_eq!(
        roles,
        [
            ("chief", "Chief"),
            ("deputy", "Deputy"),
            ("leader", "Leader"),
            ("worker", "Worker"),
        ]
    );
    assert_eq!(all.leader_tool_streak_alerts.over_budget_turns, 1);
    assert_eq!(all.leader_tool_streak_alerts.recent[0].agent_id, deputy.id);
    assert_eq!(all.efficiency.leader_direct_edits, 3);
    assert_eq!(all.efficiency.total_edits, 3);

    assert_eq!(DashboardWindow::parse("1h"), Some(DashboardWindow::Hours1));
    assert_eq!(DashboardWindow::parse("6h"), Some(DashboardWindow::Hours6));
    let h1 = db
        .dashboard_in_window(None, DashboardWindow::Hours1)
        .unwrap();
    assert_eq!((h1.window.as_str(), h1.usage.turns), ("1h", 2));
    let h6 = db
        .dashboard_in_window(None, DashboardWindow::Hours6)
        .unwrap();
    assert_eq!((h6.window.as_str(), h6.usage.turns), ("6h", 3));
}

#[test]
fn tier_alerts_flag_forbidden_leaf_models() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();
    let g = seed_group(&db, "Policy", now);
    let mut fg = seed_group(&db, "Frontier", now);
    fg.labels.push("research:frontier".into());
    db.update_group(&fg).unwrap();
    let add = |gid, name, tags: Vec<&str>, model: &str| {
        let mut a = seed_agent(&db, gid, name, tags, now);
        a.model = model.into();
        db.update_agent(&a).unwrap();
        a
    };
    add(g.id, "Leader", vec![SYSTEM_LEADER], "gemini-4-neon-high");
    add(
        g.id,
        "Deputy",
        vec![SYSTEM_WORKER, "secretary:deputy"],
        "gemini-4-neon-high",
    );
    let bad_neon = add(g.id, "BadNeon", vec![SYSTEM_WORKER], "gemini-4-neon-high");
    let bad_carbon = add(
        g.id,
        "BadCarbon",
        vec![SYSTEM_WORKER],
        "gemini-4-carbon-high",
    );
    add(g.id, "OkStd", vec![SYSTEM_WORKER], "gemini-helium-high");
    add(g.id, "OkLight", vec![SYSTEM_WORKER], "gpt-6.2-sol");
    add(
        fg.id,
        "OkFrontier",
        vec![SYSTEM_WORKER],
        "gemini-4-carbon-high",
    );
    let dash = db.dashboard(None).unwrap();
    let alerts: Vec<(Option<AgentId>, &str)> = dash
        .tier_overprovisioning_alerts
        .iter()
        .map(|a| (a.agent_id, a.kind.as_str()))
        .collect();
    assert_eq!(
        alerts,
        [
            (Some(bad_neon.id), "leaf_non_leaf_model"),
            (Some(bad_carbon.id), "leaf_carbon_high"),
        ]
    );
}

fn seed_post(db: &mut Store, gid: GroupId, aid: AgentId, body: &str, at: OffsetDateTime) -> Post {
    db.append_post(Post {
        id: PostId::new(),
        seq: 0,
        group_id: gid,
        author_agent_id: Some(aid),
        author_label: "Leader".into(),
        origin: PostOrigin::Agent,
        system_event: None,
        body: body.into(),
        mentions: Vec::new(),
        woke_agent_ids: Vec::new(),
        material_ids: Vec::new(),
        created_at: at,
    })
    .unwrap()
}

fn seed_pending(db: &Store, gid: GroupId, aid: AgentId, now: OffsetDateTime) {
    db.create_interaction(&Interaction {
        id: InteractionId::new(),
        source_group_id: gid,
        consumer_group_id: None,
        source_agent_id: Some(aid),
        task_id: None,
        dispatch_id: None,
        material_id: None,
        target: InteractionTarget::Secretary,
        holder_group_id: None,
        route: InteractionRoute::Escalate,
        priority: InteractionPriority::Normal,
        title: "Wait".into(),
        facts: Vec::new(),
        schema: serde_json::json!({"type": "object"}),
        ttl_secs: 600,
        expires_at: now + Duration::seconds(600),
        on_timeout: TimeoutPolicy::Hold,
        action: None,
        status: InteractionStatus::Pending,
        discuss: false,
        redacted_payload: None,
        secret_digests: Default::default(),
        secret_burned: false,
        note: None,
        resolved_by: None,
        created_at: now,
        updated_at: now,
        resolved_at: None,
    })
    .unwrap();
}

#[test]
fn detects_silent_stalls_and_unescalated_blockers() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();
    let old = now - Duration::minutes(75);
    let make = |db: &Store, title, labels: Vec<&str>, at| {
        let mut g = seed_group(db, title, at);
        g.labels = labels.into_iter().map(str::to_string).collect();
        let a = seed_agent(db, g.id, "Leader", vec![SYSTEM_LEADER], at);
        g.leader_agent_id = Some(a.id);
        db.update_group(&g).unwrap();
        (g, a)
    };
    let (sec, sa) = make(&db, "Secretary", vec!["resident"], old);
    db.save_secretary_config(&SecretaryConfig {
        group_id: Some(sec.id),
        ..Default::default()
    })
    .unwrap();
    seed_post(&mut db, sec.id, sa.id, "BLOCKED", now);
    let (res, ra) = make(&db, "Resident", vec!["resident"], old);
    seed_post(&mut db, res.id, ra.id, "BLOCKED", now);
    let (open_g, oa) = make(&db, "OpenWork", vec![], old);
    db.create_task(&Task {
        id: TaskId::new(),
        group_id: open_g.id,
        kind: TaskKind::Implement,
        assignee_agent_id: oa.id,
        issuer_agent_id: None,
        status: TaskStatus::Open,
        repair_budget: 1,
        repair_count: 0,
        title: "t".into(),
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
        created_at: old,
        updated_at: old,
    })
    .unwrap();
    let (busy_g, mut ba) = make(&db, "Streaming", vec![], old);
    ba.turn_state = TurnState::Streaming;
    db.update_agent(&ba).unwrap();
    let (wait_g, wa) = make(&db, "Pending", vec![], old);
    seed_pending(&db, wait_g.id, wa.id, now);
    seed_post(&mut db, wait_g.id, wa.id, "BLOCKED", now);
    let (clean_g, ca) = make(&db, "Unblocked", vec![], now - Duration::minutes(10));
    seed_post(&mut db, clean_g.id, ca.id, "unblocked and moving", now);
    let (stale, _) = make(&db, "Silent", vec![], old);
    let (blk, ba2) = make(&db, "Blocker", vec![], now);
    let long = format!("阻塞: {}", "x".repeat(200));
    let bp = seed_post(&mut db, blk.id, ba2.id, &long, now);
    let (cn, cna) = make(&db, "FailedCn", vec![], now);
    seed_post(&mut db, cn.id, cna.id, "验证未通过", now);
    let (cleared, cla) = make(&db, "Cleared", vec![], now);
    seed_post(&mut db, cleared.id, cla.id, "BLOCKED earlier", now);
    seed_post(&mut db, cleared.id, cla.id, "all clear now", now);
    let got = db.detect_stalled_groups(now, 60).unwrap();
    let _ = busy_g;
    let keys: Vec<(GroupId, &str)> = got
        .iter()
        .map(|s| (s.group_id, s.reason.as_str()))
        .collect();
    assert_eq!(keys.len(), 3, "{got:?}");
    assert!(keys.contains(&(stale.id, "silent_stall")));
    assert!(keys.contains(&(blk.id, "unescalated_blocker")));
    assert!(keys.contains(&(cn.id, "unescalated_blocker")));
    let b = got.iter().find(|s| s.group_id == blk.id).unwrap();
    assert_eq!(b.last_leader_seq, Some(bp.seq));
    assert_eq!(b.excerpt.as_deref().unwrap().chars().count(), 140);
    assert_eq!(
        b.fingerprint,
        format!("{}:unescalated_blocker:{}", blk.id, bp.seq)
    );
    let s = got.iter().find(|s| s.group_id == stale.id).unwrap();
    assert!(s.idle_mins >= 75);
    assert_eq!(s.fingerprint, format!("{}:silent_stall:0", stale.id));
    let dash = db.dashboard(None).unwrap();
    assert_eq!(dash.stalled_groups.len(), 3);
}
