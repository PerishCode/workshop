use super::*;
use crate::bridge::host::HostPool;

pub(super) async fn load_active_agent(app: &App, id: AgentId) -> Option<Agent> {
    let db = app.db.lock().await;
    let agent = db
        .get_agent(id)
        .ok()
        .flatten()
        .filter(|a| !a.is_retired())?;
    let active = db
        .get_group(agent.group_id)
        .ok()
        .flatten()
        .is_some_and(|g| g.status == GroupStatus::Active);
    active.then_some(agent)
}

pub(super) fn post_resume_fallback(app: &App, db: &mut Store, agent: &Agent) -> Api<()> {
    routes::board::system_post(
        app,
        db,
        agent.group_id,
        "resume_fallback",
        format!(
            "@{} failed to resume previous thread; started a fresh session",
            agent.name
        ),
        vec![],
        vec![],
        vec![],
    )?;
    Ok(())
}

pub(super) async fn rebind_with_fallback(
    app: &App,
    agent: Agent,
    thread_ref: Option<String>,
) -> bool {
    let had_ref = thread_ref.is_some();
    let agent_id = agent.id;
    if crate::routes::agent::bind_resume(app, agent, thread_ref)
        .await
        .is_ok()
    {
        return true;
    }
    if !had_ref {
        return false;
    }
    let Some(fresh) = load_active_agent(app, agent_id).await else {
        return false;
    };
    if crate::routes::agent::bind_resume(app, fresh.clone(), None)
        .await
        .is_err()
    {
        return false;
    }
    let mut db = app.db.lock().await;
    let _ = post_resume_fallback(app, &mut db, &fresh);
    true
}

pub async fn finish_draining(app: &App) {
    let Some(hosts) = app.bridge.hosts() else {
        return;
    };
    if hosts.finish_draining_if_empty().await
        && let Ok(status) = app.upgrade.status(app).await
    {
        let _ = emit_status(app, status).await;
    }
}

async fn stop_and_rebind(
    app: &App,
    hosts: &HostPool,
    agent: Agent,
    thread_ref: Option<String>,
) -> bool {
    let old_lease = agent.active_lease;
    if hosts
        .stop_draining_agent(agent.id, old_lease)
        .await
        .is_err()
    {
        return false;
    }
    if rebind_with_fallback(app, agent, thread_ref).await {
        return true;
    }
    if let Some(lid) = old_lease {
        let mut db = app.db.lock().await;
        let _ = crate::pump::retire(app, &mut db, lid, true);
    }
    false
}

async fn load_thread_ref(app: &App, lease_id: Option<LeaseId>) -> Option<String> {
    let id = lease_id?;
    app.db
        .lock()
        .await
        .get_lease(id)
        .ok()
        .flatten()
        .and_then(|lease| lease.thread_ref)
}

async fn migrate_draining_locked(app: &App, agent_id: AgentId) -> Option<bool> {
    let Ok(_operation) = app.operation(agent_id).await else {
        return None;
    };
    let hosts = app.bridge.hosts()?;
    if !hosts.is_draining_agent(agent_id) {
        return None;
    }
    let Some(agent) = load_active_agent(app, agent_id).await else {
        let _ = hosts.stop_draining_agent(agent_id, None).await;
        return Some(false);
    };
    if !crate::inbox::idle(agent.turn_state) {
        return None;
    }
    let thread_ref = load_thread_ref(app, agent.active_lease).await;
    Some(stop_and_rebind(app, hosts, agent, thread_ref).await)
}

pub async fn migrate_after_turn(app: App, agent_id: AgentId, flush_ready: bool) {
    let Some(bound) = migrate_draining_locked(&app, agent_id).await else {
        return;
    };
    finish_draining(&app).await;
    if !bound || !flush_ready {
        return;
    }
    if app.inbox.has_items(agent_id) {
        crate::inbox::flush(&app, agent_id).await;
    } else {
        crate::inbox::secretary::on_agent_idle(&app, agent_id).await;
    }
}

pub(super) async fn migrate_boot_agent(app: App, item: HandoffAgent) {
    let group_id = {
        let Ok(_operation) = app.operation(item.agent_id).await else {
            return;
        };
        let Some(hosts) = app.bridge.hosts() else {
            return;
        };
        let Some(agent) = load_active_agent(&app, item.agent_id).await else {
            let _ = hosts.stop_draining_agent(item.agent_id, None).await;
            return;
        };
        let gid = agent.group_id;
        if !busy(agent.turn_state) && !stop_and_rebind(&app, hosts, agent, item.thread_ref).await {
            return;
        }
        gid
    };
    let messages = recover::restore_messages(group_id, item.inbox);
    app.inbox
        .restore_items(item.agent_id, messages, item.inbox_reminded);
    crate::inbox::settle_empty_queued(&app, item.agent_id).await;
    crate::inbox::flush(&app, item.agent_id).await;
}
