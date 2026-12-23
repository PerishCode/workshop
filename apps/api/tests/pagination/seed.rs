use time::OffsetDateTime;
use workshop_core::*;
use workshop_store::Store;

pub(super) fn seed_unified(db: &mut Store) -> (GroupId, AgentId) {
    let now = OffsetDateTime::now_utc();
    let blob = "z".repeat(8192);
    let mut main_gid = GroupId::new();
    let mut main_aid = AgentId::new();
    for i in 0..5 {
        let gid = GroupId::new();
        let aid = AgentId::new();
        if i == 0 {
            main_gid = gid;
            main_aid = aid;
        }
        let g = Group {
            id: gid,
            title: if i == 2 {
                "NeedleGroup".into()
            } else {
                format!("Group-{i}")
            },
            parent_group_id: None,
            goal: Some(format!("goal-{i}-{blob}")),
            scope: Some(format!("scope-{i}-{blob}")),
            bylaws_rev: 1,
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
            created_at: now,
            updated_at: now,
        };
        db.create_group(&g).unwrap();
        db.create_agent(&Agent {
            id: aid,
            group_id: gid,
            template_id: None,
            provider_id: None,
            name: if i == 0 {
                "Leader".into()
            } else {
                format!("Lead-{i}")
            },
            tags: vec![SYSTEM_LEADER.into()],
            harness: HarnessKind::Codex,
            tier: Tier::Standard,
            model: "gpt-6.3-astra".into(),
            effort: Effort::Medium,
            context: Some(format!("ctx-{i}-{blob}")),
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
        })
        .unwrap();
    }
    for i in 1..=4 {
        db.create_agent(&Agent {
            id: AgentId::new(),
            group_id: main_gid,
            template_id: None,
            provider_id: None,
            name: if i == 3 {
                "NeedleAgent".into()
            } else {
                format!("Worker-{i}")
            },
            tags: vec![SYSTEM_WORKER.into()],
            harness: HarnessKind::Codex,
            tier: Tier::Light,
            model: "gpt-6.2-sol".into(),
            effort: Effort::Medium,
            context: Some(format!("agent-ctx-{i}-{blob}")),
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
        })
        .unwrap();
    }
    let project = db.ensure_project(main_gid).unwrap();
    for i in 0..5 {
        db.create_task(&Task {
            id: TaskId::new(),
            group_id: main_gid,
            kind: TaskKind::Implement,
            title: if i == 2 {
                "NeedleTask".into()
            } else {
                format!("Task-{i}")
            },
            summary: Some(format!("summary-{i}-{blob}")),
            status: TaskStatus::Open,
            assignee_agent_id: main_aid,
            issuer_agent_id: Some(main_aid),
            verdict: Some("auto".into()),
            repair_count: 0,
            repair_budget: 2,
            material_ids: Vec::new(),
            phase: TaskPhase::Queued,
            progress: None,
            status_note: None,
            steps: vec![TaskStep {
                id: "s1".into(),
                label: "step one".into(),
                status: StepStatus::Pending,
            }],
            item_id: None,
            parent_task_id: None,
            started_at: None,
            submitted_at: None,
            settled_at: None,
            created_at: now,
            updated_at: now,
        })
        .unwrap();
        db.create_material(Material {
            id: MaterialId::new(),
            group_id: main_gid,
            name: if i == 1 {
                "NeedleMat".into()
            } else {
                format!("mat-{i}")
            },
            version: 1,
            kind: MaterialKind::Report,
            content: format!("content-{i}-{blob}"),
            author_agent_id: Some(main_aid),
            created_at: now,
        })
        .unwrap();
        db.create_item(Item {
            id: ItemId::new(),
            project_id: project.id,
            group_id: main_gid,
            key: format!("P-{}", i + 1),
            title: if i == 4 {
                "NeedleItem".into()
            } else {
                format!("Item-{i}")
            },
            summary: format!("item-summary-{i}-{blob}"),
            lane: ItemLane::Ready,
            priority: ItemPriority::P1,
            wave: None,
            external_ref: None,
            repo_root: None,
            base_branch: None,
            checkout_id: None,
            assignee_agent_id: None,
            task_ids: Vec::new(),
            dispatch_id: None,
            verifications: vec![Verification {
                command: "cargo test".into(),
                passed: true,
                head_sha: None,
                material_id: None,
                actor: "tester".into(),
                at: now,
            }],
            integration: None,
            created_at: now,
            updated_at: now,
        })
        .unwrap();
        db.append_post(Post {
            id: PostId::new(),
            seq: 0,
            group_id: main_gid,
            author_agent_id: Some(main_aid),
            author_label: "Leader".into(),
            origin: PostOrigin::Agent,
            system_event: None,
            body: if i == 2 {
                format!("NeedlePost-{blob}")
            } else {
                format!("post-{i}-{blob}")
            },
            mentions: Vec::new(),
            woke_agent_ids: Vec::new(),
            material_ids: Vec::new(),
            created_at: now,
        })
        .unwrap();
        db.save_channel(&Channel {
            id: ChannelId::new(),
            name: if i == 3 {
                "NeedleChan".into()
            } else {
                format!("chan-{i}")
            },
            kind: ChannelKind::Feishu,
            mode: ChannelMode::IngressOnly,
            status: ChannelStatus::Disconnected,
            delivery_policy: DeliveryPolicy::Disabled,
            preserve_periods: false,
            footer_mode: FooterMode::CardOnly,
            app_id: None,
            bot_open_id: None,
            admin_open_id: None,
            has_credentials: false,
            credential_hint: None,
            last_event_at: None,
            last_error: Some(format!("err-{i}-{blob}")),
            created_at: now,
            updated_at: now,
            retired_at: None,
            alert_agent_id: None,
        })
        .unwrap();
        db.create_interaction(&Interaction {
            id: InteractionId::new(),
            source_group_id: main_gid,
            consumer_group_id: None,
            source_agent_id: Some(main_aid),
            task_id: None,
            dispatch_id: None,
            material_id: None,
            discuss: false,
            target: InteractionTarget::Operator,
            holder_group_id: None,
            route: InteractionRoute::Direct,
            priority: InteractionPriority::Normal,
            title: if i == 1 {
                "NeedleInt".into()
            } else {
                format!("Int-{i}")
            },
            facts: vec![format!("v-{i}-{blob}")],
            schema: serde_json::json!({"fields": []}),
            ttl_secs: 300,
            expires_at: now + time::Duration::seconds(300),
            on_timeout: TimeoutPolicy::Expire,
            action: None,
            status: InteractionStatus::Pending,
            redacted_payload: None,
            secret_digests: std::collections::BTreeMap::new(),
            secret_burned: false,
            note: Some(format!("note-{i}-{blob}")),
            resolved_by: None,
            created_at: now,
            updated_at: now,
            resolved_at: None,
        })
        .unwrap();
    }
    (main_gid, main_aid)
}

pub(super) fn seed_retired(db: &mut Store, title: &str) -> GroupId {
    let now = OffsetDateTime::now_utc();
    let gid = GroupId::new();
    let aid = AgentId::new();
    db.create_group(&Group {
        id: gid,
        title: title.into(),
        parent_group_id: None,
        goal: Some("archived".into()),
        scope: None,
        bylaws_rev: 1,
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
        retired_at: Some(now),
        retire_reason: Some("done".into()),
        created_at: now,
        updated_at: now,
    })
    .unwrap();
    gid
}
