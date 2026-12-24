use crate::dashboard::usage::quota_weight;
use crate::store::Store;
use serde_json::json;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::*;

fn ts(at: OffsetDateTime) -> String {
    at.format(&Rfc3339).unwrap()
}

fn make_group(db: &Store, title: &str, status: GroupStatus, now: OffsetDateTime) -> Group {
    let g: Group = serde_json::from_value(json!({
        "id": GroupId::new(), "title": title, "status": status,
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
    tags: &[&str],
    harness: HarnessKind,
    model: &str,
    tier: Tier,
    state: TurnState,
    now: OffsetDateTime,
) -> Agent {
    let a: Agent = serde_json::from_value(json!({
        "id": AgentId::new(), "group_id": gid, "name": name, "tags": tags,
        "harness": harness, "tier": tier, "model": model, "effort": "medium",
        "turn_state": state, "created_at": ts(now)
    }))
    .unwrap();
    db.create_agent(&a).unwrap();
    a
}

fn add_turn(
    db: &mut Store,
    a: &Agent,
    generation: u64,
    input: u64,
    output: u64,
    now: OffsetDateTime,
) {
    let start = now - Duration::minutes(5);
    let lid = LeaseId::new();
    db.issue_lease(Lease {
        id: lid,
        agent_id: a.id,
        group_id: a.group_id,
        generation,
        harness: a.harness,
        model: a.model.clone(),
        token_hash: lid.to_string(),
        thread_ref: None,
        charter_rev: 0,
        bylaws_rev: 0,
        active: false,
        started_at: start,
        ended_at: Some(now),
    })
    .unwrap();
    let t: Turn = serde_json::from_value(json!({
        "id": TurnId::new(), "group_id": a.group_id, "agent_id": a.id, "lease_id": lid,
        "harness": a.harness, "model": a.model, "state": "completed", "origin": "system",
        "source_label": "Operator", "prompt": "", "steers": [], "output": "", "tools": [],
        "tool_outputs": [], "tool_count": 0, "stdout_bytes": 0,
        "usage": { "input": input, "cached": 0, "output": output, "total": input + output },
        "started_at": ts(start), "ended_at": ts(now), "ops_summary": { "total_ops": 0, "edit_ops": 0 }
    }))
    .unwrap();
    db.create_turn(&t).unwrap();
}

fn add_task(db: &Store, a: &Agent, status: TaskStatus, now: OffsetDateTime) {
    let settled = (status == TaskStatus::Settled).then(|| ts(now));
    let raw = json!({
        "id": TaskId::new(), "group_id": a.group_id, "kind": "implement",
        "assignee_agent_id": a.id, "issuer_agent_id": null, "status": status,
        "repair_budget": 1, "repair_count": 0, "title": "work", "summary": null,
        "material_ids": [], "verdict": null, "started_at": ts(now),
        "settled_at": settled, "created_at": ts(now), "updated_at": ts(now)
    });
    db.0.execute("INSERT INTO tasks(data) VALUES (?)", [raw.to_string()])
        .unwrap();
}

fn add_alert(
    db: &Store,
    kind: AlertKind,
    severity: AlertSeverity,
    state: AlertState,
    occurrences: u64,
    gid: GroupId,
    rid: AgentId,
    last_at: OffsetDateTime,
    resolved_at: Option<OffsetDateTime>,
    summary: &str,
) {
    let a = InternalAlert {
        id: AlertId::new(),
        kind,
        severity,
        fingerprint: format!("fp-{}", AlertId::new()),
        state,
        occurrences,
        first_fired_at: last_at - Duration::minutes(1),
        last_fired_at: last_at,
        last_notified_at: None,
        cooldown_secs: 300,
        resolved_at,
        resolve_reason: None,
        source_group_id: Some(gid),
        source_agent_id: None,
        subject_id: None,
        summary: summary.into(),
        suggested_action: "inspect".into(),
        evidence_json: json!({}),
        routed_agent_id: Some(rid),
    };
    db.put_alert(&a).unwrap();
}

#[test]
fn quota_weight_covers_extended_models() {
    assert_eq!(quota_weight(None, Some("claude-opus-4"), None, None), 25.0);
    assert_eq!(quota_weight(None, Some("claude-sonnet-4"), None, None), 8.0);
    assert_eq!(quota_weight(None, Some("gpt-5"), None, None), 3.0);
    assert_eq!(quota_weight(None, Some("gpt-5-mini"), None, None), 1.0);
    assert_eq!(
        quota_weight(None, Some("gemini-2.5-flash"), None, None),
        1.0
    );
    assert_eq!(quota_weight(None, Some("model-lite"), None, None), 1.0);
    assert_eq!(quota_weight(None, Some("deepseek-r1"), None, None), 1.0);
    assert_eq!(quota_weight(None, Some("astra"), None, None), 25.0);
}

#[test]
fn exact_quota_effective_weight_roles_tasks_and_command_summary() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();
    let mut sec = make_group(&db, "Sec", GroupStatus::Active, now);
    let mut team = make_group(&db, "Team", GroupStatus::Active, now);
    let _dormant = make_group(&db, "Dormant", GroupStatus::Active, now);
    let archived = make_group(&db, "Archived", GroupStatus::Archived, now);
    let chief = make_agent(
        &db,
        sec.id,
        "Chief",
        &[SYSTEM_LEADER],
        HarnessKind::Antigravity,
        "gemini-4-neon-high",
        Tier::Heavy,
        TurnState::Streaming,
        now,
    );
    let envoy = make_agent(
        &db,
        sec.id,
        "Envoy",
        &["secretary:envoy"],
        HarnessKind::Antigravity,
        "gemini-helium-medium",
        Tier::Light,
        TurnState::Completed,
        now,
    );
    let lead = make_agent(
        &db,
        team.id,
        "Lead",
        &[],
        HarnessKind::Codex,
        "gpt-6.2-sol",
        Tier::Light,
        TurnState::Completed,
        now,
    );
    let worker = make_agent(
        &db,
        team.id,
        "Worker",
        &[SYSTEM_WORKER],
        HarnessKind::Codex,
        "gpt-6.2-sol",
        Tier::Light,
        TurnState::Completed,
        now,
    );
    sec.leader_agent_id = Some(chief.id);
    team.leader_agent_id = Some(lead.id);
    db.update_group(&sec).unwrap();
    db.update_group(&team).unwrap();
    let lid = LeaseId::new();
    db.issue_lease(Lease {
        id: lid,
        agent_id: worker.id,
        group_id: team.id,
        generation: 10,
        harness: worker.harness,
        model: worker.model.clone(),
        token_hash: lid.to_string(),
        thread_ref: None,
        charter_rev: 0,
        bylaws_rev: 0,
        active: true,
        started_at: now,
        ended_at: None,
    })
    .unwrap();
    let mut live = worker.clone();
    live.active_lease = Some(lid);
    db.update_agent(&live).unwrap();
    db.save_secretary_config(&SecretaryConfig {
        group_id: Some(sec.id),
        alert_on_decide: true,
    })
    .unwrap();

    add_turn(&mut db, &chief, 1, 80, 20, now);
    add_turn(&mut db, &worker, 1, 90, 10, now);
    add_turn(&mut db, &envoy, 1, 0, 0, now);
    add_turn(&mut db, &lead, 1, 0, 0, now);
    let envoy_lid = db
        .get_agent(envoy.id)
        .unwrap()
        .unwrap()
        .active_lease
        .unwrap();
    db.deactivate_lease(envoy_lid).unwrap();
    let mut lead_err = db.get_agent(lead.id).unwrap().unwrap();
    lead_err.turn_state = TurnState::Failed;
    db.update_agent(&lead_err).unwrap();

    for status in [
        TaskStatus::Open,
        TaskStatus::Submitted,
        TaskStatus::Verified,
        TaskStatus::Settled,
        TaskStatus::Rejected,
        TaskStatus::Cancelled,
        TaskStatus::Open,
    ] {
        add_task(&db, &worker, status, now);
    }
    let ghost = make_agent(
        &db,
        archived.id,
        "Ghost",
        &[SYSTEM_WORKER],
        HarnessKind::Pi,
        "deepseek-flash",
        Tier::Micro,
        TurnState::Streaming,
        now,
    );
    add_task(&db, &ghost, TaskStatus::Open, now);

    let d: Dispatch = serde_json::from_value(json!({
        "id": DispatchId::new(), "target_group_id": team.id, "summary": "Ship command",
        "body": "go", "trigger": "immediate", "auto_deliver": true, "wake_target": true,
        "status": "queued", "created_at": ts(now), "updated_at": ts(now),
        "issuer_group_id": sec.id, "issuer_agent_id": chief.id
    }))
    .unwrap();
    db.create_dispatch(&d).unwrap();
    let inter: Interaction = serde_json::from_value(json!({
        "id": InteractionId::new(), "source_group_id": team.id, "source_agent_id": lead.id,
        "target": "leader", "holder_group_id": sec.id, "route": "escalate", "priority": "normal",
        "title": "Need approval", "facts": [], "schema": {"type": "object"}, "ttl_secs": 600,
        "expires_at": ts(now + Duration::minutes(10)), "on_timeout": "escalate",
        "status": "pending", "created_at": ts(now), "updated_at": ts(now)
    }))
    .unwrap();
    db.create_interaction(&inter).unwrap();

    for i in 0..9 {
        let sev = if i == 0 {
            AlertSeverity::High
        } else {
            AlertSeverity::Warn
        };
        let kind = if i < 2 {
            AlertKind::ToolCallRepeatedPrefix
        } else {
            AlertKind::ToolCallOversizedArgs
        };
        add_alert(
            &db,
            kind,
            sev,
            AlertState::Firing,
            3,
            team.id,
            envoy.id,
            now - Duration::minutes(i),
            None,
            &format!("a-{i}"),
        );
    }
    add_alert(
        &db,
        AlertKind::ToolCallRepeatedPrefix,
        AlertSeverity::Warn,
        AlertState::Resolved,
        4,
        team.id,
        envoy.id,
        now - Duration::hours(2),
        Some(now - Duration::hours(1)),
        "res",
    );
    add_alert(
        &db,
        AlertKind::ToolCallRepeatedPrefix,
        AlertSeverity::Warn,
        AlertState::Resolved,
        5,
        team.id,
        envoy.id,
        now - Duration::hours(40),
        Some(now - Duration::hours(39)),
        "old",
    );

    let dash = db
        .dashboard_in_window(None, DashboardWindow::Hours24)
        .unwrap();
    let sec_b = dash
        .usage
        .by_group
        .iter()
        .find(|b| b.key == sec.id.to_string())
        .unwrap();
    let team_b = dash
        .usage
        .by_group
        .iter()
        .find(|b| b.key == team.id.to_string())
        .unwrap();
    assert_eq!(
        (sec_b.weighted_quota_units, sec_b.effective_weight),
        (2500, 25.0)
    );
    assert_eq!(
        (team_b.weighted_quota_units, team_b.effective_weight),
        (300, 3.0)
    );
    assert_eq!(
        (dash.usage.billable_tokens, dash.usage.exact_quota_units),
        (200, 2800)
    );
    assert_eq!(dash.efficiency.coordination_quota_share, 0.8929);
    assert_eq!(dash.efficiency.exec_tokens_per_completed_task, 50);

    let role_keys: Vec<&str> = dash.usage.by_role.iter().map(|b| b.key.as_str()).collect();
    for expected in ["chief", "deputy", "leader", "worker"] {
        assert!(role_keys.contains(&expected), "missing role {expected}");
    }
    assert_eq!((dash.fleet.working_agents, dash.fleet.idle_agents), (2, 1));
    assert_eq!(
        (
            dash.quality.active_open_tasks,
            dash.quality.awaiting_review_tasks,
            dash.quality.verified_tasks,
            dash.quality.rejected_tasks,
            dash.quality.cancelled_tasks
        ),
        (3, 1, 1, 1, 1)
    );
    assert_eq!(dash.quality.terminal_settlement_rate, 0.3333);
    assert_eq!(
        (
            dash.operations.repeated_prefix_alerts_24h,
            dash.operations.firing_prefix_alerts
        ),
        (3, 2)
    );

    let alerts = &dash.command.alerts;
    assert_eq!(
        (alerts.firing_total, alerts.firing_high, alerts.firing_warn),
        (9, 1, 8)
    );
    assert_eq!(
        (alerts.resolved_window, alerts.suppressed_occurrences_window),
        (1, 21)
    );
    assert_eq!(alerts.recent_firing.len(), 8);
    assert_eq!(alerts.recent_firing[0].severity, "high");
    assert_eq!(alerts.by_deputy.len(), 1);
    assert_eq!(
        (
            alerts.by_deputy[0].firing_count,
            alerts.by_deputy[0].high_count,
            alerts.by_deputy[0].resolved_window
        ),
        (9, 1, 1)
    );

    let init = &dash.command.initiatives;
    assert_eq!((init.pending_interactions, init.active_dispatches), (1, 1));
    let titles: Vec<&str> = init
        .active_groups
        .iter()
        .map(|g| g.title.as_str())
        .collect();
    assert_eq!(titles, ["Team", "Sec"]);
    assert_eq!(
        init.active_groups[0].latest_dispatch_summary.as_deref(),
        Some("Ship command")
    );
    assert!(init.active_groups[1].is_secretary);
}
