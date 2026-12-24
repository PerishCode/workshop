use crate::store::Store;
use serde_json::json;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::*;

fn ts(at: OffsetDateTime) -> String {
    at.format(&Rfc3339).unwrap()
}

fn make_group(db: &Store, title: &str, labels: &[&str], now: OffsetDateTime) -> Group {
    let g: Group = serde_json::from_value(json!({
        "id": GroupId::new(), "title": title, "status": "active", "labels": labels,
        "created_at": ts(now), "updated_at": ts(now)
    }))
    .unwrap();
    db.create_group(&g).unwrap();
    g
}

fn make_agent(
    db: &Store,
    gid: GroupId,
    name: &str,
    state: TurnState,
    now: OffsetDateTime,
) -> Agent {
    let a: Agent = serde_json::from_value(json!({
        "id": AgentId::new(), "group_id": gid, "name": name, "tags": [SYSTEM_WORKER],
        "harness": "codex", "tier": "light", "model": "gpt-6.2-sol", "effort": "medium",
        "turn_state": state, "created_at": ts(now)
    }))
    .unwrap();
    db.create_agent(&a).unwrap();
    a
}

fn add_dispatch(
    db: &Store,
    target: GroupId,
    issuer_group: Option<GroupId>,
    issuer_agent: Option<AgentId>,
    status: &str,
    summary: &str,
    at: OffsetDateTime,
    delivered_at: Option<OffsetDateTime>,
    completed_at: Option<OffsetDateTime>,
    direct_task_id: Option<TaskId>,
) -> Dispatch {
    let d: Dispatch = serde_json::from_value(json!({
        "id": DispatchId::new(), "target_group_id": target, "summary": summary,
        "body": "body", "trigger": "immediate", "auto_deliver": true, "wake_target": true,
        "status": status, "created_at": ts(at), "updated_at": ts(at),
        "issuer_group_id": issuer_group, "issuer_agent_id": issuer_agent,
        "delivered_at": delivered_at.map(ts), "completed_at": completed_at.map(ts),
        "direct_task_id": direct_task_id
    }))
    .unwrap();
    db.create_dispatch(&d).unwrap();
    d
}

fn add_task(
    db: &Store,
    a: &Agent,
    kind: &str,
    status: &str,
    title: &str,
    at: OffsetDateTime,
) -> TaskId {
    let id = TaskId::new();
    let raw = json!({
        "id": id, "group_id": a.group_id, "kind": kind,
        "assignee_agent_id": a.id, "issuer_agent_id": null, "status": status,
        "repair_budget": 1, "repair_count": 0, "title": title, "summary": null,
        "material_ids": [], "verdict": null, "started_at": ts(at),
        "settled_at": null, "created_at": ts(at), "updated_at": ts(at)
    });
    db.0.execute("INSERT INTO tasks(data) VALUES (?)", [raw.to_string()])
        .unwrap();
    id
}

fn add_interaction(
    db: &Store,
    source_group: GroupId,
    holder_group: Option<GroupId>,
    agent: AgentId,
    title: &str,
    at: OffsetDateTime,
) {
    let inter: Interaction = serde_json::from_value(json!({
        "id": InteractionId::new(), "source_group_id": source_group, "source_agent_id": agent,
        "target": "leader", "holder_group_id": holder_group, "route": "escalate",
        "priority": "normal", "title": title, "facts": [], "schema": {"type": "object"},
        "ttl_secs": 600, "expires_at": ts(at + Duration::minutes(10)), "on_timeout": "escalate",
        "status": "pending", "created_at": ts(at), "updated_at": ts(at)
    }))
    .unwrap();
    db.create_interaction(&inter).unwrap();
}

fn add_alert(db: &Store, gid: GroupId, at: OffsetDateTime) {
    let a = InternalAlert {
        id: AlertId::new(),
        kind: AlertKind::ToolCallRepeatedPrefix,
        severity: AlertSeverity::High,
        fingerprint: format!("fp-{}", AlertId::new()),
        state: AlertState::Firing,
        occurrences: 1,
        first_fired_at: at,
        last_fired_at: at,
        last_notified_at: None,
        cooldown_secs: 300,
        resolved_at: None,
        resolve_reason: None,
        source_group_id: Some(gid),
        source_agent_id: None,
        subject_id: None,
        summary: "alert".into(),
        suggested_action: "inspect".into(),
        evidence_json: json!({}),
        routed_agent_id: None,
    };
    db.put_alert(&a).unwrap();
}

fn add_timer(db: &Store, gid: GroupId, aid: AgentId, next_fire_at: OffsetDateTime) {
    let timer = Timer {
        id: TimerId::new(),
        group_id: gid,
        target_agent_id: aid,
        created_by_agent_id: None,
        kind: TimerKind::OneShot,
        prompt: "tick".into(),
        interval_secs: None,
        max_runs: 1,
        run_count: 0,
        quota_deferred_count: 0,
        active_hours: None,
        next_fire_at,
        last_fired_at: None,
        last_deferred_at: None,
        last_defer_reason: None,
        status: TimerStatus::Active,
        created_at: next_fire_at - Duration::minutes(5),
        updated_at: next_fire_at - Duration::minutes(5),
    };
    db.create_timer(&timer).unwrap();
}

#[test]
fn stale_delivered_excluded_and_live_delivered_kept() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();
    let sec = make_group(&db, "Office", &[], now - Duration::hours(1));
    let deputy = make_agent(&db, sec.id, "deputy-a", TurnState::Completed, now);
    db.save_secretary_config(&SecretaryConfig {
        group_id: Some(sec.id),
        alert_on_decide: true,
    })
    .unwrap();

    let stale = make_group(&db, "Stale", &["domain:core"], now - Duration::hours(5));
    add_dispatch(
        &db,
        stale.id,
        Some(sec.id),
        Some(deputy.id),
        "delivered",
        "Ancient dispatch",
        now - Duration::hours(6),
        Some(now - Duration::hours(5)),
        None,
        None,
    );

    let live = make_group(
        &db,
        "Live",
        &["deputy:fallback"],
        now - Duration::minutes(10),
    );
    let _worker = make_agent(&db, live.id, "runner", TurnState::Streaming, now);
    add_dispatch(
        &db,
        live.id,
        Some(sec.id),
        Some(deputy.id),
        "delivered",
        "Fresh delivered work",
        now - Duration::minutes(20),
        Some(now - Duration::minutes(15)),
        None,
        None,
    );

    let linked = make_group(&db, "Linked", &[], now - Duration::hours(4));
    let lw = make_agent(&db, linked.id, "lw", TurnState::Completed, now);
    let tid = add_task(
        &db,
        &lw,
        "repair",
        "repairing",
        "Fix link",
        now - Duration::hours(4),
    );
    add_dispatch(
        &db,
        linked.id,
        None,
        None,
        "delivered",
        "Linked dispatch",
        now - Duration::hours(8),
        Some(now - Duration::hours(8)),
        None,
        Some(tid),
    );

    let dash = db
        .dashboard_in_window(None, DashboardWindow::Hours24)
        .unwrap();
    let init = &dash.command.initiatives;
    assert_eq!(init.active_dispatches, 2);
    assert_eq!(init.queued_dispatches, 0);

    let live_row = init
        .active_groups
        .iter()
        .find(|g| g.title == "Live")
        .unwrap();
    assert_eq!(live_row.status, "working");
    assert_eq!(live_row.active_dispatches, 1);
    assert_eq!(
        live_row.current_focus.as_deref(),
        Some("Fresh delivered work")
    );
    assert_eq!(live_row.current_focus_kind.as_deref(), Some("dispatch"));
    assert_eq!(live_row.deputy_label.as_deref(), Some("@deputy-a"));
    assert_eq!(live_row.domain_label.as_deref(), Some("@deputy-a"));

    assert!(!init.active_groups.iter().any(|g| g.title == "Stale"));
    let stale_row = init
        .idle_groups
        .iter()
        .find(|g| g.title == "Stale")
        .unwrap();
    assert_eq!(stale_row.status, "idle");
    assert_eq!(stale_row.active_dispatches, 0);
    assert_eq!(stale_row.current_focus, None);
    assert_eq!(stale_row.current_focus_kind, None);
    assert_eq!(stale_row.domain_label.as_deref(), Some("core"));
    assert_eq!(stale_row.deputy_label.as_deref(), Some("@deputy-a"));
    assert!(stale_row.last_activity_at.is_some());

    let linked_row = init
        .idle_groups
        .iter()
        .find(|g| g.title == "Linked")
        .unwrap();
    assert_eq!(linked_row.active_dispatches, 1);
    assert_eq!(linked_row.domain_label.as_deref(), Some("Unassigned"));
}

#[test]
fn focus_status_priority_timers_and_idle_split() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();

    let g_dec = make_group(&db, "Decision", &[], now - Duration::minutes(10));
    let a_dec = make_agent(&db, g_dec.id, "a1", TurnState::Streaming, now);
    add_task(
        &db,
        &a_dec,
        "repair",
        "open",
        "Repair task",
        now - Duration::minutes(2),
    );
    add_interaction(
        &db,
        g_dec.id,
        None,
        a_dec.id,
        "Approve plan",
        now - Duration::minutes(1),
    );
    add_alert(&db, g_dec.id, now - Duration::minutes(3));

    let g_alert = make_group(&db, "Alert", &[], now - Duration::minutes(10));
    let a_alert = make_agent(&db, g_alert.id, "a2", TurnState::Streaming, now);
    add_task(
        &db,
        &a_alert,
        "implement",
        "open",
        "Normal task",
        now - Duration::minutes(1),
    );
    add_task(
        &db,
        &a_alert,
        "repair",
        "open",
        "Priority repair",
        now - Duration::minutes(5),
    );
    add_alert(&db, g_alert.id, now - Duration::minutes(2));

    let g_rev = make_group(&db, "Review", &[], now - Duration::minutes(10));
    let a_rev = make_agent(&db, g_rev.id, "a3", TurnState::Completed, now);
    add_task(
        &db,
        &a_rev,
        "implement",
        "submitted",
        "Review me",
        now - Duration::minutes(1),
    );
    add_dispatch(
        &db,
        g_rev.id,
        None,
        None,
        "queued",
        "Queued item",
        now,
        None,
        None,
        None,
    );

    let g_q = make_group(&db, "Queued", &[], now - Duration::minutes(10));
    let a_q = make_agent(&db, g_q.id, "a4", TurnState::Completed, now);
    add_dispatch(
        &db, g_q.id, None, None, "queued", "Run next", now, None, None, None,
    );
    let soon = now + Duration::minutes(15);
    let later = now + Duration::minutes(45);
    add_timer(&db, g_q.id, a_q.id, later);
    add_timer(&db, g_q.id, a_q.id, soon);

    let g_idle = make_group(&db, "Idle", &[], now - Duration::hours(3));
    let a_idle = make_agent(&db, g_idle.id, "a5", TurnState::Completed, now);
    let wake: WakeAlarm = serde_json::from_value(json!({
        "id": WakeId::new(), "group_id": g_idle.id, "agent_id": a_idle.id,
        "wake_at": ts(later), "note": "check", "status": "pending",
        "created_at": ts(now)
    }))
    .unwrap();
    db.create_wake_alarm(&wake).unwrap();

    let dash = db
        .dashboard_in_window(None, DashboardWindow::Hours24)
        .unwrap();
    let init = &dash.command.initiatives;
    let order: Vec<(&str, &str)> = init
        .active_groups
        .iter()
        .map(|g| (g.title.as_str(), g.status.as_str()))
        .collect();
    assert_eq!(
        order,
        vec![
            ("Decision", "decision"),
            ("Alert", "alert"),
            ("Review", "review"),
            ("Queued", "queued"),
        ]
    );
    assert_eq!(
        init.active_groups[0].current_focus.as_deref(),
        Some("Approve plan")
    );
    assert_eq!(
        init.active_groups[0].current_focus_kind.as_deref(),
        Some("decision")
    );
    assert_eq!(init.active_groups[0].pending_decisions, 1);

    assert_eq!(
        init.active_groups[1].current_focus.as_deref(),
        Some("Priority repair")
    );
    assert_eq!(
        init.active_groups[1].current_focus_kind.as_deref(),
        Some("task")
    );

    assert_eq!(
        init.active_groups[2].current_focus.as_deref(),
        Some("Review me")
    );
    assert_eq!(
        init.active_groups[2].current_focus_kind.as_deref(),
        Some("review")
    );

    assert_eq!(
        init.active_groups[3].current_focus.as_deref(),
        Some("Run next")
    );
    assert_eq!(
        init.active_groups[3].current_focus_kind.as_deref(),
        Some("dispatch")
    );
    assert_eq!(
        init.active_groups[3].next_timer_at.as_deref(),
        Some(ts(soon).as_str())
    );

    assert_eq!(init.queued_dispatches, 2);
    assert_eq!(init.active_dispatches, 2);
    assert_eq!(init.active_timers, 3);
    assert_eq!(init.idle_groups_count, 1);
    assert_eq!(init.idle_groups[0].title, "Idle");
    assert_eq!(
        init.idle_groups[0].next_timer_at.as_deref(),
        Some(ts(later).as_str())
    );
}
