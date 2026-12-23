use super::*;
#[derive(Deserialize)]
#[serde(untagged)]
enum Stepinput {
    Label(String),
    Full(Stepdetail),
}
#[derive(Deserialize)]
struct Stepdetail {
    id: Option<String>,
    label: String,
    #[serde(default)]
    status: StepStatus,
}
#[derive(Deserialize)]
pub struct Assignment {
    kind: TaskKind,
    assignee_agent_id: AgentId,
    issuer_agent_id: Option<AgentId>,
    title: String,
    summary: String,
    repair_budget: Option<u32>,
    #[serde(default)]
    material_ids: Vec<MaterialId>,
    #[serde(default)]
    item_id: Option<ItemId>,
    #[serde(default)]
    parent_task_id: Option<TaskId>,
    #[serde(default)]
    phase: Option<TaskPhase>,
    #[serde(default)]
    progress: Option<u8>,
    #[serde(default)]
    status_note: Option<String>,
    #[serde(default)]
    steps: Vec<Stepinput>,
    #[serde(default)]
    wake: bool,
}
#[derive(Deserialize)]
pub struct Stepupdate {
    id: String,
    status: StepStatus,
    #[serde(default)]
    label: Option<String>,
}
#[derive(Deserialize)]
pub struct Progress {
    phase: Option<TaskPhase>,
    progress: Option<u8>,
    #[serde(
        default = "crate::routes::template::missing_opt",
        deserialize_with = "crate::routes::template::present_opt"
    )]
    status_note: Option<Option<String>>,
    steps: Option<Vec<Stepinput>>,
    #[serde(default)]
    step_updates: Vec<Stepupdate>,
}
fn clean_note(raw: String) -> Option<String> {
    let line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then_some(line)
}
fn next_step_id(used: &mut std::collections::HashSet<String>, next: &mut usize) -> String {
    loop {
        let candidate = format!("s{}", *next);
        *next += 1;
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}
fn to_task_step(
    item: Stepinput,
    used: &mut std::collections::HashSet<String>,
    next: &mut usize,
) -> Api<TaskStep> {
    let (raw_id, raw_label, status) = match item {
        Stepinput::Label(l) => (None, l, StepStatus::Pending),
        Stepinput::Full(d) => (d.id, d.label, d.status),
    };
    let label = raw_label.trim().to_string();
    if label.is_empty() {
        return Err(Failure(StatusCode::BAD_REQUEST, "empty step label".into()));
    }
    let id = match raw_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(id) => id.to_string(),
        None => next_step_id(used, next),
    };
    Ok(TaskStep { id, label, status })
}
fn normalize_steps(raw: Vec<Stepinput>) -> Api<Vec<TaskStep>> {
    let mut used = std::collections::HashSet::new();
    for item in &raw {
        if let Stepinput::Full(d) = item
            && let Some(id) = d.id.as_deref().map(str::trim).filter(|s| !s.is_empty())
        {
            used.insert(id.to_string());
        }
    }
    let mut next = 1usize;
    raw.into_iter()
        .map(|item| to_task_step(item, &mut used, &mut next))
        .collect()
}
fn kind_slug(kind: TaskKind) -> &'static str {
    match kind {
        TaskKind::Implement => "implement",
        TaskKind::Verify => "verify",
        TaskKind::Repair => "repair",
        TaskKind::Decide => "decide",
        TaskKind::Investigate => "investigate",
    }
}
pub(super) type Wakebundle = (
    Post,
    Vec<AgentId>,
    Vec<(MaterialId, String)>,
    Option<inbox::TaskNotice>,
);
fn task_wake(
    app: &App,
    db: &mut Store,
    id: GroupId,
    sender: Option<AgentId>,
    task: &Task,
    action: &str,
    suffix: &str,
) -> Api<Wakebundle> {
    let assignee = agent(db, id, task.assignee_agent_id)?;
    let materials = validate(db, id, &task.material_ids)?;
    let actor = match sender {
        Some(aid) => agent(db, id, aid)?.name,
        None => "Operator".into(),
    };
    let targets =
        if assignee.active_lease.is_some() && !assignee.is_retired() && Some(assignee.id) != sender
        {
            vec![assignee.id]
        } else {
            Vec::new()
        };
    let event = if action == "rejected" {
        "task_rejected"
    } else {
        "task_assigned"
    };
    let post = system_post(
        app,
        db,
        id,
        event,
        format!("@{} {suffix}", assignee.name),
        vec![assignee.name],
        targets.clone(),
        task.material_ids.clone(),
    )?;
    if let Some(aid) = sender {
        advance_cursor_contiguous(app, db, id, aid, post.seq)?;
    }
    let detail = if action == "rejected" {
        task.verdict.clone()
    } else {
        task.summary.clone()
    };
    let notice = inbox::TaskNotice {
        id: task.id,
        kind: kind_slug(task.kind).into(),
        action: action.into(),
        actor,
        title: task.title.clone(),
        detail,
    };
    Ok((post, targets, materials, Some(notice)))
}
fn require_item(db: &Store, gid: GroupId, item_id: Option<ItemId>) -> Api<Option<Item>> {
    let Some(iid) = item_id else {
        return Ok(None);
    };
    let item = db
        .get_item(iid)?
        .filter(|it| it.group_id == gid)
        .ok_or(StatusCode::BAD_REQUEST)?;
    Ok(Some(item))
}
pub async fn assign(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(t): Json<Assignment>,
) -> Created {
    let (task, wake) = {
        let mut db = app.db.lock().await;
        let issuer_agent_id = author(mode.scope_or_parent_leader(&db, id)?, t.issuer_agent_id)?;
        crate::routes::group::ensure_active(&db, id)?;
        if let Some(aid) = t.issuer_agent_id {
            agent(&db, id, aid)?;
        }
        agent(&db, id, t.assignee_agent_id)?;
        validate(&db, id, &t.material_ids)?;
        if let Some(pid) = t.parent_task_id {
            db.get_task(pid)?
                .filter(|pt| pt.group_id == id)
                .ok_or(StatusCode::BAD_REQUEST)?;
        }
        let linked_item = require_item(&db, id, t.item_id)?;
        let steps = normalize_steps(t.steps)?;
        let now = Clock::now_utc();
        let mut task = Task {
            id: TaskId::new(),
            group_id: id,
            kind: t.kind,
            assignee_agent_id: t.assignee_agent_id,
            issuer_agent_id,
            status: TaskStatus::Open,
            repair_budget: t.repair_budget.unwrap_or(1),
            repair_count: 0,
            title: t.title,
            summary: Some(t.summary),
            material_ids: t.material_ids,
            verdict: None,
            item_id: t.item_id,
            parent_task_id: t.parent_task_id,
            phase: t.phase.unwrap_or(TaskPhase::Queued),
            progress: t.progress.map(|p| p.min(100)),
            status_note: t.status_note.and_then(clean_note),
            steps,
            started_at: None,
            submitted_at: None,
            settled_at: None,
            created_at: now,
            updated_at: now,
        };
        task.touch_started(now);
        if task.progress.is_none() && !task.steps.is_empty() {
            task.recompute_progress();
        }
        if task.phase == TaskPhase::Review && task.submitted_at.is_none() {
            task.submitted_at = Some(now);
        }
        if task.phase == TaskPhase::Done {
            if task.progress.is_none() {
                task.progress = Some(100);
            }
            if task.settled_at.is_none() {
                task.settled_at = Some(now);
            }
        }
        db.create_task(&task)?;
        if let Some(mut item) = linked_item
            && !item.task_ids.contains(&task.id)
        {
            item.task_ids.push(task.id);
            item.updated_at = now;
            db.update_item(&item)?;
            app.emit(&db, Some(id), EventPayload::ItemChanged(item))?;
        }
        app.emit(&db, Some(id), EventPayload::TaskChanged(task.clone()))?;
        let wake = if t.wake {
            let msg = format!(
                "Assigned task {} ({}): {}",
                task.id,
                kind_slug(task.kind),
                task.title
            );
            Some(task_wake(
                &app,
                &mut db,
                id,
                issuer_agent_id,
                &task,
                "assigned",
                &msg,
            )?)
        } else {
            None
        };
        (task, wake)
    };
    if let Some((post, targets, materials, notice)) = wake {
        enqueue_wake(&app, id, &post, targets, materials, notice).await;
    }
    if task.kind == TaskKind::Decide {
        let group = app.db.lock().await.get_group(id)?;
        if let Some(group) = group.filter(|g| !g.is_child() && !g.is_retired()) {
            let app = app.clone();
            let title = task.title.clone();
            tokio::spawn(async move {
                inbox::secretary::notify_decision(&app, "decide_task", &group, &title).await;
            });
        }
    }
    Ok((StatusCode::CREATED, Json(json!({"task": task}))))
}
#[derive(Deserialize)]
pub struct Transition {
    action: String,
    verdict: Option<String>,
    material_ids: Option<Vec<MaterialId>>,
    #[serde(default)]
    wake: bool,
    #[serde(default)]
    settle: bool,
    notify: Option<String>,
    #[serde(default)]
    keep_agent: bool,
}
fn resolve_lease(db: &Store, id: GroupId, task: &Task, worker: Option<Lease>) -> Api<Lease> {
    if let Some(l) = worker {
        return Ok(l);
    }
    let lid = agent(db, id, task.assignee_agent_id)?
        .active_lease
        .ok_or(StatusCode::CONFLICT)?;
    Ok(db.get_lease(lid)?.ok_or(StatusCode::CONFLICT)?)
}
pub async fn transition(
    State(app): State<App>,
    mode: Mode,
    Path((id, tid)): Path<(GroupId, TaskId)>,
    Json(t): Json<Transition>,
) -> Api {
    use TaskStatus::*;
    if t.settle && t.action != "verify" {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let next = match t.action.as_str() {
        "submit" => Submitted,
        "repair" => Repairing,
        "verify" => Verified,
        "reject" => Rejected,
        "settle" => Settled,
        "cancel" => Cancelled,
        _ => return Err(StatusCode::BAD_REQUEST.into()),
    };
    let (updated, wake, submitted, retired, settled_agent) = {
        let mut db = app.db.lock().await;
        let worker = mode.scope_or_parent_leader(&db, id)?;
        let task = db
            .get_task(tid)?
            .filter(|item| item.group_id == id)
            .ok_or(StatusCode::NOT_FOUND)?;
        let lease = resolve_lease(&db, id, &task, worker.clone())?;
        if let Some(ids) = &t.material_ids {
            validate(&db, id, ids)?;
        }
        let recipient = notify::recipient(&db, &task, next, t.wake, t.notify.as_deref())?;
        let mut updated = if t.settle && task.status == Verified {
            db.transition_task(tid, Settled, lease.id, lease.generation)?
        } else {
            let verified = db.transition_task(tid, next, lease.id, lease.generation)?;
            if t.settle {
                db.transition_task(tid, Settled, lease.id, lease.generation)?
            } else {
                verified
            }
        };
        if let Some(ids) = t.material_ids {
            updated.material_ids = ids
        }
        if t.verdict.is_some() {
            updated.verdict = t.verdict
        }
        db.update_task(&updated)?;
        let wake = if let Some(target) = recipient {
            Some(notify::submitted(&app, &mut db, &updated, target)?)
        } else if t.wake && next == Rejected {
            let msg = format!(
                "Rejected task {}: {} ({})",
                updated.id,
                updated.title,
                updated.verdict.as_deref().unwrap_or_default()
            );
            Some(task_wake(
                &app,
                &mut db,
                id,
                worker.map(|l| l.agent_id),
                &updated,
                "rejected",
                &msg,
            )?)
        } else {
            None
        };
        let submitted = next == Submitted;
        let settled_agent = if matches!(next, Settled | Cancelled) && !t.keep_agent {
            Some(task.assignee_agent_id)
        } else {
            None
        };
        let retired = if submitted {
            scout::auto_settle(&app, &mut db, id, &lease, &mut updated)?
        } else {
            None
        };
        app.emit(&db, Some(id), EventPayload::TaskChanged(updated.clone()))?;
        (updated, wake, submitted, retired, settled_agent)
    };
    if let Some((post, targets, materials, notice)) = wake {
        enqueue_wake(&app, id, &post, targets, materials, notice).await;
    }
    if let Some(aid) = settled_agent {
        let _ = crate::routes::agent::prune::retire_finished(
            &app,
            id,
            aid,
            "auto-retired on task settlement",
            true,
        )
        .await;
    }
    let auto_settled = retired.is_some();
    if let Some(scout_agent) = retired {
        scout::cleanup_retired(app.clone(), id, scout_agent);
    }
    if submitted {
        let guide = crate::routes::agent::guidance::submit_guidance();
        let body = if auto_settled {
            json!({"task": updated, "auto_settled": true, "guidance": guide})
        } else {
            json!({"task": updated, "guidance": guide})
        };
        return Ok(Json(body));
    }
    Ok(Json(json!({"task": updated})))
}
fn apply_step_updates(steps: &mut [TaskStep], updates: Vec<Stepupdate>) -> Api<bool> {
    if updates.is_empty() {
        return Ok(false);
    }
    for upd in updates {
        let Some(step) = steps.iter_mut().find(|s| s.id == upd.id) else {
            return Err(Failure(
                StatusCode::BAD_REQUEST,
                format!("unknown step id: {}", upd.id),
            ));
        };
        step.status = upd.status;
        if let Some(raw) = upd.label {
            let trimmed = raw.trim().to_string();
            if trimmed.is_empty() {
                return Err(Failure(StatusCode::BAD_REQUEST, "empty step label".into()));
            }
            step.label = trimmed;
        }
    }
    Ok(true)
}
pub async fn progress(
    State(app): State<App>,
    mode: Mode,
    Path((id, tid)): Path<(GroupId, TaskId)>,
    Json(input): Json<Progress>,
) -> Api {
    let db = app.db.lock().await;
    let lease = mode.scope_or_parent_leader(&db, id)?;
    let mut task = db
        .get_task(tid)?
        .filter(|item| item.group_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    if let Some(l) = lease {
        let caller = agent(&db, id, l.agent_id)?;
        let deputy_owner = caller.tags.iter().any(|t| t == "secretary:deputy")
            && task.issuer_agent_id == Some(caller.id);
        if caller.id != task.assignee_agent_id && !caller.is_leader() && !deputy_owner {
            return Err(StatusCode::FORBIDDEN.into());
        }
    }
    let expected = task.updated_at;
    let now = Clock::now_utc();
    if let Some(phase) = input.phase {
        task.phase = phase;
    }
    match input.status_note {
        Some(Some(raw)) => task.status_note = clean_note(raw),
        Some(None) => task.status_note = None,
        None => {}
    }
    let mut steps_touched = false;
    if let Some(raw_steps) = input.steps {
        task.steps = normalize_steps(raw_steps)?;
        steps_touched = true;
    }
    if apply_step_updates(&mut task.steps, input.step_updates)? {
        steps_touched = true;
    }
    if let Some(p) = input.progress {
        task.progress = Some(p.min(100));
    } else if !task.steps.is_empty() && (steps_touched || task.progress.is_none()) {
        task.recompute_progress();
    }
    task.touch_started(now);
    task.updated_at = now;
    db.progress_task(&task, expected)?;
    app.emit(&db, Some(id), EventPayload::TaskChanged(task.clone()))?;
    Ok(Json(json!({"task": task})))
}
