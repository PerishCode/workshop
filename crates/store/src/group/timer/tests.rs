use super::*;
use time::Duration;
use workshop_core::TimerKind;

fn sample_timer(group_id: GroupId, agent_id: AgentId, fire_at: OffsetDateTime) -> Timer {
    Timer {
        id: TimerId::new(),
        group_id,
        target_agent_id: agent_id,
        created_by_agent_id: Some(agent_id),
        kind: TimerKind::OneShot,
        prompt: "check status".into(),
        interval_secs: None,
        max_runs: 1,
        run_count: 0,
        quota_deferred_count: 0,
        active_hours: None,
        next_fire_at: fire_at,
        last_fired_at: None,
        last_deferred_at: None,
        last_defer_reason: None,
        status: TimerStatus::Active,
        created_at: fire_at - Duration::minutes(5),
        updated_at: fire_at - Duration::minutes(5),
    }
}

#[test]
fn timer_crud_due_and_expire_hooks() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("state")).unwrap();
    let now = OffsetDateTime::now_utc();
    let g1 = GroupId::new();
    let g2 = GroupId::new();
    let a1 = AgentId::new();
    let a2 = AgentId::new();
    let due = sample_timer(g1, a1, now - Duration::seconds(10));
    let future = sample_timer(g1, a2, now + Duration::minutes(10));
    let other = sample_timer(g2, AgentId::new(), now - Duration::seconds(5));
    db.create_timer(&due).unwrap();
    db.create_timer(&future).unwrap();
    db.create_timer(&other).unwrap();
    assert_eq!(db.count_active_timers(g1).unwrap(), 2);
    assert_eq!(db.count_active_timers(g2).unwrap(), 1);
    let loaded = db.get_timer(due.id).unwrap().unwrap();
    assert_eq!(loaded, due);
    let due_list = db.list_due_timers(now, 10).unwrap();
    assert_eq!(due_list.len(), 2);
    assert_eq!(due_list[0].id, due.id);
    assert_eq!(due_list[1].id, other.id);
    assert_eq!(db.expire_timers_for_agent(a1, now).unwrap(), 1);
    assert_eq!(
        db.get_timer(due.id).unwrap().unwrap().status,
        TimerStatus::Expired
    );
    assert_eq!(db.count_active_timers(g1).unwrap(), 1);
    assert_eq!(db.expire_timers_for_group(g1, now).unwrap(), 1);
    assert_eq!(
        db.get_timer(future.id).unwrap().unwrap().status,
        TimerStatus::Expired
    );
    assert_eq!(db.list_timers(Some(g1), false, 10).unwrap().len(), 0);
    assert_eq!(db.list_timers(Some(g1), true, 10).unwrap().len(), 2);
    assert_eq!(db.list_timers(None, false, 10).unwrap().len(), 1);
}
