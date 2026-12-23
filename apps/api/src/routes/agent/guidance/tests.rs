use super::*;
use crate::bridge::log::tests::test_app;

fn bucket(id: &str, window: &str, remaining_pct: f64) -> QuotaBucket {
    QuotaBucket {
        id: id.into(),
        label: id.into(),
        window: window.into(),
        remaining_pct,
        used_pct: 100.0 - remaining_pct,
        ..Default::default()
    }
}

fn snapshot(codex: Vec<QuotaBucket>, agy: Vec<QuotaBucket>) -> QuotaSnapshot {
    let p = |id: &str, buckets| QuotaProvider {
        id: id.into(),
        label: id.into(),
        status: "ok".into(),
        buckets,
        ..Default::default()
    };
    QuotaSnapshot {
        providers: vec![p("codex", codex), p("antigravity", agy)],
        ..Default::default()
    }
}

fn seed_turn(app: &App, tags: Vec<String>, harness: HarnessKind) -> (GroupId, AgentId, LeaseId) {
    let now = Clock::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let mut db = app.db.blocking_lock();
    let group = super::super::routing::tests::test_group(vec![]);
    let (gid, aid, lid) = (group.id, AgentId::new(), LeaseId::new());
    db.create_group(&group).unwrap();
    let agent = serde_json::from_value(json!({"id": aid, "group_id": gid, "name": "Seat", "tags": tags, "harness": harness, "tier": "standard", "model": "gpt-5.4", "effort": "medium", "turn_state": "streaming", "created_at": now})).unwrap();
    db.create_agent(&agent).unwrap();
    let lease = serde_json::from_value(json!({"id": lid, "agent_id": aid, "group_id": gid, "generation": 0, "harness": harness, "model": "gpt-5.4", "token_hash": lid.to_string(), "charter_rev": 1, "bylaws_rev": 0, "active": true, "started_at": now, "ended_at": null})).unwrap();
    db.issue_lease(lease).unwrap();
    let turn = serde_json::from_value(json!({"id": TurnId::new(), "group_id": gid, "agent_id": aid, "lease_id": lid, "harness": harness, "model": "gpt-5.4", "state": "streaming", "origin": "human", "prompt": "work", "steers": [], "output": "", "tools": [], "tool_count": 0, "usage": TokenUsage::default(), "started_at": now, "ended_at": null})).unwrap();
    db.create_turn(&turn).unwrap();
    (gid, aid, lid)
}

fn q(codex: f64, agy: f64) -> QuotaSnapshot {
    snapshot(
        vec![bucket("c-7d", "7d", codex)],
        vec![bucket("g-w", "weekly", agy)],
    )
}

#[test]
fn weekly_remaining_and_light_pool_balance() {
    let codex_wins = snapshot(
        vec![bucket("c-5h", "5h", 10.0), bucket("c-7d", "7d", 60.0)],
        vec![bucket("g-5h", "5h", 95.0), bucket("g-w", "weekly", 45.0)],
    );
    assert_eq!(weekly_remaining(&codex_wins, "codex"), 60.0);
    assert_eq!(weekly_remaining(&codex_wins, "antigravity"), 45.0);
    assert_eq!(light_pool(&codex_wins)[0], "codex-light");
    assert_eq!(light_pool(&q(50.0, 50.0))[0], "codex-light");
    assert_eq!(light_pool(&q(30.0, 70.0))[0], "agy-light");
}

#[test]
fn submit_guidance_keeps_pricing_without_fatigue_language() {
    let guide = submit_guidance();
    let needles = [
        "1x",
        "~3x",
        "~8x",
        "~25x",
        "codex-light",
        "agy-light",
        "--from-material",
    ];
    for needle in needles {
        assert!(guide.contains(needle), "missing {needle}");
    }
    for needle in [
        "1x scout is strictly reserved for blind exploration",
        "--watch-pr/--watch-ci",
        "PR URL, exact file paths, Material UUID, or API endpoint",
        "Leaders MUST dispatch a single-hop 3x/8x worker directly to completion",
        "extra 25x Leader relay turn",
    ] {
        assert!(guide.contains(needle), "missing {needle}");
    }
    let lower = guide.to_ascii_lowercase();
    for forbidden in ["context is getting heavy", "55%", "retire", "fatigue"] {
        assert!(!lower.contains(forbidden), "unexpected {forbidden}");
    }
}

#[test]
fn high_context_never_triggers_fatigue_steer_for_any_seat() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let (_, _, leaf) = seed_turn(&app, vec![SYSTEM_WORKER.into()], HarnessKind::Codex);
    let (_, _, resident) = seed_turn(
        &app,
        vec![SYSTEM_WORKER.into(), "scout".into(), "read-only".into()],
        HarnessKind::Pi,
    );
    let (_, _, leader) = seed_turn(&app, vec![SYSTEM_LEADER.into()], HarnessKind::Codex);
    let (_, _, deputy) = seed_turn(
        &app,
        vec![SYSTEM_WORKER.into(), "secretary:deputy".into()],
        HarnessKind::Antigravity,
    );
    let db = app.db.blocking_lock();
    let heavy = TokenUsage {
        input: 900_000,
        context_used: 190_000,
        context_limit: 200_000,
        ..Default::default()
    };
    for lid in [leaf, resident, leader, deputy] {
        let mut turn = db.open_turn(lid).unwrap().unwrap();
        turn.usage = heavy.clone();
        db.update_turn(&turn).unwrap();
    }
    let call = |lid, name: &str| record_tool(&db, lid, "read_file", name).unwrap().1;
    for lid in [leaf, resident] {
        for step in 1..=8 {
            assert!(call(lid, &format!("f{step}.rs")).is_none());
        }
        assert!(db.open_turn(lid).unwrap().unwrap().steers.is_empty());
    }
    for lid in [leader, deputy] {
        for step in 1..=3 {
            assert!(call(lid, &format!("n{step}.rs")).is_none());
        }
        assert!(call(lid, "n4.rs").is_some());
        assert!(call(lid, "n5.rs").is_none());
        assert!(call(lid, "n6.rs").is_some());
        let steers = db.open_turn(lid).unwrap().unwrap().steers;
        assert_eq!(steers.len(), 2);
        assert_eq!(steers[0].source_ref.as_deref(), Some("guard:step_budget:4"));
        assert_eq!(steers[1].source_ref.as_deref(), Some("guard:step_budget"));
    }
}

#[test]
fn record_tool_tracks_over_64_and_steers_non_leaf_once_at_step_6() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let (_, _, deputy_lease) = seed_turn(
        &app,
        vec![SYSTEM_WORKER.into(), "secretary:deputy".into()],
        HarnessKind::Codex,
    );
    let (_, _, leaf_lease) = seed_turn(&app, vec![SYSTEM_WORKER.into()], HarnessKind::Codex);
    let db = app.db.blocking_lock();

    let mut steer_hits = 0;
    for step in 1..=70 {
        let (recorded, steer) =
            record_tool(&db, deputy_lease, "read_file", &format!("f{step}.rs")).unwrap();
        assert!(recorded);
        if step == 4 {
            let (_, msg) = steer.unwrap();
            assert!(msg.contains("Pre-reminder"));
            assert!(msg.contains("workshop secretary dispatch"));
            steer_hits += 1;
        } else if step < 6 {
            assert!(steer.is_none());
        } else if step == 6 || (step >= 10 && (step - 10) % 4 == 0) {
            let (_, msg) = steer.unwrap();
            assert!(msg.contains("workshop secretary dispatch"));
            assert!(msg.contains("workshop scout"));
            steer_hits += 1;
        } else {
            assert!(steer.is_none());
        }
    }
    assert_eq!(steer_hits, 18);
    let deputy_turn = db.open_turn(deputy_lease).unwrap().unwrap();
    assert_eq!(deputy_turn.tools.len(), 64);
    assert_eq!(deputy_turn.tool_count, 70);
    assert_eq!(deputy_turn.effective_tool_count(), 70);
    let guard_count = deputy_turn
        .steers
        .iter()
        .filter(|steer| is_guard_steer(steer))
        .count();
    assert_eq!(guard_count, 18);

    for step in 1..=10 {
        let (_, steer) = record_tool(&db, leaf_lease, "read_file", &format!("l{step}.rs")).unwrap();
        assert!(steer.is_none());
    }
    let leaf_turn = db.open_turn(leaf_lease).unwrap().unwrap();
    assert_eq!(leaf_turn.tool_count, 10);
    assert!(leaf_turn.steers.is_empty());
}

#[test]
fn step_budget_reminder_splits_group_leader_and_secretary_seat() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let (_, _, regular_leader) = seed_turn(&app, vec![SYSTEM_LEADER.into()], HarnessKind::Codex);
    let (sec_gid, _, sec_leader) = seed_turn(&app, vec![SYSTEM_LEADER.into()], HarnessKind::Codex);
    let db = app.db.blocking_lock();
    db.save_secretary_config(&SecretaryConfig {
        group_id: Some(sec_gid),
        ..Default::default()
    })
    .unwrap();

    let mut regular_pre = String::new();
    let mut regular_msg = String::new();
    let mut secretary_msg = String::new();
    for step in 1..=6 {
        let reg = record_tool(&db, regular_leader, "read_file", &format!("r{step}.rs"));
        if let Some((_, msg)) = reg.unwrap().1 {
            if step == 4 {
                regular_pre = msg;
            } else {
                regular_msg = msg;
            }
        }
        let sec = record_tool(&db, sec_leader, "read_file", &format!("s{step}.rs"));
        if let Some((_, msg)) = sec.unwrap().1 {
            secretary_msg = msg;
        }
    }
    assert!(regular_pre.contains("Pre-reminder"));
    assert!(regular_pre.contains("Batch"));
    assert!(regular_msg.contains("workshop agent spawn"));
    assert!(regular_msg.contains("workshop scout"));
    assert!(regular_msg.contains("workshop integrate"));
    assert!(regular_msg.contains("<= 5 steps"));
    assert!(regular_msg.contains("known"));
    assert!(regular_msg.contains("single-hop 3x/8x worker directly to completion"));
    assert!(regular_msg.contains("--watch-pr/--watch-ci"));
    assert!(!regular_msg.contains("secretary dispatch"));
    assert!(secretary_msg.contains("workshop secretary dispatch"));
    assert!(secretary_msg.contains("workshop scout"));
    assert!(secretary_msg.contains("workshop integrate"));
}

#[test]
fn dual_pool_balancing_alternates_when_healthy_and_shifts_when_low() {
    let healthy = q(60.0, 40.0);
    let (mut cn, mut an) = (0usize, 0usize);
    for _ in 0..6 {
        let pick = balanced_light_template(&healthy, cn, an);
        assert_ne!(pick, "agy-neon-standard");
        cn += usize::from(pick == "codex-light");
        an += usize::from(pick == "agy-light");
    }
    assert_eq!(pool_state(&healthy), PoolState::BothHealthy);
    assert_eq!((cn, an), (3, 3));
    assert_eq!(recommended_pool(&healthy, 2, 1), "antigravity");
    assert!(routing_hint(&healthy, 2, 1).contains("agy-light"));
    let agy_low = q(60.0, 15.0);
    assert_eq!(pool_state(&agy_low), PoolState::PreferCodex);
    assert_eq!(balanced_light_template(&agy_low, 5, 0), "codex-light");
    assert!(routing_hint(&agy_low, 5, 0).contains("agy low"));
    let codex_low = q(15.0, 60.0);
    assert_eq!(pool_state(&codex_low), PoolState::PreferAgy);
    assert_eq!(balanced_light_template(&codex_low, 0, 5), "agy-light");
    assert!(routing_hint(&codex_low, 0, 5).contains("agy-standard"));
}
