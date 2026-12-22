use super::*;

fn stamp(value: Clock) -> String {
    value
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

fn compact(t: &Task) -> Value {
    let done = t
        .steps
        .iter()
        .filter(|s| s.status == StepStatus::Done)
        .count();
    json!({
        "id": t.id,
        "group_id": t.group_id,
        "kind": t.kind,
        "assignee_agent_id": t.assignee_agent_id,
        "issuer_agent_id": t.issuer_agent_id,
        "status": t.status,
        "phase": t.phase,
        "progress": t.progress,
        "status_note": t.status_note,
        "repair_budget": t.repair_budget,
        "repair_count": t.repair_count,
        "title": t.title,
        "verdict": t.verdict,
        "item_id": t.item_id,
        "parent_task_id": t.parent_task_id,
        "material_ids": t.material_ids,
        "step_count": t.steps.len(),
        "steps_done": done,
        "summary_bytes": t.summary.as_deref().map_or(0, str::len),
        "created_at": stamp(t.created_at),
        "updated_at": stamp(t.updated_at),
        "started_at": t.started_at.map(stamp),
        "submitted_at": t.submitted_at.map(stamp),
        "settled_at": t.settled_at.map(stamp),
    })
}

#[derive(Default, Deserialize)]
pub struct Taskfilter {
    assignee_agent_id: Option<AgentId>,
    status: Option<TaskStatus>,
    #[serde(default)]
    open: bool,
    #[serde(default)]
    brief: bool,
}

pub async fn tasks(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Query(q): Query<Taskfilter>,
) -> Api {
    let db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    let mut items = db.list_tasks(id)?;
    if let Some(aid) = q.assignee_agent_id {
        items.retain(|t| t.assignee_agent_id == aid);
    }
    if let Some(status) = q.status {
        items.retain(|t| t.status == status);
    }
    if q.open {
        items.retain(|t| t.status.is_open_work());
    }
    if q.brief {
        let tasks: Vec<Value> = items.iter().map(compact).collect();
        return Ok(Json(json!({"tasks": tasks})));
    }
    Ok(Json(json!({"tasks": items})))
}
