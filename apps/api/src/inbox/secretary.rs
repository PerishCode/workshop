use super::format;
use std::{
    collections::HashSet,
    sync::{Mutex as SyncMutex, OnceLock},
};
static READY_NOTICES: OnceLock<SyncMutex<HashSet<DispatchId>>> = OnceLock::new();

fn due_idle(d: &Dispatch, now: Clock) -> bool {
    d.trigger == DispatchTrigger::WhenIdle && d.deliver_after.map_or(true, |at| at <= now)
}

use crate::{inbox::idle, routes::agent::Delivery, routes::group::secretary::deliver_dispatch, *};

async fn current_label(app: &App) -> String {
    let db = app.db.lock().await;
    secretary_label(&db)
}

fn secretary_label(db: &Store) -> String {
    db.get_secretary_config()
        .ok()
        .and_then(|c| c.group_id)
        .and_then(|id| db.get_group(id).ok().flatten())
        .map(|g| format!("Secretary · {}", g.title))
        .unwrap_or_else(|| "Secretary · Operator".into())
}

pub async fn on_agent_idle(app: &App, agent_id: AgentId) {
    super::inspect::on_agent_idle(app, agent_id).await;
    let (group_id, dispatches, label) = {
        let db = app.db.lock().await;
        let Some(agent) = db.get_agent(agent_id).ok().flatten() else {
            return;
        };
        let Some(group) = db.get_group(agent.group_id).ok().flatten() else {
            return;
        };
        if group.is_child()
            || group.is_retired()
            || group.leader_agent_id != Some(agent_id)
            || !idle(agent.turn_state)
            || app.inbox.has_items(agent_id)
        {
            return;
        }
        let now = Clock::now_utc();
        let list: Vec<Dispatch> = db
            .list_dispatches(Some(DispatchStatus::Queued), Some(group.id), 200)
            .unwrap_or_default()
            .into_iter()
            .filter(|d| due_idle(d, now))
            .collect();
        (group.id, list, secretary_label(&db))
    };
    for dispatch in dispatches {
        if dispatch.auto_deliver {
            let _ = deliver_dispatch(app, dispatch.id, label.clone()).await;
        } else {
            notify_ready(app, group_id, &[dispatch.id]).await;
        }
    }
}

async fn notify_ready(app: &App, group_id: GroupId, ids: &[DispatchId]) {
    let mut db = app.db.lock().await;
    let Some(sec_id) = db.get_secretary_config().ok().and_then(|c| c.group_id) else {
        return;
    };
    let Some(group) = db.get_group(sec_id).ok().flatten() else {
        return;
    };
    let Some(agent_id) = group.leader_agent_id else {
        return;
    };
    if app.inbox.has_items(agent_id) {
        return;
    }
    let seen = READY_NOTICES.get_or_init(|| SyncMutex::new(HashSet::new()));
    let fresh = {
        let mut seen = seen.lock().unwrap();
        ids.iter()
            .copied()
            .filter(|id| seen.insert(*id))
            .collect::<Vec<_>>()
    };
    if fresh.is_empty() {
        return;
    }
    let body = format!(
        "<workshop-system event=\"dispatch_ready\" group_id=\"{}\">{}</workshop-system>",
        group_id,
        fresh
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",")
    );
    let post = match routes::board::system_post(
        app,
        &mut db,
        sec_id,
        "dispatch_ready",
        body,
        Vec::new(),
        Vec::new(),
        Vec::new(),
    ) {
        Ok(p) => p,
        Err(_) => return,
    };
    app.inbox.enqueue(
        agent_id,
        inbox::Item {
            group_id: sec_id,
            seq: post.seq,
            author: "System".into(),
            body: post.body,
            queued_at: std::time::Instant::now(),
            task: None,
        },
        Vec::new(),
    );
    let owned = app.clone();
    tokio::spawn(async move {
        inbox::flush(&owned, agent_id).await;
    });
}

pub(crate) fn link_wake_alarm(app: &App, db: &Store, group_id: GroupId, turn: &Turn) -> Api<()> {
    if turn.source_label.as_deref() != Some("scheduled_wake") {
        return Ok(());
    }
    let Some(wid) = turn
        .source_ref
        .as_deref()
        .and_then(|raw| raw.parse::<WakeId>().ok())
    else {
        return Ok(());
    };
    let Some(mut alarm) = db.get_wake_alarm(wid)? else {
        return Ok(());
    };
    if alarm.triggered_turn_id == Some(turn.id)
        && alarm.agent_id == Some(turn.agent_id)
        && alarm.status == WakeStatus::Fired
    {
        return Ok(());
    }
    alarm.agent_id = Some(turn.agent_id);
    alarm.triggered_turn_id = Some(turn.id);
    if alarm.status == WakeStatus::Pending {
        alarm.status = WakeStatus::Fired;
        alarm.fired_at.get_or_insert_with(Clock::now_utc);
    }
    db.update_wake_alarm(&alarm)?;
    app.emit(db, Some(group_id), EventPayload::WakeChanged(alarm))?;
    Ok(())
}

fn active_alarm_agent(db: &Store, aid: AgentId) -> bool {
    db.get_agent(aid)
        .ok()
        .flatten()
        .is_some_and(|a| !a.is_retired())
}
async fn mark_wake_fired(app: &App, gid: GroupId, wid: WakeId, aid: AgentId, now: Clock) {
    let db = app.db.lock().await;
    let Some(mut fresh) = db.get_wake_alarm(wid).ok().flatten() else {
        return;
    };
    let mut changed = false;
    if fresh.status != WakeStatus::Fired {
        fresh.status = WakeStatus::Fired;
        fresh.fired_at = Some(now);
        changed = true;
    }
    if fresh.agent_id != Some(aid) {
        fresh.agent_id = Some(aid);
        changed = true;
    }
    if changed {
        let _ = db.update_wake_alarm(&fresh);
        let _ = app.emit(&db, Some(gid), EventPayload::WakeChanged(fresh));
    }
}
pub async fn tick_wakes_and_dispatches(app: &App) {
    let now = Clock::now_utc();
    let alarms = {
        let db = app.db.lock().await;
        db.list_wake_alarms(None, Some(WakeStatus::Pending), 200)
            .unwrap_or_default()
    };
    for alarm in alarms {
        if alarm.wake_at > now {
            continue;
        }
        let db = app.db.lock().await;
        let Some(group) = db.get_group(alarm.group_id).ok().flatten() else {
            continue;
        };
        let aid = alarm
            .agent_id
            .filter(|aid| active_alarm_agent(&db, *aid))
            .or(group.leader_agent_id);
        let Some(aid) = aid else {
            continue;
        };
        let Some(agent) = db.get_agent(aid).ok().flatten() else {
            continue;
        };
        if group.is_retired()
            || agent.active_lease.is_none()
            || !idle(agent.turn_state)
            || app.inbox.has_items(aid)
        {
            continue;
        }
        let wire = format::format_system_xml("scheduled_wake", &alarm.note);
        let delivery = Delivery {
            wire,
            display: alarm.note.clone(),
            origin: TurnOrigin::System,
            source_label: Some("scheduled_wake".into()),
            source_ref: Some(alarm.id.to_string()),
            trigger_task_id: None,
            steer: false,
        };
        drop(db);
        if routes::agent::deliver_prompt(app, group.id, aid, delivery)
            .await
            .is_ok()
        {
            mark_wake_fired(app, group.id, alarm.id, aid, now).await;
        }
    }
    let due = {
        let db = app.db.lock().await;
        db.list_dispatches(Some(DispatchStatus::Queued), None, 200)
            .unwrap_or_default()
    };
    for dispatch in due {
        if dispatch.trigger == DispatchTrigger::Scheduled
            && dispatch.deliver_after.is_some_and(|at| at <= now)
        {
            if dispatch.auto_deliver {
                let label = current_label(app).await;
                let _ = deliver_dispatch(app, dispatch.id, label).await;
            } else {
                notify_ready(app, dispatch.target_group_id, &[dispatch.id]).await;
            }
        } else if dispatch.trigger == DispatchTrigger::WhenIdle
            && due_idle(&dispatch, now)
            && target_idle(app, dispatch.target_group_id).await
        {
            if dispatch.auto_deliver {
                let label = current_label(app).await;
                let _ = deliver_dispatch(app, dispatch.id, label).await;
            } else {
                notify_ready(app, dispatch.target_group_id, &[dispatch.id]).await;
            }
        }
    }
}
async fn target_idle(app: &App, id: GroupId) -> bool {
    let db = app.db.lock().await;
    let Some(g) = db.get_group(id).ok().flatten() else {
        return false;
    };
    let Some(aid) = g.leader_agent_id else {
        return false;
    };
    db.get_agent(aid).ok().flatten().is_some_and(|a| {
        a.active_lease.is_some() && idle(a.turn_state) && !app.inbox.has_items(a.id)
    })
}

pub async fn notify_decision(app: &App, kind: &str, source_group: &Group, summary: &str) {
    let mut db = app.db.lock().await;
    let cfg = db.get_secretary_config().ok();
    if !cfg.as_ref().is_some_and(|c| c.alert_on_decide) {
        return;
    };
    let Some(sec) = cfg.and_then(|c| c.group_id) else {
        return;
    };
    if sec == source_group.id {
        return;
    };
    let Some(group) = db.get_group(sec).ok().flatten() else {
        return;
    };
    let Some(aid) = group.leader_agent_id else {
        return;
    };
    let body = format!(
        "<workshop-system event=\"decision_alert\" kind=\"{}\" group_id=\"{}\">{}</workshop-system>",
        kind, source_group.id, summary
    );
    if let Ok(post) = routes::board::system_post(
        app,
        &mut db,
        sec,
        "decision_alert",
        body,
        Vec::new(),
        Vec::new(),
        Vec::new(),
    ) {
        app.inbox.enqueue(
            aid,
            inbox::Item {
                group_id: sec,
                seq: post.seq,
                author: "System".into(),
                body: post.body,
                queued_at: std::time::Instant::now(),
                task: None,
            },
            Vec::new(),
        );
        let owned = app.clone();
        tokio::spawn(async move {
            inbox::flush(&owned, aid).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::log::tests::{seed_started_turn, test_app};

    #[tokio::test]
    async fn link_wake_alarm_persists_triggered_turn_and_agent() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let (agent_id, lease_id) = seed_started_turn(&app);
        let started = workshop_runtime::RuntimeEvent::TurnState {
            agent_id,
            lease_id,
            state: TurnState::Started,
        };
        crate::pump::process(&app, started).await;
        let db = app.db.lock().await;
        let group_id = db.get_agent(agent_id).unwrap().unwrap().group_id;
        let now = Clock::now_utc();
        let alarm = WakeAlarm {
            id: WakeId::new(),
            group_id,
            agent_id: None,
            triggered_turn_id: None,
            wake_at: now - time::Duration::seconds(5),
            note: "check build".into(),
            status: WakeStatus::Pending,
            created_at: now - time::Duration::seconds(60),
            fired_at: None,
        };
        db.create_wake_alarm(&alarm).unwrap();
        let mut turn = db.latest_turn(lease_id).unwrap().unwrap();
        turn.origin = TurnOrigin::System;
        turn.source_label = Some("scheduled_wake".into());
        turn.source_ref = Some(alarm.id.to_string());
        db.update_turn(&turn).unwrap();
        link_wake_alarm(&app, &db, group_id, &turn).unwrap();
        let stored = db.get_wake_alarm(alarm.id).unwrap().unwrap();
        assert_eq!(stored.status, WakeStatus::Fired);
        assert_eq!(stored.agent_id, Some(agent_id));
        assert_eq!(stored.triggered_turn_id, Some(turn.id));
        assert!(stored.fired_at.is_some());
        let events = db.events_since(0, 50).unwrap();
        let saw_wake = events.iter().any(|ev| match &ev.payload {
            EventPayload::WakeChanged(w) => {
                w.id == alarm.id && w.triggered_turn_id == Some(turn.id)
            }
            _ => false,
        });
        assert!(saw_wake);
    }
}
