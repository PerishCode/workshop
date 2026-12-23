use time::OffsetDateTime;
use workshop_core::*;
use workshop_store::*;

fn lease(agent_id: AgentId, group_id: GroupId) -> Lease {
    Lease {
        id: LeaseId::new(),
        agent_id,
        group_id,
        generation: 2,
        harness: HarnessKind::Codex,
        model: "model".into(),
        token_hash: "digest".into(),
        thread_ref: None,
        charter_rev: 0,
        bylaws_rev: 0,
        active: true,
        started_at: OffsetDateTime::now_utc(),
        ended_at: None,
    }
}

fn task(item: &Lease) -> Task {
    let now = "2026-01-01T00:00:00Z";
    serde_json::from_value(serde_json::json!({
        "id": TaskId::new(), "group_id": item.group_id, "kind": "implement",
        "assignee_agent_id": item.agent_id, "status": "open", "repair_budget": 1,
        "repair_count": 0, "title": "task", "material_ids": [], "created_at": now, "updated_at": now
    }))
    .unwrap()
}

fn setup() -> (tempfile::TempDir, Store, Group, Agent) {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();
    let g = Group {
        id: GroupId::new(),
        parent_group_id: None,
        title: "title".into(),
        goal: Some("deliver".into()),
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
    let a = Agent {
        id: AgentId::new(),
        group_id: g.id,
        template_id: None,
        provider_id: None,
        name: "leader".into(),
        tags: vec![SYSTEM_LEADER.into()],
        harness: HarnessKind::Codex,
        tier: Tier::Standard,
        model: "model".into(),
        effort: Effort::High,
        context: None,
        cwd: None,
        repo_root: None,
        base_branch: None,
        worktree_path: None,
        branch: None,
        active_lease: None,
        turn_state: TurnState::Queued,
        created_at: now,
        retired_at: None,
        retire_reason: None,
    };
    assert!(db.create_agent(&a).is_err());
    db.create_group(&g).unwrap();
    db.create_agent(&a).unwrap();
    (dir, db, g, a)
}

#[test]
fn leases() {
    let (dir, mut db, mut g, mut a) = setup();
    let templates = db.list_templates().unwrap();
    assert_eq!(templates.len(), 7);
    assert_eq!(templates[0].name, "agy-heavy");
    g.status = GroupStatus::Paused;
    db.update_group(&g).unwrap();
    assert_eq!(db.list_groups().unwrap(), [g.clone()]);
    a.branch = Some("test".into());
    db.update_agent(&a).unwrap();
    assert_eq!(db.list_agents(g.id).unwrap(), [a.clone()]);
    let mut first = db.issue_lease(lease(a.id, g.id)).unwrap();
    assert_eq!(first.generation, 1);
    assert!(db.issue_lease(first.clone()).is_err());
    assert_eq!(db.verify_lease_token(first.id, "digest").unwrap(), first);
    assert!(db.verify_lease_token(first.id, "bad").is_err());
    first.thread_ref = Some("thread".into());
    db.update_lease(&first).unwrap();
    assert_eq!(db.get_lease(first.id).unwrap(), Some(first.clone()));
    let second = db.issue_lease(lease(a.id, g.id)).unwrap();
    assert_eq!(second.generation, 2);
    assert!(db.verify_lease_token(first.id, "digest").is_err());
    assert!(db.get_lease(first.id).unwrap().unwrap().ended_at.is_some());
    assert_eq!(
        db.get_agent(a.id).unwrap().unwrap().active_lease,
        Some(second.id)
    );
    assert!(db.update_agent(&a).is_err());
    let mut t = task(&second);
    db.create_task(&t).unwrap();
    t.summary = Some("done".into());
    db.update_task(&t).unwrap();
    assert_eq!(db.list_tasks(g.id).unwrap(), [t.clone()]);
    use TaskStatus::*;
    for (id, generation) in [(first.id, 1), (second.id, 1), (second.id, 3)] {
        assert!(db.transition_task(t.id, Submitted, id, generation).is_err());
    }
    for next in [Submitted, Rejected, Repairing, Submitted, Rejected] {
        assert_eq!(
            db.transition_task(t.id, next, second.id, 2).unwrap().status,
            next
        );
    }
    assert!(db.transition_task(t.id, Repairing, second.id, 2).is_err());
    assert!(db.update_task(&t).is_err());
    assert_eq!(db.get_task(t.id).unwrap().unwrap().repair_count, 1);
    db.delete_lease(second.id).unwrap();
    drop(db);
    let mut db = Store::open(dir.path().join("state")).unwrap();
    assert_eq!(db.get_group(g.id).unwrap(), Some(g.clone()));
    let third = db.issue_lease(lease(a.id, g.id)).unwrap();
    assert_eq!(third.generation, 3);
    db.deactivate_lease(third.id).unwrap();
    assert_eq!(db.list_leases(g.id).unwrap().len(), 2);
    assert!(db.verify_lease_token(third.id, "digest").is_err());
    db.delete_task(t.id).unwrap();
    db.delete_agent(a.id).unwrap();
    db.delete_group(g.id).unwrap();
    assert!(db.list_groups().unwrap().is_empty());
}

#[test]
fn board() {
    let (_dir, mut db, g, a) = setup();
    let m = Material {
        id: MaterialId::new(),
        group_id: g.id,
        name: "brief".into(),
        version: 0,
        kind: MaterialKind::Brief,
        content: "content".into(),
        author_agent_id: Some(a.id),
        created_at: g.created_at,
    };
    let m = db.create_material(m).unwrap();
    assert_eq!(m.version, 1);
    assert_eq!(db.get_material(m.id).unwrap(), Some(m.clone()));
    for (name, n) in [("brief", 2), ("other", 1)] {
        assert_eq!(
            db.create_material(Material {
                id: MaterialId::new(),
                name: name.into(),
                ..m.clone()
            })
            .unwrap()
            .version,
            n
        );
    }
    assert_eq!(db.list_materials(g.id).unwrap().len(), 3);
    let post = Post {
        id: PostId::new(),
        seq: 0,
        group_id: g.id,
        author_agent_id: Some(a.id),
        author_label: a.name,
        origin: PostOrigin::Agent,
        system_event: None,
        body: "body".into(),
        mentions: vec![],
        woke_agent_ids: vec![],
        material_ids: vec![m.id],
        created_at: g.created_at,
    };
    let first = db.append_post(post.clone()).unwrap();
    assert_eq!(first.seq, 1);
    assert!(db.append_post(post.clone()).is_err());
    let second = db
        .append_post(Post {
            id: PostId::new(),
            ..post
        })
        .unwrap();
    assert_eq!(second.seq, 2);
    assert_eq!(db.list_posts(g.id, 1).unwrap(), [second]);
    for last_seq in [1, 2, 1] {
        db.upsert_cursor(&Cursor {
            agent_id: a.id,
            last_seq,
            updated_at: g.created_at,
        })
        .unwrap();
    }
    assert_eq!(db.get_cursor(a.id).unwrap().unwrap().last_seq, 2);
    assert_eq!(db.list_cursors(g.id).unwrap().len(), 1);
    let e = db
        .append_event(Some(g.id), EventPayload::PostCreated(first))
        .unwrap();
    let next = db
        .append_event(
            None,
            EventPayload::WorkspaceChanged {
                workspace_id: WorkspaceId::new(),
            },
        )
        .unwrap();
    assert_eq!(db.events_since(e.seq, 10).unwrap(), [next]);
    assert_eq!(db.events_since(0, 1).unwrap(), [e]);
    db.delete_group(g.id).unwrap();
    assert!(db.list_posts(g.id, 0).unwrap().is_empty());
}

#[test]
fn metrics() {
    let (_dir, mut db, g, a) = setup();
    let l = db.issue_lease(lease(a.id, g.id)).unwrap();
    let start = OffsetDateTime::now_utc() - time::Duration::seconds(4);
    let mut turn = Turn {
        id: TurnId::new(),
        group_id: g.id,
        agent_id: a.id,
        lease_id: l.id,
        template_id: None,
        harness: HarnessKind::Codex,
        model: "gpt-6.3-astra".into(),
        state: TurnState::Started,
        origin: TurnOrigin::Human,
        source_label: Some("Operator".into()),
        source_ref: None,
        trigger_task_id: None,
        prompt: "Check cache isolation".into(),
        steers: vec![],
        output: "Verified cold start.".into(),
        tools: vec![ToolTrace {
            tool: "shell".into(),
            detail: "cargo test".into(),
        }],
        tool_outputs: vec![],
        tool_count: 0,
        stdout_bytes: 0,
        usage: TokenUsage::default(),
        started_at: start,
        ended_at: None,
        ops_summary: None,
        error: None,
    };
    db.create_turn(&turn).unwrap();
    assert_eq!(db.open_turn(l.id).unwrap(), Some(turn.clone()));
    turn.usage.merge(&TokenUsage {
        input: 1000,
        output: 200,
        cached: 400,
        total: 1200,
        ..Default::default()
    });
    turn.state = TurnState::Completed;
    turn.ended_at = Some(OffsetDateTime::now_utc());
    db.update_turn(&turn).unwrap();
    assert!(db.open_turn(l.id).unwrap().is_none());
    let summary = db.dashboard(None).unwrap();
    assert_eq!(summary.fleet.active_groups, 1);
    assert_eq!(summary.usage.turns, 1);
    assert_eq!(summary.usage.total.total, 1200);
    assert_eq!(summary.usage.cache_hit_rate, 0.4);
    assert!(summary.efficiency.total_active_ms > 0);
}

#[test]
fn concurrent() {
    let (dir, mut db, g, a) = setup();
    let mut other = Store::open(dir.path().join("state")).unwrap();
    let issue = move |db: &mut Store| db.issue_lease(lease(a.id, g.id)).unwrap();
    let thread = std::thread::spawn(move || issue(&mut other));
    let first = issue(&mut db);
    let second = thread.join().unwrap();
    let (old, current) = if first.generation < second.generation {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!((old.generation, current.generation), (1, 2));
    assert!(db.verify_lease_token(old.id, "digest").is_err());
    assert_eq!(
        db.verify_lease_token(current.id, "digest").unwrap(),
        current
    );
    let event = db
        .append_event(Some(g.id), EventPayload::LeaseChanged(current))
        .unwrap();
    assert!(!serde_json::to_string(&event).unwrap().contains("digest"));
    assert_eq!(db.events_since(0, 1).unwrap(), [event]);
}

#[test]
fn migration() {
    let (dir, mut db, g, a) = setup();
    let lease = db.issue_lease(lease(a.id, g.id)).unwrap();
    let now = OffsetDateTime::now_utc();
    let mut paused = g.clone();
    paused.id = GroupId::new();
    paused.title = "paused".into();
    paused.goal = None;
    paused.status = GroupStatus::Paused;
    paused.created_at = now;
    paused.updated_at = now;
    db.create_group(&paused).unwrap();
    let mut idle_agent = a.clone();
    idle_agent.id = AgentId::new();
    idle_agent.group_id = paused.id;
    idle_agent.name = "idle".into();
    idle_agent.active_lease = None;
    db.create_agent(&idle_agent).unwrap();
    let paused_lease = db
        .issue_lease(self::lease(idle_agent.id, paused.id))
        .unwrap();
    let post = db
        .append_post(Post {
            id: PostId::new(),
            seq: 0,
            group_id: g.id,
            author_agent_id: Some(a.id),
            author_label: "a".into(),
            origin: PostOrigin::Agent,
            system_event: None,
            body: "before migration".into(),
            mentions: vec![],
            woke_agent_ids: vec![],
            material_ids: vec![],
            created_at: time::OffsetDateTime::now_utc(),
        })
        .unwrap();
    let path = dir.path().join("state");
    drop(db);
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch("DROP TABLE handoff; PRAGMA user_version=6;")
        .unwrap();
    drop(old);
    let db = Store::open(&path).unwrap();
    assert_eq!(db.get_group(g.id).unwrap(), Some(g.clone()));
    assert_eq!(db.list_posts(g.id, 0).unwrap(), vec![post]);
    assert_eq!(db.active_leases().unwrap(), vec![lease, paused_lease]);
    let active = db.active_agents().unwrap();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].id, a.id);
    let saved = Handoff {
        agents: vec![HandoffAgent {
            agent_id: a.id,
            thread_ref: Some("session".into()),
            inbox: vec![HandoffMessage {
                seq: 8,
                author: "leader".into(),
                body: "work".into(),
                task: None,
                waited_ms: Some(2500),
            }],
            inbox_reminded: true,
        }],
        ..Default::default()
    };
    db.save_handoff(&saved).unwrap();
    drop(db);
    let mut db = Store::open(&path).unwrap();
    assert_eq!(db.take_handoff().unwrap(), Some(saved));
    assert_eq!(db.take_handoff().unwrap(), None);
    let sql = rusqlite::Connection::open(path).unwrap();
    let ver: i64 = sql
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ver, 23);
}

#[test]
fn project_v8_migration_and_crud() {
    let (dir, db, mut g, mut a) = setup();
    let custom = Template {
        id: TemplateId::new(),
        name: "custom-reviewer".into(),
        harness: HarnessKind::Codex,
        tier: Tier::Standard,
        model: "gpt-6.3-astra".into(),
        effort: Effort::High,
        description: String::new(),
        context: "Keep user context intact.".into(),
        builtin: false,
        provider_id: None,
        created_at: g.created_at,
        updated_at: g.created_at,
    };
    db.create_template(&custom).unwrap();
    let path = dir.path().join("state");
    drop(db);

    let legacy = rusqlite::Connection::open(&path).unwrap();
    legacy
        .execute_batch(
            "UPDATE templates SET data=json_set(data,'$.context','legacy blurb') WHERE json_extract(data,'$.builtin')=1;
             PRAGMA user_version=7;",
        )
        .unwrap();
    drop(legacy);

    let mut db = Store::open(&path).unwrap();
    let tpls = db.list_templates().unwrap();
    let builtin = tpls.iter().find(|t| t.name == "agy-heavy").unwrap();
    assert!(!builtin.description.is_empty());
    assert_eq!(builtin.context, "");
    let kept = tpls.iter().find(|t| t.name == "custom-reviewer").unwrap();
    assert_eq!(kept.context, "Keep user context intact.");

    a.repo_root = Some("/tmp/repo-one".into());
    a.base_branch = Some("develop".into());
    db.update_agent(&a).unwrap();

    let project = db.ensure_project(g.id).unwrap();
    assert_eq!(project.group_id, g.id);
    assert_eq!(project.repos.len(), 1);
    assert_eq!(project.repos[0].alias, "repo-one");
    assert_eq!(project.repos[0].default_branch, "develop");
    assert_eq!(db.ensure_project(g.id).unwrap().id, project.id);

    let now = OffsetDateTime::now_utc();
    let mk_item = |title: &str| Item {
        id: ItemId::new(),
        project_id: project.id,
        group_id: g.id,
        key: String::new(),
        title: title.into(),
        summary: String::new(),
        lane: ItemLane::Backlog,
        priority: ItemPriority::P1,
        wave: None,
        external_ref: None,
        repo_root: None,
        base_branch: None,
        checkout_id: None,
        assignee_agent_id: None,
        task_ids: vec![],
        dispatch_id: None,
        verifications: vec![],
        integration: None,
        created_at: now,
        updated_at: now,
    };
    let i1 = db.create_item(mk_item("First")).unwrap();
    let i2 = db.create_item(mk_item("Second")).unwrap();
    assert_eq!((i1.key.as_str(), i2.key.as_str()), ("P-1", "P-2"));

    let checkout = Checkout {
        id: CheckoutId::new(),
        group_id: g.id,
        item_id: Some(i2.id),
        repo_root: "/tmp/repo-one".into(),
        base_branch: "develop".into(),
        item: "p-2".into(),
        target: "work".into(),
        branch: "workshop/p-2/work".into(),
        worktree_path: "/tmp/wt".into(),
        base_sha: Some("111".into()),
        head_sha: Some("222".into()),
        owner_agent_id: Some(a.id),
        state: CheckoutState::Active,
        finish_outcome: None,
        created_at: now,
        updated_at: now,
    };
    db.create_checkout(&checkout).unwrap();

    let detached = db.delete_item(g.id, i2.id).unwrap();
    assert_eq!((detached.len(), detached[0].item_id), (1, None));
    assert_eq!(db.get_checkout(checkout.id).unwrap().unwrap().item_id, None);

    let i3 = db.create_item(mk_item("Third")).unwrap();
    assert_eq!(i3.key, "P-3");
    assert_eq!(db.find_item_by_key(g.id, "p-3").unwrap(), Some(i3));

    g.title = "Updated".into();
    db.update_group(&g).unwrap();
    db.delete_group(g.id).unwrap();
    assert_eq!(db.get_project(g.id).unwrap(), None);
    assert!(db.list_items(g.id).unwrap().is_empty());
    assert!(db.list_checkouts(g.id).unwrap().is_empty());
}
