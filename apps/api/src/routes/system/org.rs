use super::*;

fn caller_agent(mode: &Mode, db: &Store) -> Api<Option<(Lease, Agent)>> {
    let Some(lease) = mode.lease(db)? else {
        return Ok(None);
    };
    let agent = db
        .get_agent(lease.agent_id)?
        .filter(|a| !a.is_retired())
        .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(Some((lease, agent)))
}

fn role_name(agent: &Agent) -> &'static str {
    if agent.is_leader() {
        "leader"
    } else {
        "worker"
    }
}

fn agent_summary(agent: &Agent) -> Value {
    json!({
        "id": agent.id,
        "name": agent.name,
        "tag": IdentityTag::Agent(agent.name.clone()).canonical(),
        "role": role_name(agent),
        "tags": agent.tags,
        "harness": agent.harness,
        "model": agent.model,
        "turn_state": agent.turn_state,
    })
}

pub async fn org(State(app): State<App>, mode: Mode) -> Api {
    let db = app.db.lock().await;
    caller_agent(&mode, &db)?;
    let secretary_group_id = db.get_secretary_config()?.group_id;
    let mut groups = Vec::new();
    for group in db.list_groups()? {
        if group.is_retired() {
            continue;
        }
        let agents: Vec<Value> = db
            .list_agents(group.id)?
            .into_iter()
            .filter(|a| !a.is_retired())
            .map(|a| agent_summary(&a))
            .collect();
        groups.push(json!({
            "id": group.id,
            "title": group.title,
            "status": group.status,
            "parent_group_id": group.parent_group_id,
            "labels": group.labels,
            "agents": agents,
        }));
    }
    Ok(Json(json!({
        "principal": {
            "handle": HUMAN_HANDLE,
            "tag": HUMAN_TAG,
            "display": HUMAN_HANDLE,
        },
        "secretary_group_id": secretary_group_id,
        "groups": groups,
    })))
}

pub async fn identity(State(app): State<App>, mode: Mode) -> Api {
    let db = app.db.lock().await;
    match caller_agent(&mode, &db)? {
        None => Ok(Json(json!({
            "kind": "human",
            "handle": HUMAN_HANDLE,
            "tag": HUMAN_TAG,
            "display": HUMAN_HANDLE,
        }))),
        Some((lease, agent)) => {
            let group_title = db
                .get_group(lease.group_id)?
                .map(|g| g.title)
                .unwrap_or_default();
            Ok(Json(json!({
                "kind": "agent",
                "agent_id": agent.id,
                "group_id": lease.group_id,
                "name": agent.name,
                "tag": IdentityTag::Agent(agent.name.clone()).canonical(),
                "role": role_name(&agent),
                "tags": agent.tags,
                "group_title": group_title,
            })))
        }
    }
}
