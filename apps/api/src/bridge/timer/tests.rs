use super::*;
use crate::bridge::log::tests::test_app;
use time::{Duration, format_description::well_known::Rfc3339};

fn ts(raw: &str) -> Clock {
    Clock::parse(raw, &Rfc3339).unwrap()
}

fn seed_pair(db: &Store, harness: HarnessKind) -> (GroupId, AgentId, AgentId) {
    let now = ts("2026-12-24T04:00:00Z");
    let gid = GroupId::new();
    let group: Group = serde_json::from_value(json!({
        "id": gid, "title": "TimerGroup", "status": "active",
        "created_at": now.format(&Rfc3339).unwrap(),
        "updated_at": now.format(&Rfc3339).unwrap()
    }))
    .unwrap();
    db.create_group(&group).unwrap();
    let lead = AgentId::new();
    let worker = AgentId::new();
    for (id, name, tag) in [
        (lead, "Leader", SYSTEM_LEADER),
        (worker, "Leaf", SYSTEM_WORKER),
    ] {
        let agent: Agent = serde_json::from_value(json!({
            "id": id, "group_id": gid, "name": name, "tags": [tag],
            "harness": harness, "tier": "standard", "model": "mock",
            "effort": "medium", "turn_state": "completed",
            "created_at": now.format(&Rfc3339).unwrap()
        }))
        .unwrap();
        db.create_agent(&agent).unwrap();
    }
    (gid, lead, worker)
}

fn make_timer(
    gid: GroupId,
    target: AgentId,
    kind: TimerKind,
    interval_secs: Option<u64>,
    max_runs: u32,
    fire_at: Clock,
    active_hours: Option<ActiveHours>,
) -> Timer {
    Timer {
        id: TimerId::new(),
        group_id: gid,
        target_agent_id: target,
        created_by_agent_id: Some(target),
        kind,
        prompt: "verify rollout".into(),
        interval_secs,
        max_runs,
        run_count: 0,
        quota_deferred_count: 0,
        active_hours,
        next_fire_at: fire_at,
        last_fired_at: None,
        last_deferred_at: None,
        last_defer_reason: None,
        status: TimerStatus::Active,
        created_at: fire_at - Duration::minutes(1),
        updated_at: fire_at - Duration::minutes(1),
    }
}

fn quota_snap(agy: f64, codex: f64) -> QuotaSnapshot {
    let provider = |id: &str, pct: f64| QuotaProvider {
        id: id.into(),
        status: "ok".into(),
        buckets: vec![QuotaBucket {
            remaining_pct: pct,
            ..Default::default()
        }],
        ..Default::default()
    };
    QuotaSnapshot {
        providers: vec![provider("antigravity", agy), provider("codex", codex)],
        ..Default::default()
    }
}

#[tokio::test]
async fn quota_floor_defers_without_burning_run_and_healthy_fires_target_only() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let now = ts("2026-12-24T04:00:00Z");
    let (gid, lead, worker) = {
        let db = app.db.lock().await;
        seed_pair(&db, HarnessKind::Codex)
    };
    let timer = make_timer(gid, lead, TimerKind::OneShot, None, 1, now, None);
    app.db.lock().await.create_timer(&timer).unwrap();
    app.quota.set_snapshot(quota_snap(80.0, 12.5)).await;
    assert_eq!(tick_at(&app, now).await, 0);
    let deferred = app.db.lock().await.get_timer(timer.id).unwrap().unwrap();
    assert_eq!(deferred.status, TimerStatus::Active);
    assert_eq!(deferred.run_count, 0);
    assert_eq!(deferred.quota_deferred_count, 1);
    assert_eq!(deferred.next_fire_at, now + Duration::seconds(600));
    assert!(
        deferred
            .last_defer_reason
            .as_deref()
            .unwrap()
            .contains("quota_deferred")
    );
    assert!(app.db.lock().await.list_posts(gid, 0).unwrap().is_empty());
    let later = deferred.next_fire_at;
    app.quota.set_snapshot(quota_snap(80.0, 45.0)).await;
    assert_eq!(tick_at(&app, later).await, 1);
    let fired = app.db.lock().await.get_timer(timer.id).unwrap().unwrap();
    assert_eq!(fired.status, TimerStatus::Completed);
    assert_eq!(fired.run_count, 1);
    assert_eq!(fired.last_fired_at, Some(later));
    let posts = app.db.lock().await.list_posts(gid, 0).unwrap();
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].origin, PostOrigin::System);
    assert_eq!(posts[0].system_event.as_deref(), Some("timer_fired"));
    assert_eq!(posts[0].woke_agent_ids, vec![lead]);
    assert!(!posts[0].woke_agent_ids.contains(&worker));
    assert!(
        posts[0]
            .body
            .contains(&format!("timer_id=\"{}\"", timer.id))
    );
    assert!(posts[0].body.contains("run=\"1/1\""));
    assert!(posts[0].body.contains("kind=\"one_shot\""));
}

#[tokio::test]
async fn active_hours_defers_and_retired_target_expires_timer() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let outside = ts("2026-12-24T15:00:00Z");
    let window = ActiveHours::parse("09:00-22:00+08:00").unwrap();
    let (gid, lead, _) = {
        let db = app.db.lock().await;
        seed_pair(&db, HarnessKind::Antigravity)
    };
    let timer = make_timer(
        gid,
        lead,
        TimerKind::Recurring,
        Some(600),
        3,
        outside,
        Some(window),
    );
    app.db.lock().await.create_timer(&timer).unwrap();
    assert_eq!(tick_at(&app, outside).await, 0);
    let shifted = app.db.lock().await.get_timer(timer.id).unwrap().unwrap();
    assert_eq!(shifted.run_count, 0);
    assert_eq!(shifted.next_fire_at, ts("2026-12-25T01:00:00Z"));
    {
        let db = app.db.lock().await;
        let mut agent = db.get_agent(lead).unwrap().unwrap();
        agent.retired_at = Some(ts("2026-12-25T00:00:00Z"));
        db.update_agent(&agent).unwrap();
    }
    assert_eq!(tick_at(&app, ts("2026-12-25T01:00:00Z")).await, 0);
    let expired = app.db.lock().await.get_timer(timer.id).unwrap().unwrap();
    assert_eq!(expired.status, TimerStatus::Expired);
}

#[tokio::test]
async fn recurring_timer_completes_at_max_runs() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let now = ts("2026-12-24T04:00:00Z");
    let (gid, lead, _) = {
        let db = app.db.lock().await;
        seed_pair(&db, HarnessKind::Codex)
    };
    let timer = make_timer(gid, lead, TimerKind::Recurring, Some(600), 2, now, None);
    app.db.lock().await.create_timer(&timer).unwrap();
    assert_eq!(tick_at(&app, now).await, 1);
    let mid = app.db.lock().await.get_timer(timer.id).unwrap().unwrap();
    assert_eq!(mid.status, TimerStatus::Active);
    assert_eq!(mid.run_count, 1);
    assert_eq!(mid.next_fire_at, now + Duration::seconds(600));
    assert_eq!(tick_at(&app, mid.next_fire_at).await, 1);
    let done = app.db.lock().await.get_timer(timer.id).unwrap().unwrap();
    assert_eq!(done.status, TimerStatus::Completed);
    assert_eq!(done.run_count, 2);
}
