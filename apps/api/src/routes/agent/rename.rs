use super::super::*;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Rename {
    name: String,
}

pub async fn rename(
    State(app): State<App>,
    mode: Mode,
    Path((id, aid)): Path<(GroupId, AgentId)>,
    Json(input): Json<Rename>,
) -> Api {
    let mut db = app.db.lock().await;
    let mut agent = db
        .get_agent(aid)?
        .filter(|a| a.group_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    if agent.is_retired() {
        return Err(StatusCode::CONFLICT.into());
    }
    if input.name.is_empty()
        || input.name.chars().count() > 48
        || input.name.starts_with('@')
        || is_reserved_agent_name(&input.name)
        || input
            .name
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    if db
        .list_agents(id)?
        .into_iter()
        .any(|a| a.id != aid && !a.is_retired() && a.name.eq_ignore_ascii_case(&input.name))
    {
        return Err(Failure(
            StatusCode::CONFLICT,
            "agent name already exists".into(),
        ));
    }
    let lease = mode.lease(&db)?;
    let secretary = db.get_secretary_config()?.group_id == Some(id);
    let allowed = matches!(mode, Mode::Operator)
        || mode.operator_or_leader(&db, id).is_ok_and(|v| v.is_some())
        || (secretary && mode.secretary_executive(&db).is_ok_and(|v| v.is_some()))
        || lease.is_some_and(|l| l.group_id == id && l.agent_id == aid && !agent.is_retired());
    if !allowed {
        return Err(StatusCode::FORBIDDEN.into());
    }
    let old = agent.name.clone();
    agent.name = input.name;
    db.update_agent(&agent)?;
    app.emit(&db, Some(id), EventPayload::AgentChanged(agent.clone()))?;
    crate::routes::board::system_post(
        &app,
        &mut db,
        id,
        "agent_renamed",
        format!("{old} -> {}", agent.name),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    )?;
    Ok(Json(json!({"agent": agent})))
}

#[derive(Deserialize)]
pub struct Tags {
    tags: Vec<String>,
}

pub async fn tags(
    State(app): State<App>,
    mode: Mode,
    Path((id, aid)): Path<(GroupId, AgentId)>,
    Json(input): Json<Tags>,
) -> Api {
    let db = app.db.lock().await;
    mode.operator_or_leader(&db, id)?;
    let mut a = agent(&db, id, aid)?;
    a.tags = replace_user_tags(&a.tags, input.tags)
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e.to_string()))?;
    db.update_agent(&a)?;
    app.emit(&db, Some(id), EventPayload::AgentChanged(a.clone()))?;
    Ok(Json(json!({"agent": a})))
}
