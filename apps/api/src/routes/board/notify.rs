use super::*;

pub(super) fn recipient(
    db: &Store,
    task: &Task,
    next: TaskStatus,
    wake: bool,
    key: Option<&str>,
) -> Api<Option<Agent>> {
    if !wake || next != TaskStatus::Submitted {
        return if key.is_some() {
            Err(StatusCode::BAD_REQUEST.into())
        } else {
            Ok(None)
        };
    }
    validate(db, task.group_id, &task.material_ids)?;
    let group = group::ensure_active(db, task.group_id)?;
    let active = db
        .list_agents(task.group_id)?
        .into_iter()
        .filter(|a| !a.is_retired() && a.active_lease.is_some())
        .collect::<Vec<_>>();
    let target = if let Some(raw) = key {
        let mut matches = active.into_iter().filter(|a| {
            raw.parse::<AgentId>().map_or_else(
                |_| a.name.eq_ignore_ascii_case(raw.trim_start_matches('@')),
                |id| id == a.id,
            )
        });
        let target = matches.next().ok_or(StatusCode::CONFLICT)?;
        if matches.next().is_some() {
            return Err(StatusCode::CONFLICT.into());
        }
        target
    } else {
        let issuer = task
            .issuer_agent_id
            .and_then(|id| active.iter().find(|agent| agent.id == id).cloned());
        let leader = group
            .leader_agent_id
            .and_then(|id| active.iter().find(|agent| agent.id == id).cloned());
        issuer
            .or(leader)
            .or_else(|| active.iter().find(|agent| agent.is_leader()).cloned())
            .ok_or(StatusCode::CONFLICT)?
    };
    Ok(Some(target))
}

pub(super) fn submitted(
    app: &App,
    db: &mut Store,
    t: &Task,
    target: Agent,
) -> Api<task::Wakebundle> {
    let materials = validate(db, t.group_id, &t.material_ids)?;
    let detail = t
        .verdict
        .as_deref()
        .unwrap_or(&t.title)
        .chars()
        .take(240)
        .collect::<String>();
    let guidance = crate::routes::agent::guidance::submit_guidance();
    let body = format!(
        "@{} Submitted task {}: {detail}\n\n{guidance}",
        target.name, t.id
    );
    let targets = vec![target.id];
    let post = system_post(
        app,
        db,
        t.group_id,
        "task_submitted",
        body,
        vec![target.name],
        targets.clone(),
        t.material_ids.clone(),
    )?;
    Ok((post, targets, materials, None))
}

#[derive(Default, Deserialize)]
pub struct Reopen {
    verdict: Option<String>,
    material_ids: Option<Vec<MaterialId>>,
}

pub async fn reopen(
    State(app): State<App>,
    mode: Mode,
    Path((id, tid)): Path<(GroupId, TaskId)>,
    body: Option<Json<Reopen>>,
) -> Api {
    let db = app.db.lock().await;
    mode.operator_or_leader(&db, id)?;
    group::ensure_active(&db, id)?;
    let mut task = db
        .get_task(tid)?
        .filter(|t| t.group_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    if !matches!(task.status, TaskStatus::Settled | TaskStatus::Verified) {
        return Err(StatusCode::CONFLICT.into());
    }
    let input = body.map(|v| v.0).unwrap_or_default();
    if let Some(ids) = input.material_ids {
        validate(&db, id, &ids)?;
        task.material_ids = ids;
    }
    task.verdict = input.verdict;
    task.status = TaskStatus::Open;
    task.phase = TaskPhase::Queued;
    task.started_at = None;
    task.submitted_at = None;
    task.settled_at = None;
    task.status_note = None;
    task.progress = None;
    for step in &mut task.steps {
        step.status = StepStatus::Pending;
    }
    task.updated_at = Clock::now_utc();
    db.reopen_task(&task)?;
    app.emit(&db, Some(id), EventPayload::TaskChanged(task.clone()))?;
    Ok(Json(json!({"task":task})))
}
