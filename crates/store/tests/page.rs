use time::OffsetDateTime;
use workshop_core::*;
use workshop_store::*;

fn make_agent(group_id: GroupId, name: &str) -> Agent {
    Agent {
        id: AgentId::new(),
        group_id,
        template_id: None,
        provider_id: None,
        name: name.into(),
        tags: vec![SYSTEM_WORKER.into()],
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
        created_at: OffsetDateTime::now_utc(),
        retired_at: None,
        retire_reason: None,
    }
}

fn make_lease(agent_id: AgentId, group_id: GroupId) -> Lease {
    Lease {
        id: LeaseId::new(),
        agent_id,
        group_id,
        generation: 1,
        harness: HarnessKind::Codex,
        model: "gpt-6.3-astra".into(),
        token_hash: "hash".into(),
        thread_ref: None,
        charter_rev: 0,
        bylaws_rev: 0,
        active: true,
        started_at: OffsetDateTime::now_utc(),
        ended_at: None,
    }
}

fn make_turn(group_id: GroupId, agent_id: AgentId, lease_id: LeaseId, idx: usize) -> Turn {
    let now = OffsetDateTime::now_utc();
    Turn {
        id: TurnId::new(),
        group_id,
        agent_id,
        lease_id,
        template_id: None,
        harness: HarnessKind::Codex,
        model: "gpt-6.3-astra".into(),
        state: TurnState::Completed,
        origin: TurnOrigin::Human,
        source_label: None,
        source_ref: None,
        trigger_task_id: None,
        prompt: format!("prompt-{idx}"),
        steers: vec![],
        output: format!("output-{idx}"),
        tools: vec![],
        tool_outputs: vec![],
        tool_count: 0,
        stdout_bytes: 0,
        usage: TokenUsage::default(),
        started_at: now,
        ended_at: Some(now),
        ops_summary: None,
        error: None,
    }
}

#[test]
fn turns_and_posts_bidirectional_pagination() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();
    let g = Group {
        id: GroupId::new(),
        parent_group_id: None,
        title: "lazy".into(),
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
    let a1 = make_agent(g.id, "a1");
    let a2 = make_agent(g.id, "a2");
    db.create_agent(&a1).unwrap();
    db.create_agent(&a2).unwrap();
    let l1 = db.issue_lease(make_lease(a1.id, g.id)).unwrap();
    let l2 = db.issue_lease(make_lease(a2.id, g.id)).unwrap();

    for i in 0..7 {
        let (aid, lid) = if i % 2 == 0 {
            (a1.id, l1.id)
        } else {
            (a2.id, l2.id)
        };
        let t = make_turn(g.id, aid, lid, i);
        db.create_turn(&t).unwrap();
        assert_eq!(db.get_turn(t.id).unwrap(), Some(t));
    }
    assert!(db.get_turn(TurnId::new()).unwrap().is_none());

    let zero = db.list_turns_page(g.id, None, None, None, 0).unwrap();
    assert!(zero.items.is_empty());
    assert!(zero.has_older);
    assert!(!zero.has_newer);
    assert_eq!(zero.oldest_cursor, None);

    let latest = db.list_turns_page(g.id, None, None, None, 3).unwrap();
    let prompts: Vec<_> = latest.items.iter().map(|t| t.prompt.as_str()).collect();
    assert_eq!(prompts, ["prompt-4", "prompt-5", "prompt-6"]);
    assert!(latest.has_older);
    assert!(!latest.has_newer);

    let older = db
        .list_turns_page(g.id, None, latest.oldest_cursor, None, 3)
        .unwrap();
    let older_prompts: Vec<_> = older.items.iter().map(|t| t.prompt.as_str()).collect();
    assert_eq!(older_prompts, ["prompt-1", "prompt-2", "prompt-3"]);
    assert!(older.has_older);
    assert!(older.has_newer);

    let oldest = db
        .list_turns_page(g.id, None, older.oldest_cursor, None, 3)
        .unwrap();
    let oldest_prompts: Vec<_> = oldest.items.iter().map(|t| t.prompt.as_str()).collect();
    assert_eq!(oldest_prompts, ["prompt-0"]);
    assert!(!oldest.has_older);
    assert!(oldest.has_newer);

    let forward = db
        .list_turns_page(g.id, None, None, oldest.newest_cursor, 4)
        .unwrap();
    let fwd_prompts: Vec<_> = forward.items.iter().map(|t| t.prompt.as_str()).collect();
    assert_eq!(
        fwd_prompts,
        ["prompt-1", "prompt-2", "prompt-3", "prompt-4"]
    );
    assert!(forward.has_older);
    assert!(forward.has_newer);

    let a1_latest = db
        .list_turns_page(g.id, Some(a1.id), None, None, 2)
        .unwrap();
    let a1_prompts: Vec<_> = a1_latest.items.iter().map(|t| t.prompt.as_str()).collect();
    assert_eq!(a1_prompts, ["prompt-4", "prompt-6"]);
    assert!(a1_latest.has_older);
    assert!(!a1_latest.has_newer);

    let a1_older = db
        .list_turns_page(g.id, Some(a1.id), a1_latest.oldest_cursor, None, 2)
        .unwrap();
    let a1_older_prompts: Vec<_> = a1_older.items.iter().map(|t| t.prompt.as_str()).collect();
    assert_eq!(a1_older_prompts, ["prompt-0", "prompt-2"]);
    assert!(!a1_older.has_older);
    assert!(a1_older.has_newer);

    for i in 1..=6 {
        db.append_post(Post {
            id: PostId::new(),
            seq: 0,
            group_id: g.id,
            author_agent_id: Some(a1.id),
            author_label: "a1".into(),
            origin: PostOrigin::Agent,
            system_event: None,
            body: format!("post-{i}"),
            mentions: vec![],
            woke_agent_ids: vec![],
            material_ids: vec![],
            created_at: now,
        })
        .unwrap();
    }

    let p_latest = db.list_posts_page(g.id, None, None, 2).unwrap();
    assert_eq!(
        p_latest.items.iter().map(|p| p.seq).collect::<Vec<_>>(),
        [5, 6]
    );
    assert!(p_latest.has_older);
    assert!(!p_latest.has_newer);

    let p_mid = db
        .list_posts_page(g.id, p_latest.oldest_cursor, None, 2)
        .unwrap();
    assert_eq!(
        p_mid.items.iter().map(|p| p.seq).collect::<Vec<_>>(),
        [3, 4]
    );
    assert!(p_mid.has_older);
    assert!(p_mid.has_newer);

    let p_fwd = db
        .list_posts_page(g.id, None, p_mid.newest_cursor, 5)
        .unwrap();
    assert_eq!(
        p_fwd.items.iter().map(|p| p.seq).collect::<Vec<_>>(),
        [5, 6]
    );
    assert!(p_fwd.has_older);
    assert!(!p_fwd.has_newer);
}
