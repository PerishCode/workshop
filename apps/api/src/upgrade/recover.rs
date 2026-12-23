use super::*;
use std::collections::{HashMap, HashSet};
use workshop_runtime::AgentSessionInfo;

fn to_handoff_message(item: &crate::inbox::Item, now: std::time::Instant) -> HandoffMessage {
    let waited_ms = now
        .saturating_duration_since(item.queued_at)
        .as_millis()
        .min(u64::MAX as u128) as u64;
    HandoffMessage {
        seq: item.seq,
        author: item.author.clone(),
        body: item.body.clone(),
        task: item.task.as_ref().map(|t| HandoffTask {
            id: t.id,
            kind: t.kind.clone(),
            action: t.action.clone(),
            actor: t.actor.clone(),
            title: t.title.clone(),
            detail: t.detail.clone(),
        }),
        waited_ms: Some(waited_ms),
    }
}

pub(super) fn build_handoff_agent(
    db: &Store,
    queues: &std::collections::HashMap<AgentId, crate::inbox::DrainedQueue>,
    agent: Agent,
) -> HandoffAgent {
    let now = std::time::Instant::now();
    let thread_ref = agent
        .active_lease
        .and_then(|id| db.get_lease(id).ok().flatten())
        .and_then(|lease| lease.thread_ref);
    let (inbox, inbox_reminded) = queues
        .get(&agent.id)
        .map(|drained| {
            let messages = drained
                .items
                .iter()
                .map(|item| to_handoff_message(item, now))
                .collect();
            (messages, drained.reminded)
        })
        .unwrap_or_default();
    HandoffAgent {
        agent_id: agent.id,
        thread_ref,
        inbox,
        inbox_reminded,
    }
}

async fn reattach_one(app: App, item: HandoffAgent) {
    let Some(group_id) = migrate::load_active_agent(&app, item.agent_id)
        .await
        .map(|agent| agent.group_id)
    else {
        return;
    };
    app.inbox.touch(item.agent_id);
    let messages = restore_messages(group_id, item.inbox);
    app.inbox
        .restore_items(item.agent_id, messages, item.inbox_reminded);
    crate::inbox::settle_empty_queued(&app, item.agent_id).await;
    crate::inbox::flush(&app, item.agent_id).await;
}

fn restore_message(
    group_id: GroupId,
    now: std::time::Instant,
    message: HandoffMessage,
) -> crate::inbox::Item {
    let queued_at = message
        .waited_ms
        .and_then(|ms| now.checked_sub(std::time::Duration::from_millis(ms)))
        .unwrap_or(now);
    let task = message.task.map(|t| crate::inbox::TaskNotice {
        id: t.id,
        kind: t.kind,
        action: t.action,
        actor: t.actor,
        title: t.title,
        detail: t.detail,
    });
    crate::inbox::Item {
        group_id,
        seq: message.seq,
        author: message.author,
        body: message.body,
        queued_at,
        task,
    }
}

pub(super) fn restore_messages(
    group_id: GroupId,
    inbox: Vec<HandoffMessage>,
) -> Vec<crate::inbox::Item> {
    let now = std::time::Instant::now();
    inbox
        .into_iter()
        .map(|message| restore_message(group_id, now, message))
        .collect()
}

async fn recover_one(app: App, item: HandoffAgent) {
    let group_id = {
        let Ok(_operation) = app.operation(item.agent_id).await else {
            return;
        };
        let Some(agent) = migrate::load_active_agent(&app, item.agent_id).await else {
            return;
        };
        let group_id = agent.group_id;
        if !migrate::rebind_with_fallback(&app, agent, item.thread_ref).await {
            return;
        }
        group_id
    };
    let messages = restore_messages(group_id, item.inbox);
    app.inbox
        .restore_items(item.agent_id, messages, item.inbox_reminded);
    crate::inbox::settle_empty_queued(&app, item.agent_id).await;
    crate::inbox::flush(&app, item.agent_id).await;
}

async fn settle_empty_agents(app: &App) {
    let ids = app
        .db
        .lock()
        .await
        .all_agents()
        .unwrap_or_default()
        .into_iter()
        .filter(|agent| !agent.is_retired() && agent.turn_state == TurnState::Queued)
        .map(|agent| agent.id)
        .collect::<Vec<_>>();
    for id in ids {
        crate::inbox::settle_empty_queued(app, id).await;
    }
}

type AttachedPlan = (HashSet<AgentId>, HashSet<AgentId>, Vec<(AgentId, LeaseId)>);

async fn classify_attached(
    app: &App,
    keep: &HashSet<AgentId>,
    active_attached: &HashMap<AgentId, AgentSessionInfo>,
    draining_attached: &HashMap<AgentId, AgentSessionInfo>,
) -> AttachedPlan {
    let mut surviving = HashSet::new();
    let mut migrate_idle = HashSet::new();
    let mut drop_draining = Vec::new();
    let db = app.db.lock().await;
    for (agent_id, info) in active_attached {
        let matches = db
            .get_agent(*agent_id)
            .ok()
            .flatten()
            .is_some_and(|agent| agent.active_lease == Some(info.lease_id));
        if matches {
            surviving.insert(*agent_id);
        }
    }
    for (agent_id, info) in draining_attached {
        let agent = db
            .get_agent(*agent_id)
            .ok()
            .flatten()
            .filter(|a| !a.is_retired() && a.active_lease == Some(info.lease_id));
        match agent {
            Some(a) if busy(a.turn_state) => {
                surviving.insert(*agent_id);
            }
            Some(_) if keep.contains(agent_id) => {
                migrate_idle.insert(*agent_id);
            }
            _ => drop_draining.push((*agent_id, info.lease_id)),
        }
    }
    (surviving, migrate_idle, drop_draining)
}

pub async fn recover(app: App, handoff: Option<Handoff>) {
    let leases = app.db.lock().await.active_leases().unwrap_or_default();
    let Some(handoff) = handoff else {
        let mut db = app.db.lock().await;
        for lease in leases {
            let _ = crate::pump::retire(&app, &mut db, lease.id, true);
        }
        drop(db);
        settle_empty_agents(&app).await;
        return;
    };
    let keep: HashSet<AgentId> = handoff.agents.iter().map(|a| a.agent_id).collect();
    let active_attached: HashMap<AgentId, AgentSessionInfo> =
        if handoff.hot_attach && app.bridge.is_remote() {
            app.bridge
                .initial_agents()
                .into_iter()
                .map(|info| (info.agent_id, info))
                .collect()
        } else {
            HashMap::new()
        };
    let draining_attached: HashMap<AgentId, AgentSessionInfo> =
        if handoff.hot_attach && app.bridge.is_remote() {
            app.bridge
                .hosts()
                .map(|h| h.draining_initial_agents())
                .unwrap_or_default()
                .into_iter()
                .map(|info| (info.agent_id, info))
                .collect()
        } else {
            HashMap::new()
        };
    {
        let mut db = app.db.lock().await;
        for lease in leases {
            let kept = keep.contains(&lease.agent_id);
            let matches_active = active_attached
                .get(&lease.agent_id)
                .is_some_and(|info| info.lease_id == lease.id);
            let matches_draining = draining_attached
                .get(&lease.agent_id)
                .is_some_and(|info| info.lease_id == lease.id);
            if !(kept && (matches_active || matches_draining)) {
                let _ = crate::pump::retire(&app, &mut db, lease.id, !kept);
            }
        }
    }
    let (surviving, migrate_idle, drop_draining) =
        classify_attached(&app, &keep, &active_attached, &draining_attached).await;
    if let Some(hosts) = app.bridge.hosts() {
        for (agent_id, lease_id) in drop_draining {
            let _ = hosts.stop_draining_agent(agent_id, Some(lease_id)).await;
        }
    }
    let tasks = handoff.agents.into_iter().map(|item| {
        let app = app.clone();
        if surviving.contains(&item.agent_id) {
            tokio::spawn(reattach_one(app, item))
        } else if migrate_idle.contains(&item.agent_id) {
            tokio::spawn(migrate::migrate_boot_agent(app, item))
        } else {
            tokio::spawn(recover_one(app, item))
        }
    });
    futures_util::future::join_all(tasks).await;
    migrate::finish_draining(&app).await;
    settle_empty_agents(&app).await;
    notice::notify_completed(&app).await;
    if let Ok(status) = app.upgrade.status(&app).await {
        let _ = emit_status(&app, status).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn handoff_preserves_waited_time_and_reminded() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path().join("state")).unwrap();
        let gid = GroupId::new();
        let aid = AgentId::new();
        let now = "2026-01-01T00:00:00Z";
        let agent: Agent = serde_json::from_value(json!({
            "id": aid, "group_id": gid, "name": "Worker",
            "tags": [SYSTEM_WORKER], "harness": "codex", "tier": "standard",
            "model": "test", "effort": "medium", "turn_state": "streaming",
            "created_at": now
        }))
        .unwrap();
        let queued_at = Instant::now()
            .checked_sub(Duration::from_secs(125))
            .unwrap();
        let item = crate::inbox::Item {
            group_id: gid,
            seq: 190,
            author: "Lead".into(),
            body: "check".into(),
            queued_at,
            task: None,
        };
        let drained = crate::inbox::DrainedQueue {
            items: vec![item],
            reminded: true,
        };
        let mut queues = HashMap::new();
        queues.insert(aid, drained);
        let built = build_handoff_agent(&db, &queues, agent);
        assert!(built.inbox_reminded);
        assert!(built.inbox[0].waited_ms.unwrap() >= 120_000);
        let restored = restore_messages(gid, built.inbox);
        assert!(restored[0].queued_at.elapsed() >= Duration::from_secs(120));
    }
}
