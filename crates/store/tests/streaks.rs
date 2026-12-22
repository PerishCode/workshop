use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::*;
use workshop_store::*;

fn make_store() -> (tempfile::TempDir, Store, Group, OffsetDateTime) {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();
    let created = (now - Duration::hours(1)).format(&Rfc3339).unwrap();
    let updated = now.format(&Rfc3339).unwrap();
    let g: Group = serde_json::from_value(serde_json::json!({
        "id": GroupId::new(), "title": "Beta", "status": "active",
        "created_at": created, "updated_at": updated
    }))
    .unwrap();
    db.create_group(&g).unwrap();
    (dir, db, g, now)
}

fn make_agent(
    g: GroupId,
    name: &str,
    leader: bool,
    tier: Tier,
    h: HarnessKind,
    s: TurnState,
) -> Agent {
    let tag = if leader { SYSTEM_LEADER } else { SYSTEM_WORKER };
    let now = OffsetDateTime::now_utc().format(&Rfc3339).unwrap();
    serde_json::from_value(serde_json::json!({
        "id": AgentId::new(), "group_id": g, "name": name, "tags": [tag], "harness": h,
        "tier": tier, "model": "test-model", "effort": "medium", "turn_state": s, "created_at": now
    }))
    .unwrap()
}

fn make_lease(agent_id: AgentId, group_id: GroupId) -> Lease {
    let now = OffsetDateTime::now_utc().format(&Rfc3339).unwrap();
    serde_json::from_value(serde_json::json!({
        "id": LeaseId::new(), "agent_id": agent_id, "group_id": group_id,
        "generation": 1, "harness": "codex", "model": "test-model",
        "token_hash": "digest", "active": true, "started_at": now, "ended_at": null
    }))
    .unwrap()
}

fn make_turn(
    g: GroupId,
    a: AgentId,
    l: LeaseId,
    h: HarnessKind,
    s: TurnState,
    t0: OffsetDateTime,
    t1: Option<OffsetDateTime>,
    total: u64,
    ops: Option<TurnOpsSummary>,
) -> Turn {
    let usage = TokenUsage {
        input: total / 2,
        output: total - total / 2,
        total,
        ..Default::default()
    };
    serde_json::from_value(serde_json::json!({
        "id": TurnId::new(), "group_id": g, "agent_id": a, "lease_id": l,
        "template_id": null, "harness": h, "model": "test-model", "state": s,
        "origin": "human", "usage": usage, "started_at": t0.format(&Rfc3339).unwrap(),
        "ended_at": t1.map(|t| t.format(&Rfc3339).unwrap()), "ops_summary": ops, "error": null
    }))
    .unwrap()
}

fn streak(cat: &str, ops: u64, serial_waves: u64, duration_ms: u64) -> TurnStreak {
    TurnStreak {
        category: cat.into(),
        ops,
        serial_waves,
        duration_ms,
    }
}

fn ops_sum(total_ops: u64, edit_ops: u64, streaks: Vec<TurnStreak>) -> Option<TurnOpsSummary> {
    Some(TurnOpsSummary {
        total_ops,
        edit_ops,
        streaks,
    })
}

fn insert_tool_event(
    dir: &tempfile::TempDir,
    group_id: GroupId,
    lease_id: LeaseId,
    at: OffsetDateTime,
    tool: &str,
    detail: &str,
) {
    let conn = rusqlite::Connection::open(dir.path().join("state")).unwrap();
    let stamp = serde_json::to_string(&at.format(&Rfc3339).unwrap()).unwrap();
    let payload = serde_json::to_string(&EventPayload::ToolActivity {
        lease_id,
        tool: tool.into(),
        detail: detail.into(),
    })
    .unwrap();
    conn.execute(
        "INSERT INTO events(group_id,at,payload) VALUES (?,?,?)",
        rusqlite::params![group_id.to_string(), stamp, payload],
    )
    .unwrap();
}

#[test]
fn role_tier_attribution_leader_edits_and_quality_waste() {
    let (_dir, mut db, g, now) = make_store();
    let (ag, cx, ok, uk) = (
        HarnessKind::Antigravity,
        HarnessKind::Codex,
        TurnState::Completed,
        TurnState::Unknown,
    );
    let leader = make_agent(g.id, "Leader", true, Tier::Heavy, ag, ok);
    let w_std = make_agent(g.id, "W1", false, Tier::Standard, cx, ok);
    let w_light = make_agent(g.id, "W2", false, Tier::Light, cx, uk);
    for a in [&leader, &w_std, &w_light] {
        db.create_agent(a).unwrap();
    }
    let l1 = db.issue_lease(make_lease(leader.id, g.id)).unwrap();
    let l2 = db.issue_lease(make_lease(w_std.id, g.id)).unwrap();
    let l3 = db.issue_lease(make_lease(w_light.id, g.id)).unwrap();
    let s1 = ops_sum(
        4,
        3,
        vec![streak("edit", 3, 2, 8000), streak("read", 1, 1, 2000)],
    );
    let s2 = ops_sum(
        2,
        1,
        vec![streak("edit", 1, 1, 2000), streak("verify", 1, 1, 3000)],
    );
    let s3 = ops_sum(2, 0, vec![streak("shell", 2, 2, 5000)]);
    let (m20, m10, m5) = (
        now - Duration::seconds(20),
        now - Duration::seconds(10),
        now - Duration::seconds(5),
    );
    for t in [
        make_turn(g.id, leader.id, l1.id, ag, ok, m20, Some(m10), 1000, s1),
        make_turn(g.id, w_std.id, l2.id, cx, ok, m10, Some(m5), 600, s2),
        make_turn(g.id, w_light.id, l3.id, cx, uk, m5, Some(now), 400, s3),
    ] {
        db.create_turn(&t).unwrap();
    }
    let d = db.dashboard(Some(g.id)).unwrap();
    assert_eq!(
        (d.usage.avg_tokens_per_step, d.usage.by_role.len()),
        (2000 / 8, 2)
    );
    let (r0, r1) = (&d.usage.by_role[0], &d.usage.by_role[1]);
    assert_eq!(
        (
            r0.key.as_str(),
            r0.completed_turns,
            r0.ended_turns,
            r0.success_rate
        ),
        ("leader", 1, 1, 1.0)
    );
    assert_eq!(
        (
            r1.key.as_str(),
            r1.completed_turns,
            r1.ended_turns,
            r1.success_rate
        ),
        ("worker", 1, 2, 0.5)
    );
    let tiers: Vec<&str> = d.usage.by_tier.iter().map(|b| b.key.as_str()).collect();
    assert_eq!(tiers, vec!["heavy", "standard", "light"]);
    let cb = d
        .usage
        .by_harness
        .iter()
        .find(|b| b.key == "codex")
        .unwrap();
    assert_eq!(
        (cb.completed_turns, cb.ended_turns, cb.success_rate),
        (1, 2, 0.5)
    );
    assert_eq!(
        (
            d.efficiency.leader_direct_edits,
            d.efficiency.total_edits,
            d.efficiency.leader_edit_ratio
        ),
        (3, 4, 0.75)
    );
    let q = &d.quality;
    assert_eq!(
        (
            q.completed_turns,
            q.unknown_turns,
            q.wasted_ms,
            q.wasted_tokens,
            q.wasted_time_ratio
        ),
        (2, 1, 5000, 400, 0.25)
    );
}

#[test]
fn operation_streaks_classification_waves_buckets_and_fallback() {
    let (dir, mut db, g, now) = make_store();
    let (cx, ok) = (HarnessKind::Codex, TurnState::Completed);
    let w = make_agent(g.id, "Runner", false, Tier::Standard, cx, ok);
    db.create_agent(&w).unwrap();
    let lease = db.issue_lease(make_lease(w.id, g.id)).unwrap();
    let (start, end) = (now - Duration::seconds(40), now - Duration::seconds(10));
    db.create_turn(&make_turn(
        g.id,
        w.id,
        lease.id,
        cx,
        ok,
        start,
        Some(end),
        900,
        None,
    ))
    .unwrap();
    let ev = |ms, tool, d: &str| {
        insert_tool_event(
            &dir,
            g.id,
            lease.id,
            start + Duration::milliseconds(ms),
            tool,
            d,
        )
    };
    for (ms, tool, d) in [
        (100, "inbox", "ignored"),
        (200, "invoke_subagent", "delegation_blocked"),
        (300, "warning", "slow"),
        (400, "reroute", "a->b"),
        (10_000, "run_command", "cd /tmp/workshop && cargo test"),
        (12_000, "commandExecution", "workshop board post"),
        (13_000, "shell", "git status"),
        (14_000, "exec", "ls -la"),
        (15_000, "exec", "pwd"),
        (16_000, "custom_tool", "ping"),
    ] {
        ev(ms, tool, d);
    }
    let mut t_ms = 1000;
    for i in 0..7 {
        t_ms += if i % 2 == 1 { 200 } else { 800 };
        ev(t_ms, "read_file", &format!("f{i}.rs"));
    }
    let ps = vec![
        streak("edit", 4, 3, 4000),
        streak("verify", 2, 1, 500),
        streak("git", 2, 2, 500),
    ];
    db.create_turn(&make_turn(
        g.id,
        w.id,
        lease.id,
        cx,
        ok,
        now - Duration::seconds(5),
        Some(now),
        400,
        ops_sum(8, 4, ps),
    ))
    .unwrap();
    db.create_turn(&make_turn(
        g.id,
        w.id,
        lease.id,
        cx,
        ok,
        now - Duration::seconds(8),
        Some(now - Duration::seconds(6)),
        200,
        ops_sum(2, 0, vec![streak("orchestrate", 2, 1, 1500)]),
    ))
    .unwrap();
    let dash = db.dashboard(Some(g.id)).unwrap();
    let ops = &dash.operations;
    assert_eq!(
        (ops.total_ops, ops.total_streaks, ops.total_duration_ms),
        (23, 10, 30_700)
    );
    let labels: Vec<&str> = ops.buckets.iter().map(|b| b.bucket.as_str()).collect();
    let counts: Vec<u64> = ops.buckets.iter().map(|b| b.streaks).collect();
    assert_eq!(
        (labels, counts, ops.buckets[3].ops),
        (vec!["1", "2-3", "4-6", "7+"], vec![4, 4, 1, 1], 7)
    );
    let r = |n: f64, d: f64| (n / d * 10000.0).round() / 10000.0;
    assert_eq!(
        (ops.ge4_ops_ratio, ops.ge4_duration_ratio),
        (r(11.0, 23.0), r(12_200.0, 30_700.0))
    );
    assert_eq!(
        (ops.avg_serial_waves, ops.serial_streak_ops_ratio),
        (2.17, r(11.0, 23.0))
    );
    let rc = &ops.by_category[1];
    assert_eq!(
        (
            ops.by_category[0].category.as_str(),
            rc.category.as_str(),
            rc.streak_ge3_ops
        ),
        ("other", "read", 7)
    );
    assert_eq!((rc.streak_ge3_ops_ratio, rc.avg_serial_waves), (1.0, 4.0));
    let ts = &ops.top_streaks;
    assert_eq!(ts.len(), 5);
    let top: Vec<(&str, u64)> = ts
        .iter()
        .map(|s| (s.category.as_str(), s.duration_ms))
        .collect();
    assert_eq!(
        top[..4],
        [
            ("read", 8200),
            ("edit", 4000),
            ("shell", 2000),
            ("orchestrate", 1500)
        ]
    );
    assert_eq!(
        (ts[0].ops, ts[0].serial_waves, ts[4].duration_ms),
        (7, 4, 500)
    );
    let direct = db.summarize_turn_ops(lease.id, start, end).unwrap();
    let d0 = &direct.streaks[0];
    assert_eq!(
        (
            direct.total_ops,
            direct.edit_ops,
            d0.category.as_str(),
            d0.ops,
            d0.serial_waves
        ),
        (13, 0, "read", 7, 4)
    );
}

fn done_turn(
    g: GroupId,
    a: AgentId,
    l: LeaseId,
    start: OffsetDateTime,
    secs: i64,
    ctx: u64,
    ops: Option<TurnOpsSummary>,
) -> Turn {
    let mut t = make_turn(
        g,
        a,
        l,
        HarnessKind::Codex,
        TurnState::Completed,
        start,
        Some(start + Duration::seconds(secs)),
        400,
        ops,
    );
    t.usage.context_used = ctx;
    t
}

#[test]
fn leader_tool_streak_alerts_and_compact_recovery_overhead() {
    let (dir, mut db, g, now) = make_store();
    let (c, ok) = (HarnessKind::Codex, TurnState::Completed);
    let leader = make_agent(g.id, "Leader", true, Tier::Heavy, c, ok);
    let worker = make_agent(g.id, "Worker", false, Tier::Standard, c, ok);
    db.create_agent(&leader).unwrap();
    db.create_agent(&worker).unwrap();
    let ll = db.issue_lease(make_lease(leader.id, g.id)).unwrap();
    let wl = db.issue_lease(make_lease(worker.id, g.id)).unwrap();
    let mk_ops = |r: u64, c2: &str, n2: u64| {
        let ed = if c2 == "edit" { n2 } else { 0 };
        ops_sum(
            r + n2,
            ed,
            vec![streak("read", r, 1, 1000), streak(c2, n2, 1, 1000)],
        )
    };
    let mut lids = Vec::new();
    for (m, secs, ctx, r, c2, n2) in [
        (40, 60, 160_000, 2, "edit", 5),
        (30, 60, 32_000, 4, "shell", 1),
        (20, 120, 48_000, 5, "edit", 3),
        (15, 60, 50_000, 3, "edit", 3),
    ] {
        let t = done_turn(
            g.id,
            leader.id,
            ll.id,
            now - Duration::minutes(m),
            secs,
            ctx,
            mk_ops(r, c2, n2),
        );
        lids.push(t.id);
        db.create_turn(&t).unwrap();
    }
    let ws = now - Duration::minutes(12);
    db.create_turn(&done_turn(g.id, worker.id, wl.id, ws, 20, 0, None))
        .unwrap();
    for (s, tool, d) in [
        (1, "read_file", "pre.rs"),
        (2, "contextCompaction", "auto"),
        (3, "read_file", "r1.rs"),
        (4, "read_file", "r2.rs"),
    ] {
        insert_tool_event(&dir, g.id, wl.id, ws + Duration::seconds(s), tool, d);
    }
    let mut w_cmd = done_turn(
        g.id,
        worker.id,
        wl.id,
        now - Duration::minutes(8),
        60,
        0,
        ops_sum(0, 0, vec![]),
    );
    w_cmd.prompt = "/compact keep summary".into();
    let w_after = done_turn(
        g.id,
        worker.id,
        wl.id,
        now - Duration::minutes(5),
        60,
        0,
        ops_sum(
            10,
            4,
            vec![streak("read", 6, 2, 2000), streak("edit", 4, 1, 1000)],
        ),
    );
    db.create_turn(&w_cmd).unwrap();
    db.create_turn(&w_after).unwrap();
    let dash = db.dashboard(Some(g.id)).unwrap();
    let a = &dash.leader_tool_streak_alerts;
    assert_eq!(
        (
            a.tool_budget,
            a.over_budget_turns,
            a.read_heavy_turns,
            a.recent.len()
        ),
        (6, 2, 2, 3)
    );
    assert_eq!(
        (
            a.recent[0].turn_id,
            a.recent[0].tool_calls,
            a.recent[0].read_calls
        ),
        (lids[2], 8, 5)
    );
    assert_eq!(
        (a.recent[1].turn_id, a.recent[2].turn_id),
        (lids[1], lids[0])
    );
    let comp = &dash.compact_recovery_overhead;
    assert_eq!(
        (
            comp.compact_count,
            comp.recovery_read_calls,
            comp.total_read_calls
        ),
        (3, 12, 23)
    );
    assert_eq!(
        comp.recovery_read_ratio,
        (12.0_f64 / 23.0 * 10000.0).round() / 10000.0
    );
}
