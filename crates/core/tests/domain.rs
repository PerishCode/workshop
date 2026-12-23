use time::OffsetDateTime;
use workshop_core::*;

#[test]
fn distinct() {
    assert_ne!(Id(1), Id(2));
}

#[test]
fn project_wire() {
    let now = OffsetDateTime::now_utc();
    let gid = GroupId::new();
    let pid = ProjectId::new();
    let iid = ItemId::new();
    let cid = CheckoutId::new();
    let aid = AgentId::new();
    let mid = MaterialId::new();
    let tid = TaskId::new();

    let project = Project {
        id: pid,
        group_id: gid,
        title: "Core".into(),
        summary: "Multi-repo work".into(),
        repos: vec![ProjectRepo {
            alias: "main".into(),
            repo_root: "/tmp/repo".into(),
            default_branch: "main".into(),
        }],
        created_at: now,
        updated_at: now,
    };
    let encoded = serde_json::to_value(&project).unwrap();
    assert_eq!(serde_json::from_value::<Project>(encoded).unwrap(), project);

    let checkout = Checkout {
        id: cid,
        group_id: gid,
        item_id: Some(iid),
        repo_root: "/tmp/repo".into(),
        base_branch: "main".into(),
        item: "p-1".into(),
        target: "api".into(),
        branch: "workshop/p-1/api".into(),
        worktree_path: "/tmp/wt".into(),
        base_sha: Some("abc".into()),
        head_sha: Some("def".into()),
        owner_agent_id: Some(aid),
        state: CheckoutState::Verified,
        finish_outcome: None,
        created_at: now,
        updated_at: now,
    };
    let encoded = serde_json::to_value(&checkout).unwrap();
    assert_eq!(
        serde_json::from_value::<Checkout>(encoded).unwrap(),
        checkout
    );

    let item = Item {
        id: iid,
        project_id: pid,
        group_id: gid,
        key: "P-1".into(),
        title: "Add project".into(),
        summary: "Details".into(),
        lane: ItemLane::InReview,
        priority: ItemPriority::P0,
        wave: Some("wave3".into()),
        external_ref: Some("#4".into()),
        repo_root: Some("/tmp/repo".into()),
        base_branch: Some("main".into()),
        checkout_id: Some(cid),
        assignee_agent_id: Some(aid),
        task_ids: vec![tid],
        dispatch_id: None,
        verifications: vec![Verification {
            command: "cargo test".into(),
            passed: true,
            head_sha: Some("def".into()),
            material_id: Some(mid),
            actor: "Worker".into(),
            at: now,
        }],
        integration: Some(Integration {
            target_branch: "main".into(),
            merge_sha: "ghi".into(),
            confirmed_by: "Operator".into(),
            at: now,
        }),
        created_at: now,
        updated_at: now,
    };
    let encoded = serde_json::to_value(&item).unwrap();
    assert_eq!(serde_json::from_value::<Item>(encoded).unwrap(), item);

    for event in [
        EventPayload::ProjectChanged(project),
        EventPayload::ItemChanged(item),
        EventPayload::ItemDeleted {
            group_id: gid,
            item_id: iid,
        },
        EventPayload::CheckoutChanged(checkout),
    ] {
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(serde_json::from_value::<EventPayload>(json).unwrap(), event);
    }

    let legacy_tpl = serde_json::json!({
        "id": TemplateId::new(),
        "name": "legacy",
        "harness": "codex",
        "tier": "standard",
        "model": "gpt-6.3-astra",
        "effort": "medium",
        "context": "Focus on Rust.",
        "builtin": false,
        "created_at": now.format(&time::format_description::well_known::Rfc3339).unwrap(),
        "updated_at": now.format(&time::format_description::well_known::Rfc3339).unwrap(),
    });
    let tpl: Template = serde_json::from_value(legacy_tpl).unwrap();
    assert_eq!(tpl.description, "");
    assert_eq!(tpl.context, "Focus on Rust.");
}

#[test]
fn legacy_origins_and_retired_agent() {
    let now = OffsetDateTime::now_utc();
    let stamp = now
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let gid = GroupId::new();
    let aid = AgentId::new();
    let lid = LeaseId::new();

    let legacy_human: Post = serde_json::from_value(serde_json::json!({
        "id": PostId::new(),
        "seq": 1,
        "group_id": gid,
        "author_agent_id": null,
        "author_label": "Operator",
        "body": "hi",
        "mentions": [],
        "material_ids": [],
        "created_at": stamp,
    }))
    .unwrap();
    assert_eq!(legacy_human.origin, PostOrigin::Human);
    assert_eq!(legacy_human.system_event, None);

    let legacy_agent: Post = serde_json::from_value(serde_json::json!({
        "id": PostId::new(),
        "seq": 2,
        "group_id": gid,
        "author_agent_id": aid,
        "author_label": "Worker",
        "body": "done",
        "mentions": [],
        "material_ids": [],
        "created_at": stamp,
    }))
    .unwrap();
    assert_eq!(legacy_agent.origin, PostOrigin::Agent);

    let legacy_system: Post = serde_json::from_value(serde_json::json!({
        "id": PostId::new(),
        "seq": 3,
        "group_id": gid,
        "author_agent_id": null,
        "author_label": "workshop",
        "body": "notice",
        "mentions": [],
        "material_ids": [],
        "created_at": stamp,
    }))
    .unwrap();
    assert_eq!(legacy_system.origin, PostOrigin::System);

    let legacy_turn_board: Turn = serde_json::from_value(serde_json::json!({
        "id": TurnId::new(),
        "group_id": gid,
        "agent_id": aid,
        "lease_id": lid,
        "template_id": null,
        "harness": "codex",
        "model": "gpt-6.3-astra",
        "state": "completed",
        "prompt": "[Board #1 from Leader] review",
        "output": "ok",
        "tools": [],
        "usage": {"input": 0, "output": 0, "cached": 0, "total": 0},
        "started_at": stamp,
        "ended_at": stamp,
        "error": null,
    }))
    .unwrap();
    assert_eq!(legacy_turn_board.origin, TurnOrigin::Board);

    let legacy_turn_human: Turn = serde_json::from_value(serde_json::json!({
        "id": TurnId::new(),
        "group_id": gid,
        "agent_id": aid,
        "lease_id": lid,
        "template_id": null,
        "harness": "codex",
        "model": "gpt-6.3-astra",
        "state": "completed",
        "prompt": "plain human text",
        "output": "ok",
        "tools": [],
        "usage": {"input": 0, "output": 0, "cached": 0, "total": 0},
        "started_at": stamp,
        "ended_at": stamp,
        "error": null,
    }))
    .unwrap();
    assert_eq!(legacy_turn_human.origin, TurnOrigin::Human);

    let mut agent: Agent = serde_json::from_value(serde_json::json!({
        "id": aid,
        "group_id": gid,
        "name": "Worker",
        "harness": "codex",
        "tier": "standard",
        "model": "gpt-6.3-astra",
        "effort": "medium",
        "worktree_path": null,
        "branch": null,
        "active_lease": null,
        "turn_state": "queued",
        "created_at": stamp,
    }))
    .unwrap();
    assert!(!agent.is_retired());
    agent.retired_at = Some(now);
    agent.retire_reason = Some("done".into());
    assert!(agent.is_retired());
}

#[test]
fn provider_wire_and_bindings() {
    let now = OffsetDateTime::now_utc();
    let prid = ProviderId::new();
    assert_eq!(WireApi::default(), WireApi::Responses);
    assert_eq!(WireApi::Responses.slug(), "responses");
    assert_eq!(WireApi::Chat.slug(), "chat");

    let provider = Provider {
        id: prid,
        name: "codex-relay".into(),
        harness: HarnessKind::Codex,
        base_url: "https://relay.example.com/v1".into(),
        wire_api: WireApi::Chat,
        has_api_key: true,
        api_key_hint: "sk-…abcd".into(),
        created_at: now,
        updated_at: now,
    };
    let encoded = serde_json::to_value(&provider).unwrap();
    assert!(encoded.get("api_key").is_none());
    assert_eq!(encoded["wire_api"], "chat");
    assert_eq!(encoded["has_api_key"], true);
    assert_eq!(encoded["api_key_hint"], "sk-…abcd");
    assert_eq!(
        serde_json::from_value::<Provider>(encoded).unwrap(),
        provider
    );

    let tpl = Template {
        id: TemplateId::new(),
        name: "relay-tpl".into(),
        harness: HarnessKind::Codex,
        tier: Tier::Standard,
        model: "gpt-6.3-astra".into(),
        effort: Effort::Medium,
        description: String::new(),
        context: String::new(),
        builtin: false,
        provider_id: Some(prid),
        created_at: now,
        updated_at: now,
    };
    let tpl_json = serde_json::to_value(&tpl).unwrap();
    assert_eq!(tpl_json["provider_id"], prid.to_string());
    assert_eq!(serde_json::from_value::<Template>(tpl_json).unwrap(), tpl);

    let mut plain_tpl = tpl.clone();
    plain_tpl.provider_id = None;
    let plain_json = serde_json::to_value(&plain_tpl).unwrap();
    assert!(plain_json.get("provider_id").is_none());

    for event in [
        EventPayload::ProviderChanged(provider),
        EventPayload::ProviderDeleted { provider_id: prid },
    ] {
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(serde_json::from_value::<EventPayload>(json).unwrap(), event);
    }
}

#[test]
fn dashboard_and_turn_ops_wire_compat() {
    assert_eq!(Tier::Heavy.slug(), "heavy");
    assert_eq!(Tier::Standard.slug(), "standard");
    assert_eq!(Tier::Light.slug(), "light");

    let legacy_dash = serde_json::json!({
        "fleet": {
            "total_groups": 1,
            "active_groups": 1,
            "total_agents": 3,
            "streaming_agents": 1,
            "error_agents": 0
        },
        "usage": {
            "total": { "input": 100, "output": 20, "cached": 50, "total": 120 },
            "cache_hit_rate": 0.5,
            "turns": 2,
            "by_harness": [{
                "key": "codex",
                "label": "codex",
                "turns": 2,
                "usage": { "input": 100, "output": 20, "cached": 50, "total": 120 },
                "duration_ms": 5000
            }],
            "by_model": [],
            "by_group": []
        },
        "efficiency": {
            "avg_turn_ms": 2500,
            "total_active_ms": 5000,
            "avg_task_cycle_ms": 1000,
            "tokens_per_settled_task": 120
        },
        "quality": {
            "total_tasks": 1,
            "open_tasks": 0,
            "settled_tasks": 1,
            "first_pass_rate": 1.0,
            "total_repairs": 0,
            "failed_turns": 0,
            "limited_turns": 0,
            "cancelled_turns": 0
        }
    });
    let dash: Dashboard = serde_json::from_value(legacy_dash).unwrap();
    assert_eq!(dash.fleet.live_leases, 0);
    assert!(dash.fleet.stalled_turns.is_empty());
    assert!(dash.usage.by_role.is_empty());
    assert_eq!(dash.usage.by_harness[0].success_rate, 0.0);
    assert_eq!(dash.efficiency.wall_clock_busy_ms, 0);
    assert_eq!(dash.quality.unknown_turns, 0);
    assert!(dash.operations.buckets.is_empty());

    let now = OffsetDateTime::now_utc();
    let stamp = now
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let legacy_turn = serde_json::json!({
        "id": TurnId::new(),
        "group_id": GroupId::new(),
        "agent_id": AgentId::new(),
        "lease_id": LeaseId::new(),
        "template_id": null,
        "harness": "codex",
        "model": "gpt-6.3-astra",
        "state": "completed",
        "prompt": "hi",
        "output": "ok",
        "tools": [],
        "usage": { "input": 10, "output": 5, "cached": 0, "total": 15 },
        "started_at": stamp,
        "ended_at": stamp,
        "error": null
    });
    let mut turn: Turn = serde_json::from_value(legacy_turn).unwrap();
    assert!(turn.ops_summary.is_none());
    let plain = serde_json::to_value(&turn).unwrap();
    assert!(plain.get("ops_summary").is_none());

    turn.ops_summary = Some(TurnOpsSummary {
        total_ops: 3,
        edit_ops: 2,
        streaks: vec![TurnStreak {
            category: "edit".into(),
            ops: 2,
            serial_waves: 1,
            duration_ms: 400,
        }],
    });
    let round = serde_json::to_value(&turn).unwrap();
    assert_eq!(round["ops_summary"]["edit_ops"], 2);
    assert_eq!(serde_json::from_value::<Turn>(round).unwrap(), turn);
}

#[test]
fn group_and_hint_wire() {
    let now = OffsetDateTime::now_utc();
    let stamp = now
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let gid = GroupId::new();
    let legacy_group = serde_json::json!({
        "id": gid,
        "title": "Legacy",
        "goal": null,
        "leader_agent_id": null,
        "status": "active",
        "created_at": stamp,
        "updated_at": stamp
    });
    let mut group: Group = serde_json::from_value(legacy_group).unwrap();
    assert!(!group.is_retired());
    assert_eq!(group.sort_order, None);
    assert!(!group.hint_muted);
    assert!(!group.hint_until_human);
    assert_eq!(group.hint_consecutive, 0);

    group.status = GroupStatus::Archived;
    assert!(group.is_retired());
    group.status = GroupStatus::Active;
    group.retired_at = Some(now);
    assert!(group.is_retired());

    let cfg = HintConfig::default();
    assert!(cfg.enabled);
    assert_eq!(cfg.interval_mins, 30);
    assert_eq!(cfg.condition, HintCondition::OpenWork);
    assert_eq!(cfg.max_consecutive, 3);
    assert!(cfg.message.contains("workshop group hint mute"));

    let reordered = EventPayload::GroupsReordered {
        group_ids: vec![gid],
    };
    let reordered_json = serde_json::to_value(&reordered).unwrap();
    assert_eq!(reordered_json["type"], "groups_reordered");
    assert_eq!(reordered_json["data"]["group_ids"][0], gid.to_string());
    assert_eq!(
        serde_json::from_value::<EventPayload>(reordered_json).unwrap(),
        reordered
    );

    let changed = EventPayload::HintConfigChanged(cfg.clone());
    let changed_json = serde_json::to_value(&changed).unwrap();
    assert_eq!(changed_json["type"], "hint_config_changed");
    assert_eq!(changed_json["data"]["interval_mins"], 30);
    assert_eq!(
        serde_json::from_value::<EventPayload>(changed_json).unwrap(),
        changed
    );
}
