use crate::{bridge::RuntimeBridge, routes::agent::Delivery, *};

mod gate;
#[cfg(test)]
pub use gate::extract_summary;
pub use gate::{
    EligibilityInput, eligible_for_inspection, inspect_interval, quota_healthy, tick_interval,
};

const STUCK_SECS: i64 = 1_800;

async fn retire_ephemeral(app: &App, sec_id: GroupId, agent_id: AgentId, reason: &str) {
    let Some(agent) = app
        .db
        .lock()
        .await
        .get_agent(agent_id)
        .ok()
        .flatten()
        .filter(|a| !a.is_retired())
    else {
        return;
    };
    let Ok(_operation) = app.operation(agent_id).await else {
        return;
    };
    let _ = app.bridge.stop_agent(&agent).await;
    let mut db = app.db.lock().await;
    let Ok(Some(mut current)) = db.get_agent(agent_id) else {
        return;
    };
    if current.is_retired() {
        return;
    }
    if let Some(lid) = current.active_lease {
        let _ = pump::retire(app, &mut db, lid, false);
        current = db.get_agent(agent_id).ok().flatten().unwrap_or(current);
    }
    current.retired_at = Some(Clock::now_utc());
    current.retire_reason = Some(reason.into());
    if db.update_agent(&current).is_ok() {
        let _ = app.emit(&db, Some(sec_id), EventPayload::AgentChanged(current));
    }
}

fn save_report(
    app: &App,
    db: &mut Store,
    inspection: &mut GroupInspection,
    sec_id: GroupId,
    agent_id: AgentId,
    trimmed: &str,
    now: Clock,
) {
    let title = db
        .get_group(inspection.group_id)
        .ok()
        .flatten()
        .map_or_else(|| inspection.group_id.to_string(), |g| g.title);
    let content = format!(
        "# Blindspot Inspection: {} ({})\n\nTrigger: {}\n\n{}",
        title, inspection.group_id, inspection.trigger, trimmed
    );
    let mat = Material {
        id: MaterialId::new(),
        group_id: sec_id,
        name: "blindspot-inspection".into(),
        kind: MaterialKind::Report,
        version: 0,
        author_agent_id: Some(agent_id),
        content,
        created_at: now,
    };
    if let Ok(saved) = db.create_material(mat) {
        let _ = app.emit(
            db,
            Some(sec_id),
            EventPayload::MaterialCreated(saved.clone()),
        );
        inspection.status = INSPECTION_STATUS_COMPLETED.into();
        inspection.material_id = Some(saved.id);
        inspection.summary = Some(gate::extract_summary(trimmed, 160));
    }
}

async fn finalize_inspection(
    app: &App,
    mut inspection: GroupInspection,
    sec_id: GroupId,
    agent_id: AgentId,
    succeeded: bool,
    body: String,
    reason: &str,
) {
    let now = Clock::now_utc();
    let trimmed = body.trim();
    {
        let mut db = app.db.lock().await;
        if succeeded && !trimmed.is_empty() {
            save_report(
                app,
                &mut db,
                &mut inspection,
                sec_id,
                agent_id,
                trimmed,
                now,
            );
        } else {
            let msg = if trimmed.is_empty() {
                "inspection ended without report output"
            } else {
                trimmed
            };
            inspection.status = INSPECTION_STATUS_FAILED.into();
            inspection.summary = Some(gate::extract_summary(msg, 160));
        }
        inspection.ended_at = Some(now);
        let _ = db.update_inspection(&inspection);
    }
    retire_ephemeral(app, sec_id, agent_id, reason).await;
}

fn prepare_trigger(
    db: &Store,
    target_group_id: GroupId,
    trigger: &str,
    force: bool,
) -> Api<(Group, GroupId, Agent, GroupInspection, Vec<AgentId>)> {
    let now = Clock::now_utc();
    let target = db
        .get_group(target_group_id)?
        .ok_or(StatusCode::NOT_FOUND)?;
    if target.is_retired() {
        return Err(Failure(StatusCode::CONFLICT, "group is retired".into()));
    }
    if target.is_child() {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "cannot inspect child group".into(),
        ));
    }
    let sec_id = db.get_secretary_config()?.group_id.ok_or_else(|| {
        Failure(
            StatusCode::BAD_REQUEST,
            "secretary group not configured".into(),
        )
    })?;
    if sec_id == target.id {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "cannot inspect secretary group".into(),
        ));
    }
    let sec = db
        .get_group(sec_id)?
        .filter(|g| !g.is_retired())
        .ok_or_else(|| Failure(StatusCode::CONFLICT, "secretary group is not active".into()))?;
    let running: Vec<GroupInspection> = db
        .list_running_inspections()?
        .into_iter()
        .filter(|i| i.group_id == target.id)
        .collect();
    if !running.is_empty() && !force {
        return Err(Failure(
            StatusCode::CONFLICT,
            "inspection already running for group".into(),
        ));
    }
    let mut superseded = Vec::new();
    for mut old in running {
        old.status = INSPECTION_STATUS_FAILED.into();
        old.summary = Some("superseded by forced inspection".into());
        old.ended_at = Some(now);
        db.update_inspection(&old)?;
        superseded.extend(old.inspector_agent_id);
    }
    let inspection_id = GroupInspection::new_id();
    let agent = gate::build_inspector(db, &sec, &inspection_id)?;
    let inspection = GroupInspection {
        id: inspection_id,
        group_id: target.id,
        trigger: trigger.into(),
        status: INSPECTION_STATUS_RUNNING.into(),
        inspector_agent_id: Some(agent.id),
        material_id: None,
        summary: None,
        started_at: now,
        ended_at: None,
    };
    db.create_agent(&agent)?;
    db.create_inspection(&inspection)?;
    Ok((target, sec.id, agent, inspection, superseded))
}

pub async fn trigger(
    app: &App,
    target_group_id: GroupId,
    trigger: &str,
    force: bool,
) -> Api<GroupInspection> {
    let (target, sec_id, agent, inspection, superseded) = {
        let db = app.db.lock().await;
        prepare_trigger(&db, target_group_id, trigger, force)?
    };
    for old_agent in superseded {
        retire_ephemeral(app, sec_id, old_agent, "superseded by forced inspection").await;
    }
    let agent_id = agent.id;
    let bound = {
        let _operation = app.operation(agent_id).await?;
        routes::agent::bind_resume(app, agent, None).await
    };
    let bound = match bound {
        Ok(b) => b,
        Err(err) => {
            finalize_inspection(
                app,
                inspection,
                sec_id,
                agent_id,
                false,
                err.1.clone(),
                "inspector bind failed",
            )
            .await;
            return Err(err);
        }
    };
    let prompt = gate::build_prompt(&target);
    let delivery = Delivery {
        wire: prompt.clone(),
        display: prompt,
        origin: TurnOrigin::System,
        source_label: Some(format!("Meta-Inspection · {}", target.title)),
        source_ref: Some(inspection.id.to_string()),
        trigger_task_id: None,
        steer: false,
    };
    if let Err(err) = routes::agent::deliver_prompt(app, sec_id, bound.agent.id, delivery).await {
        finalize_inspection(
            app,
            inspection,
            sec_id,
            agent_id,
            false,
            err.1.clone(),
            "inspector prompt failed",
        )
        .await;
        return Err(err);
    }
    Ok(inspection)
}

fn inspect_outcome(
    db: &Store,
    sec_id: GroupId,
    agent_id: AgentId,
    started_at: Clock,
    now: Clock,
) -> Option<(bool, String)> {
    let turn = db
        .list_turns_page(sec_id, Some(agent_id), None, None, 1)
        .ok()
        .and_then(|p| p.items.into_iter().next());
    if let Some(t) = turn
        && t.ended_at.is_some()
    {
        if t.state == TurnState::Completed {
            return Some((true, t.output));
        }
        let err = t
            .error
            .unwrap_or_else(|| format!("inspector turn ended with {:?}", t.state));
        return Some((false, err));
    }
    let agent = db.get_agent(agent_id).ok().flatten();
    if agent.is_none_or(|a| a.is_retired() || a.active_lease.is_none()) {
        return Some((false, "inspector session ended unexpectedly".into()));
    }
    (now - started_at >= time::Duration::seconds(STUCK_SECS))
        .then(|| (false, "inspection timed out".into()))
}

fn resolve_running(
    db: &Store,
    insp: GroupInspection,
    fallback_sec: Option<GroupId>,
    now: Clock,
) -> Option<(GroupInspection, GroupId, AgentId, bool, String)> {
    let aid = insp.inspector_agent_id?;
    let sec = db
        .get_agent(aid)
        .ok()
        .flatten()
        .map(|a| a.group_id)
        .or(fallback_sec)?;
    let (ok, body) = inspect_outcome(db, sec, aid, insp.started_at, now)?;
    Some((insp, sec, aid, ok, body))
}

pub async fn on_agent_idle(app: &App, agent_id: AgentId) {
    let resolved = {
        let db = app.db.lock().await;
        let Ok(Some(insp)) = db.find_running_inspection_by_agent(agent_id) else {
            return;
        };
        resolve_running(&db, insp, None, Clock::now_utc())
    };
    if let Some((insp, sec, aid, ok, body)) = resolved {
        finalize_inspection(
            app,
            insp,
            sec,
            aid,
            ok,
            body,
            "ephemeral inspection finished",
        )
        .await;
    }
}

fn group_eligible(
    db: &Store,
    group: &Group,
    sec_id: GroupId,
    now: Clock,
    interval: time::Duration,
) -> bool {
    let latest = db.latest_inspection(group.id).ok().flatten();
    let since = latest
        .as_ref()
        .map_or(time::OffsetDateTime::UNIX_EPOCH, |i| i.started_at);
    eligible_for_inspection(&EligibilityInput {
        group,
        secretary_group_id: Some(sec_id),
        draining: false,
        has_running: db.has_running_inspection(group.id).unwrap_or(true),
        latest_started_at: latest.map(|i| i.started_at),
        has_activity: db.has_activity_since(group.id, since).unwrap_or(false),
        quota_healthy: true,
        now,
        interval,
    })
}

pub async fn tick(app: &App) {
    if app.upgrade.draining().await {
        return;
    }
    let pending: Vec<_> = {
        let db = app.db.lock().await;
        let now = Clock::now_utc();
        let fallback_sec = db.get_secretary_config().ok().and_then(|c| c.group_id);
        db.list_running_inspections()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|insp| resolve_running(&db, insp, fallback_sec, now))
            .collect()
    };
    for (insp, sec, aid, ok, body) in pending {
        finalize_inspection(
            app,
            insp,
            sec,
            aid,
            ok,
            body,
            "ephemeral inspection finished",
        )
        .await;
    }
    if !quota_healthy(&app.quota.snapshot().await) {
        return;
    }
    let (interval, now) = (inspect_interval(), Clock::now_utc());
    let candidates: Vec<GroupId> = {
        let db = app.db.lock().await;
        let Some(sec_id) = db.get_secretary_config().ok().and_then(|c| c.group_id) else {
            return;
        };
        db.list_groups()
            .unwrap_or_default()
            .iter()
            .filter(|g| group_eligible(&db, g, sec_id, now, interval))
            .map(|g| g.id)
            .collect()
    };
    for gid in candidates {
        let _ = trigger(app, gid, INSPECTION_TRIGGER_PERIODIC, false).await;
    }
}
