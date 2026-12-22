use time::OffsetDateTime;
use workshop_core::*;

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
    let now = OffsetDateTime::now_utc();
    Task {
        id: TaskId::new(),
        group_id: item.group_id,
        kind: TaskKind::Implement,
        assignee_agent_id: item.agent_id,
        issuer_agent_id: None,
        status: TaskStatus::Open,
        repair_budget: 1,
        repair_count: 0,
        title: "task".into(),
        summary: None,
        material_ids: vec![],
        verdict: None,
        item_id: None,
        parent_task_id: None,
        phase: TaskPhase::Queued,
        progress: None,
        status_note: None,
        steps: vec![],
        started_at: None,
        submitted_at: None,
        settled_at: None,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn transitions() {
    let l = lease(AgentId::new(), GroupId::new());
    let mut t = task(&l);
    let before = t.clone();
    assert!(t.verify(&l, 2).is_err());
    assert!(t.reject(&l, 2).is_err());
    assert!(t.start_repair(&l, 2).is_err());
    assert!(t.settle(&l, 2).is_err());
    assert_eq!(t, before);
    t.submit(&l, 2).unwrap();
    assert_eq!(t.phase, TaskPhase::Review);
    assert!(t.started_at.is_some());
    assert!(t.submitted_at.is_some());
    assert!(t.submit(&l, 2).is_err());
    t.reject(&l, 2).unwrap();
    assert_eq!(t.phase, TaskPhase::Blocked);
    assert!(t.submit(&l, 2).is_err());
    t.start_repair(&l, 2).unwrap();
    assert_eq!(t.phase, TaskPhase::Working);
    assert_eq!(t.repair_count, 1);
    t.submit(&l, 2).unwrap();
    let mut verified = t.clone();
    verified.verify(&l, 2).unwrap();
    assert_eq!(verified.phase, TaskPhase::Done);
    assert_eq!(verified.progress, Some(100));
    assert!(verified.settled_at.is_some());
    verified.settle(&l, 2).unwrap();
    assert_eq!(verified.phase, TaskPhase::Done);
    assert_eq!(verified.progress, Some(100));
    let mut failed = t.clone();
    failed.reject(&l, 2).unwrap();
    assert_eq!(failed.start_repair(&l, 2), Err(CoreError::Exhausted));
    failed.cancel(&l, 2).unwrap();
    assert_eq!(failed.phase, TaskPhase::Done);
    assert!(failed.submit(&l, 2).is_err());
    t.verify(&l, 2).unwrap();
    t.settle(&l, 2).unwrap();
    assert_eq!(t.status, TaskStatus::Settled);
    assert!(t.cancel(&l, 2).is_err());
}

#[test]
fn leases() {
    let mut l = lease(AgentId::new(), GroupId::new());
    let mut t = task(&l);
    let original = t.clone();
    for generation in [0, 1, 3] {
        assert_eq!(t.submit(&l, generation), Err(CoreError::Stale));
    }
    let other = lease(AgentId::new(), l.group_id);
    assert_eq!(t.submit(&other, 2), Err(CoreError::Stale));
    l.active = false;
    assert_eq!(t.submit(&l, 2), Err(CoreError::Stale));
    l.active = true;
    l.group_id = GroupId::new();
    assert_eq!(t.submit(&l, 2), Err(CoreError::Stale));
    assert_eq!(t, original);
}

#[test]
fn events() {
    let l = lease(AgentId::new(), GroupId::new());
    for payload in [
        EventPayload::TaskChanged(task(&l)),
        EventPayload::TurnDelta {
            lease_id: l.id,
            delta: "abc".into(),
        },
        EventPayload::WorkspaceChanged {
            workspace_id: WorkspaceId::new(),
        },
    ] {
        let e = EventEnvelope {
            seq: 9,
            group_id: Some(l.group_id),
            at: l.started_at,
            payload,
        };
        let value = serde_json::to_value(&e).unwrap();
        assert!(value["at"].is_string());
        assert!(value["payload"]["type"].is_string());
        assert_eq!(serde_json::from_value::<EventEnvelope>(value).unwrap(), e);
    }
}

#[test]
fn usage() {
    let mut total = TokenUsage::default();
    total.merge(&TokenUsage {
        input: 0,
        output: 0,
        cached: 0,
        total: 10492,
        context_used: 150_000,
        context_limit: 180_000,
    });
    total.merge(&TokenUsage {
        input: 10467,
        output: 25,
        cached: 0,
        total: 10492,
        context_used: 32_000,
        context_limit: 180_000,
    });
    assert_eq!(total.input, 10467);
    assert_eq!(total.output, 25);
    assert_eq!(total.total, 10492);
    assert_eq!(total.context_used, 32_000);
    assert_eq!(total.context_limit, 180_000);
}

#[test]
fn ids() {
    fn roundtrip<
        T: serde::Serialize
            + serde::de::DeserializeOwned
            + std::fmt::Debug
            + std::fmt::Display
            + std::str::FromStr
            + Eq,
    >(
        id: T,
    ) {
        let text = id.to_string();
        assert_eq!(uuid::Uuid::parse_str(&text).unwrap().get_version_num(), 7);
        assert_eq!(text.parse::<T>().ok().unwrap(), id);
        assert_eq!(
            serde_json::from_value::<T>(serde_json::to_value(&id).unwrap()).unwrap(),
            id
        );
        assert!("invalid".parse::<T>().is_err());
    }
    roundtrip(GroupId::new());
    roundtrip(TemplateId::new());
    roundtrip(AgentId::new());
    roundtrip(LeaseId::new());
    roundtrip(TurnId::new());
    roundtrip(TaskId::new());
    roundtrip(PostId::new());
    roundtrip(MaterialId::new());
    roundtrip(WorkspaceId::new());
}

#[test]
fn tags() {
    let leader = merge_tags(
        &[SYSTEM_LEADER],
        vec!["  backend ".into(), "backend".into()],
    )
    .unwrap();
    assert_eq!(leader, vec!["system:leader", "backend"]);
    assert!(merge_tags(&[SYSTEM_WORKER], vec!["system:leader".into()]).is_err());
    assert!(merge_tags(&[SYSTEM_WORKER], vec!["SYSTEM:custom".into()]).is_err());
    let updated = replace_user_tags(&leader, vec!["release".into(), "p0".into()]).unwrap();
    assert_eq!(updated, vec!["system:leader", "release", "p0"]);
    assert!(replace_user_tags(&leader, vec!["system:worker".into()]).is_err());
}
