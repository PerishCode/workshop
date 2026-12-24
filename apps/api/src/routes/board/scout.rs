use super::*;
use std::time::Duration;
use uuid::Uuid;

const OS_SAFETY: &str = "OS safety: never probe stateful OS admin tools with --help or invoke OS management commands that can have write side effects (sfltool, tccutil, launchctl bootout/disable/remove, security delete/add/remove, pfctl, dscl, diskutil, defaults write/delete); inspect usage via man <cmd> or source/docs instead, and never pass --help blindly to stateful OS CLIs.";

fn agent_context() -> String {
    format!(
        "Read-only investigation only. {OS_SAFETY} Submit findings with task submit without --wake."
    )
}

fn task_summary(target: &str, prompt: &str) -> String {
    format!("Investigate target {target}. {OS_SAFETY} {prompt}")
}

#[derive(Deserialize)]
pub struct Fanout {
    title: Option<String>,
    prompt: Option<String>,
    targets: Vec<String>,
    cwd: Option<std::path::PathBuf>,
    timeout_secs: Option<u64>,
}

fn clean_targets(raw: &[String]) -> Api<Vec<String>> {
    let targets = raw
        .iter()
        .map(|target| target.trim().to_string())
        .filter(|target| !target.is_empty())
        .collect::<Vec<_>>();
    if !(2..=8).contains(&targets.len()) {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "targets must contain 2 to 8 non-empty entries".into(),
        ));
    }
    Ok(targets)
}

fn terminal(task: &Task) -> bool {
    matches!(
        task.status,
        TaskStatus::Submitted | TaskStatus::Verified | TaskStatus::Settled | TaskStatus::Cancelled
    )
}

fn agent_finished(agent: &Agent) -> bool {
    matches!(
        agent.turn_state,
        TurnState::Completed | TurnState::Failed | TurnState::Cancelled
    )
}

fn settle(app: &App, db: &Store, group: GroupId, mut task: Task) -> Task {
    if task.status != TaskStatus::Submitted {
        return task;
    }
    task.status = TaskStatus::Settled;
    task.settled_at = Some(Clock::now_utc());
    task.updated_at = Clock::now_utc();
    if db.update_task(&task).is_ok() {
        let _ = app.emit(db, Some(group), EventPayload::TaskChanged(task.clone()));
    }
    task
}

fn retire(app: &App, db: &Store, group: GroupId, agent: Agent) {
    retire_with(app, db, group, agent, "scout fan-out completed");
}

fn retire_with(app: &App, db: &Store, group: GroupId, mut agent: Agent, reason: &str) {
    if agent.is_retired() {
        return;
    }
    let now = Clock::now_utc();
    agent.retired_at = Some(now);
    agent.retire_reason = Some(reason.into());
    if db.update_agent(&agent).is_ok() {
        let _ = db.expire_timers_for_agent(agent.id, now);
        let _ = app.emit(db, Some(group), EventPayload::AgentChanged(agent));
    }
}

fn is_ephemeral_scout(agent: &Agent, task: &Task) -> bool {
    task.kind == TaskKind::Investigate
        && !agent.is_leader()
        && !agent.tags.iter().any(|t| t.starts_with("secretary:"))
        && agent.tags.iter().any(|t| t == "scout")
        && agent.tags.iter().any(|t| t == "read-only")
        && !agent.tags.iter().any(|t| t.starts_with("fanout:"))
}

pub(super) fn auto_settle(
    app: &App,
    db: &mut Store,
    group: GroupId,
    lease: &Lease,
    task: &mut Task,
) -> Api<Option<Agent>> {
    let Some(agent) = db.get_agent(task.assignee_agent_id)? else {
        return Ok(None);
    };
    if !is_ephemeral_scout(&agent, task) {
        return Ok(None);
    }
    db.transition_task(task.id, TaskStatus::Verified, lease.id, lease.generation)?;
    *task = db.transition_task(task.id, TaskStatus::Settled, lease.id, lease.generation)?;
    app.inbox.clear(agent.id);
    retire_with(
        app,
        db,
        group,
        agent.clone(),
        "read-only scout auto-settled on submit",
    );
    Ok(Some(agent))
}

async fn wait_idle(app: &App, lease: LeaseId) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while tokio::time::Instant::now() < deadline {
        let busy = {
            let db = app.db.lock().await;
            db.open_turn(lease).ok().flatten().is_some()
        };
        if !busy {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

pub(super) fn cleanup_retired(app: App, group: GroupId, agent: Agent) {
    tokio::spawn(async move {
        if let Some(lease) = agent.active_lease {
            wait_idle(&app, lease).await;
        }
        let _ = app.bridge.stop_agent(&agent).await;
        let mut db = app.db.lock().await;
        let Ok(Some(current)) = db.get_agent(agent.id) else {
            return;
        };
        if let Some(lease) = current.active_lease {
            let _ = crate::pump::retire(&app, &mut db, lease, false);
        }
        retire_with(
            &app,
            &db,
            group,
            current,
            "read-only scout auto-settled on submit",
        );
    });
}

fn all_terminal(db: &Store, ids: &[TaskId]) -> bool {
    ids.iter().all(|id| {
        let Some(task) = db.get_task(*id).ok().flatten() else {
            return true;
        };
        terminal(&task)
            || db
                .get_agent(task.assignee_agent_id)
                .ok()
                .flatten()
                .is_some_and(|agent| agent_finished(&agent))
    })
}

async fn cleanup(app: &App, group: GroupId, ids: &[TaskId]) {
    let agents = {
        let db = app.db.lock().await;
        let mut agents = Vec::new();
        for id in ids {
            let Ok(Some(task)) = db.get_task(*id) else {
                continue;
            };
            let task = settle(app, &db, group, task);
            let Ok(Some(agent)) = db.get_agent(task.assignee_agent_id) else {
                continue;
            };
            agents.push(agent);
        }
        agents
    };
    for agent in agents {
        let _ = app.bridge.stop_agent(&agent).await;
        let mut db = app.db.lock().await;
        if let Ok(Some(current)) = db.get_agent(agent.id) {
            if let Some(lease) = current.active_lease {
                let _ = crate::pump::retire(app, &mut db, lease, false);
            }
            retire(app, &db, group, current);
        }
    }
}

fn report_line(task: Task) -> String {
    format!(
        "{}\n{}\n\n",
        task.title,
        task.verdict
            .unwrap_or_else(|| task.summary.unwrap_or_default())
    )
}

pub async fn fanout(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(input): Json<Fanout>,
) -> Api<(StatusCode, Json<Value>)> {
    let targets = clean_targets(&input.targets)?;
    let initiator = {
        let db = app.db.lock().await;
        let allowed = matches!(mode, Mode::Operator)
            || mode.operator_or_leader(&db, id).is_ok_and(|_| true)
            || matches!(mode.secretary_member(&db), Ok(Some((_, ref group))) if group.id == id);
        if !allowed {
            return Err(StatusCode::FORBIDDEN.into());
        }
        let group = crate::routes::group::ensure_active(&db, id)?;
        match mode.lease(&db)? {
            Some(lease) if lease.group_id == id => Some(lease.agent_id),
            _ => group.leader_agent_id,
        }
    };
    let batch = Uuid::new_v4();
    let mut scouts = Vec::with_capacity(targets.len());
    for target in targets {
        let spec = serde_json::from_value(json!({
            "template": "pi-light",
            "name": format!("scout-{}", Uuid::new_v4().simple()),
            "tags": ["scout", "read-only", format!("fanout:{batch}")],
            "context": agent_context(),
            "cwd": input.cwd.clone(),
            "worktree": false,
            "task_kind": "investigate"
        }))
        .map_err(|_| Failure(StatusCode::BAD_REQUEST, "invalid scout spec".into()))?;
        let agent =
            crate::routes::agent::spawn(State(app.clone()), mode.clone(), Path(id), Json(spec))
                .await?;
        let aid = agent.1["agent"]["id"]
            .as_str()
            .ok_or(Failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                "spawn response missing agent".into(),
            ))?
            .parse::<AgentId>()
            .map_err(|_| Failure(StatusCode::INTERNAL_SERVER_ERROR, "invalid agent id".into()))?;
        let task = {
            let mut db = app.db.lock().await;
            let now = Clock::now_utc();
            let task_title = format!(
                "{}: {target}",
                input.title.as_deref().unwrap_or("scout-fanout")
            );
            let task_summary = task_summary(&target, input.prompt.as_deref().unwrap_or(""));
            let task = Task {
                id: TaskId::new(),
                group_id: id,
                kind: TaskKind::Investigate,
                assignee_agent_id: aid,
                issuer_agent_id: initiator,
                status: TaskStatus::Open,
                repair_budget: 1,
                repair_count: 0,
                title: task_title,
                summary: Some(task_summary),
                material_ids: Vec::new(),
                verdict: None,
                item_id: None,
                parent_task_id: None,
                phase: TaskPhase::Queued,
                progress: None,
                status_note: None,
                steps: Vec::new(),
                started_at: Some(now),
                submitted_at: None,
                settled_at: None,
                created_at: now,
                updated_at: now,
            };
            db.create_task(&task)?;
            app.emit(&db, Some(id), EventPayload::TaskChanged(task.clone()))?;
            let post = system_post(
                &app,
                &mut db,
                id,
                "task_assigned",
                format!("@{} {}", aid, task.title),
                vec![],
                vec![aid],
                vec![],
            )?;
            let notice = inbox::TaskNotice {
                id: task.id,
                kind: "investigate".into(),
                action: "assigned".into(),
                actor: "Operator".into(),
                title: task.title.clone(),
                detail: task.summary.clone(),
            };
            drop(db);
            enqueue_wake(&app, id, &post, vec![aid], Vec::new(), Some(notice)).await;
            task
        };
        scouts.push(json!({"target": target, "agent_id": aid, "task_id": task.id}));
    }
    let task_ids = scouts
        .iter()
        .filter_map(|item| item["task_id"].as_str())
        .filter_map(|id| id.parse::<TaskId>().ok())
        .collect::<Vec<_>>();
    let app2 = app.clone();
    let title = input.title.unwrap_or_else(|| batch.to_string());
    tokio::spawn(async move {
        let deadline = tokio::time::Instant::now()
            + Duration::from_secs(input.timeout_secs.unwrap_or(600).clamp(30, 1800));
        loop {
            let done = {
                let db = app2.db.lock().await;
                all_terminal(&db, &task_ids)
            };
            if done || tokio::time::Instant::now() >= deadline {
                break;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        let mut db = app2.db.lock().await;
        let mut report = String::new();
        for tid in &task_ids {
            if let Ok(Some(task)) = db.get_task(*tid) {
                report.push_str(&report_line(task));
            }
        }
        if let Ok(material) = db.create_material(Material {
            id: MaterialId::new(),
            group_id: id,
            name: format!("scout-fanout: {title}"),
            version: 0,
            kind: MaterialKind::Report,
            content: report,
            author_agent_id: initiator,
            created_at: Clock::now_utc(),
        }) {
            let material_ref = (material.id, material.name.clone());
            if let Ok(post) = system_post(
                &app2,
                &mut db,
                id,
                "scout_fanout_submitted",
                format!("Scout fan-out completed: {title}"),
                vec![],
                initiator.into_iter().collect(),
                vec![material.id],
            ) {
                let _ = app2.emit(&db, Some(id), EventPayload::MaterialCreated(material));
                drop(db);
                let wake = post.woke_agent_ids.clone();
                enqueue_wake(&app2, id, &post, wake, vec![material_ref], None).await;
                cleanup(&app2, id, &task_ids).await;
            }
        }
    });
    Ok((
        StatusCode::CREATED,
        Json(json!({"batch_id": batch, "scouts": scouts})),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_guardrail(text: &str) {
        assert!(text.contains("sfltool"));
        assert!(text.contains("tccutil"));
        assert!(text.contains("man <cmd>"));
        assert!(text.contains("never pass --help blindly"));
    }

    #[test]
    fn fanout_prompts_include_os_safety_guardrail() {
        assert_guardrail(&agent_context());
        assert_guardrail(&task_summary("apps/cli", "check launchd"));
    }
}
