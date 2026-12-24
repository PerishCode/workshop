pub(crate) fn is_direct_readonly_task(db: &Store, task: &Task) -> bool {
    if task.kind != TaskKind::Investigate {
        return false;
    }
    let Some(agent) = db.get_agent(task.assignee_agent_id).ok().flatten() else {
        return false;
    };
    if !agent.tags.iter().any(|t| t == "direct-readonly") {
        return false;
    }
    db.list_dispatches(Some(DispatchStatus::Delivered), Some(task.group_id), 200)
        .unwrap_or_default()
        .into_iter()
        .any(|d| d.direct_readonly && d.direct_task_id == Some(task.id) && d.completed_at.is_none())
}

pub(crate) fn auto_settle_direct(
    app: &App,
    db: &mut Store,
    group_id: GroupId,
    lease: &Lease,
    task: &mut Task,
) -> Api<Option<Agent>> {
    if !is_direct_readonly_task(db, task) {
        return Ok(None);
    }
    let Some(mut agent) = db.get_agent(task.assignee_agent_id)? else {
        return Ok(None);
    };
    db.transition_task(task.id, TaskStatus::Verified, lease.id, lease.generation)?;
    *task = db.transition_task(task.id, TaskStatus::Settled, lease.id, lease.generation)?;
    app.inbox.clear(agent.id);
    if !agent.is_retired() {
        let now = Clock::now_utc();
        agent.retired_at = Some(now);
        agent.retire_reason = Some("direct read-only dispatch completed".into());
        if db.update_agent(&agent).is_ok() {
            let _ = db.expire_timers_for_agent(agent.id, now);
            let _ = app.emit(
                db,
                Some(group_id),
                EventPayload::AgentChanged(agent.clone()),
            );
        }
    }
    Ok(Some(agent))
}

pub(crate) async fn on_direct_task_submitted(
    app: &App,
    group_id: GroupId,
    task: &Task,
) -> Api<bool> {
    let found = {
        let mut db = app.db.lock().await;
        let dispatch = db
            .list_dispatches(Some(DispatchStatus::Delivered), Some(group_id), 200)?
            .into_iter()
            .find(|d| {
                d.direct_readonly && d.direct_task_id == Some(task.id) && d.completed_at.is_none()
            });
        let Some(dispatch) = dispatch else {
            return Ok(false);
        };
        let forwarded = match dispatch.issuer_group_id {
            Some(igid) if igid != group_id && !task.material_ids.is_empty() => {
                clone_materials_between(&mut db, group_id, igid, &task.material_ids)?
            }
            _ => task.material_ids.clone(),
        };
        (dispatch, forwarded)
    };
    let (dispatch, forwarded) = found;
    let summary = format!("Direct read-only audit completed: {}", dispatch.summary);
    let mut detail_parts = Vec::new();
    if let Some(verdict) = task.verdict.as_deref().filter(|v| !v.trim().is_empty()) {
        detail_parts.push(verdict.trim().to_string());
    }
    if !forwarded.is_empty() {
        let refs = forwarded
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        detail_parts.push(format!("[Materials] {refs}"));
    }
    let detail = (!detail_parts.is_empty()).then(|| detail_parts.join("\n\n"));
    notify_completed_inner(
        app,
        group_id,
        "done",
        &summary,
        detail.as_deref(),
        true,
        None,
        Some(dispatch.id),
        forwarded,
    )
    .await
}

pub(crate) fn cleanup_retired_direct(app: App, group_id: GroupId, agent: Agent) {
    tokio::spawn(async move {
        let _ = app.bridge.stop_agent(&agent).await;
        let mut db = app.db.lock().await;
        let Ok(Some(mut current)) = db.get_agent(agent.id) else {
            return;
        };
        if let Some(lease) = current.active_lease {
            let _ = crate::pump::retire(&app, &mut db, lease, false);
        }
        if !current.is_retired() {
            let now = Clock::now_utc();
            current.retired_at = Some(now);
            current.retire_reason = Some("direct read-only dispatch completed".into());
            let _ = db.update_agent(&current);
            let _ = db.expire_timers_for_agent(current.id, now);
            let _ = app.emit(&db, Some(group_id), EventPayload::AgentChanged(current));
        }
    });
}
