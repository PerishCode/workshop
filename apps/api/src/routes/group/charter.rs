use super::*;

pub(super) fn child_parent_error() -> Failure {
    Failure(
        StatusCode::BAD_REQUEST,
        "parent group is already a child".into(),
    )
}

pub(super) fn apply_bylaws(
    group: &mut Group,
    scope: Option<String>,
    bylaws: Option<String>,
) -> Api<()> {
    let prev_scope = group.scope.clone();
    let prev_goal = group.goal.clone();
    if let Some(raw) = scope {
        group.scope = clean_scope(&raw).map_err(|_| StatusCode::BAD_REQUEST)?;
    }
    if let Some(raw) = bylaws {
        group.goal = clean_bylaws(&raw).map_err(|_| StatusCode::BAD_REQUEST)?;
    }
    if group.scope != prev_scope || group.goal != prev_goal {
        group.bylaws_rev = group.bylaws_rev.saturating_add(1);
    }
    Ok(())
}

pub(super) struct SyncCounts {
    pub in_sync: usize,
    pub stale: usize,
    pub detached: usize,
    pub agents: Vec<Value>,
}

fn sync_row(
    agent: &Agent,
    lease: Option<Lease>,
    charter_rev: u64,
    bylaws_rev: u64,
) -> (&'static str, Value) {
    let role = if agent.is_leader() {
        "leader"
    } else {
        "worker"
    };
    let (status, matched, lease_id, c_rev, b_rev) = match lease {
        Some(l) if l.charter_rev == charter_rev && l.bylaws_rev == bylaws_rev => (
            "in_sync",
            true,
            Some(l.id),
            Some(l.charter_rev),
            Some(l.bylaws_rev),
        ),
        Some(l) => (
            "stale",
            false,
            Some(l.id),
            Some(l.charter_rev),
            Some(l.bylaws_rev),
        ),
        None => ("detached", false, None, None, None),
    };
    (
        status,
        json!({
            "agent_id": agent.id,
            "name": agent.name,
            "role": role,
            "lease_id": lease_id,
            "charter_rev": c_rev,
            "bylaws_rev": b_rev,
            "in_sync": matched,
            "status": status,
        }),
    )
}

pub(super) fn group_sync(db: &Store, group: &Group, charter_rev: u64) -> Api<SyncCounts> {
    let mut in_sync = 0;
    let mut stale = 0;
    let mut detached = 0;
    let mut agents = Vec::new();
    for agent in db
        .list_agents(group.id)?
        .into_iter()
        .filter(|a| !a.is_retired())
    {
        let lease = agent
            .active_lease
            .and_then(|lid| db.get_lease(lid).ok().flatten())
            .filter(|l| l.active);
        let (status, row) = sync_row(&agent, lease, charter_rev, group.bylaws_rev);
        match status {
            "in_sync" => in_sync += 1,
            "stale" => stale += 1,
            _ => detached += 1,
        }
        agents.push(row);
    }
    Ok(SyncCounts {
        in_sync,
        stale,
        detached,
        agents,
    })
}

#[derive(Deserialize)]
pub(crate) struct PatchCharter {
    body: String,
}

pub(crate) async fn get(State(app): State<App>, mode: Mode) -> Api {
    let db = app.db.lock().await;
    mode.lease(&db)?;
    Ok(Json(json!({"charter": db.get_charter()?})))
}

pub(crate) async fn patch(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<PatchCharter>,
) -> Api {
    let db = app.db.lock().await;
    mode.secretary_leader(&db)?;
    let body = clean_charter_body(&input.body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let mut charter = db.get_charter()?;
    if charter.body != body {
        charter.body = body;
        charter.rev = charter.rev.saturating_add(1);
        charter.updated_at = Clock::now_utc();
        db.save_charter(&charter)?;
        app.emit(&db, None, EventPayload::CharterChanged(charter.clone()))?;
    }
    Ok(Json(json!({"charter": charter})))
}

#[derive(Default, Deserialize)]
pub(crate) struct PromptQuery {
    role: Option<String>,
}

fn leader_hierarchy(db: &Store, group: &Group) -> Api<crate::bridge::HierarchyHint> {
    if let Some(parent_id) = group.parent_group_id {
        let parent_title = db
            .get_group(parent_id)?
            .map(|p| p.title)
            .unwrap_or_else(|| parent_id.to_string());
        return Ok(crate::bridge::HierarchyHint::L2Leader {
            parent_title,
            parent_id,
        });
    }
    if db.get_secretary_config()?.group_id == Some(group.id) {
        return Ok(crate::bridge::HierarchyHint::Secretary);
    }
    Ok(crate::bridge::HierarchyHint::L1Leader)
}

pub(crate) async fn prompt(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Query(q): Query<PromptQuery>,
) -> Api {
    let db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    let group = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let charter = db.get_charter()?;
    let sync = group_sync(&db, &group, charter.rev)?;
    let feedback_enabled = db
        .get_feedback_config()?
        .group_id
        .is_some_and(|gid| gid != id);
    let leader_agent = group
        .leader_agent_id
        .and_then(|aid| db.get_agent(aid).ok().flatten())
        .filter(|a| !a.is_retired());
    let l_notes = crate::bridge::role_notes(feedback_enabled, &leader_hierarchy(&db, &group)?);
    let l_refs: Vec<&str> = l_notes.iter().map(String::as_str).collect();
    let w_notes = crate::bridge::role_notes(feedback_enabled, &crate::bridge::HierarchyHint::None);
    let w_refs: Vec<&str> = w_notes.iter().map(String::as_str).collect();
    let is_secretary = !group.is_child() && db.get_secretary_config()?.group_id == Some(group.id);
    let effective_bylaws = group
        .goal
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .or_else(|| is_secretary.then_some(workshop_core::default_secretary_bylaws()));
    let pg = workshop_core::PromptGroup {
        title: &group.title,
        scope: group.scope.as_deref(),
        bylaws: effective_bylaws,
        rev: group.bylaws_rev,
        leader_name: leader_agent.as_ref().map(|a| a.name.as_str()),
    };
    let l_tags = vec![SYSTEM_LEADER.to_string()];
    let w_tags = vec![SYSTEM_WORKER.to_string()];
    let d_tags = vec![SYSTEM_WORKER.to_string(), "secretary:deputy".to_string()];
    let leader_prompt = workshop_core::compose_system_prompt(&workshop_core::PromptInput {
        harness: leader_agent
            .as_ref()
            .map(|a| a.harness)
            .unwrap_or(HarnessKind::Codex),
        group_id: group.id,
        agent_id: leader_agent
            .as_ref()
            .map(|a| a.id)
            .unwrap_or(AgentId(uuid::Uuid::nil())),
        agent_name: leader_agent
            .as_ref()
            .map(|a| a.name.as_str())
            .unwrap_or("Leader"),
        tags: leader_agent
            .as_ref()
            .map(|a| a.tags.as_slice())
            .unwrap_or(&l_tags),
        is_secretary,
        charter: &charter,
        group: Some(workshop_core::PromptGroup {
            title: pg.title,
            scope: pg.scope,
            bylaws: pg.bylaws,
            rev: pg.rev,
            leader_name: pg.leader_name,
        }),
        role_notes: &l_refs,
        seat_context: leader_agent.as_ref().and_then(|a| a.context.as_deref()),
    });
    let deputy_prompt = is_secretary.then(|| {
        workshop_core::compose_system_prompt(&workshop_core::PromptInput {
            harness: HarnessKind::Codex,
            group_id: group.id,
            agent_id: AgentId(uuid::Uuid::nil()),
            agent_name: "Deputy",
            tags: &d_tags,
            is_secretary: true,
            charter: &charter,
            group: Some(workshop_core::PromptGroup {
                title: pg.title,
                scope: pg.scope,
                bylaws: pg.bylaws,
                rev: pg.rev,
                leader_name: pg.leader_name,
            }),
            role_notes: &w_refs,
            seat_context: None,
        })
    });
    let worker_prompt = workshop_core::compose_system_prompt(&workshop_core::PromptInput {
        harness: HarnessKind::Codex,
        group_id: group.id,
        agent_id: AgentId(uuid::Uuid::nil()),
        agent_name: "Worker",
        tags: &w_tags,
        is_secretary,
        charter: &charter,
        group: Some(pg),
        role_notes: &w_refs,
        seat_context: None,
    });
    let mut prompts = json!({
        "leader": leader_prompt,
        "worker": worker_prompt,
    });
    if let Some(deputy) = deputy_prompt {
        prompts["deputy"] = json!(deputy);
    }
    let mut out = json!({
        "group_id": group.id,
        "group_title": group.title,
        "scope": group.scope,
        "bylaws": group.goal,
        "bylaws_rev": group.bylaws_rev,
        "charter": charter,
        "prompts": prompts,
        "agents": sync.agents,
        "sync": {
            "in_sync": sync.in_sync,
            "stale": sync.stale,
            "detached": sync.detached,
        },
    });
    if let Some(role) = q.role.as_deref() {
        let selected = match role {
            "leader" => out["prompts"]["leader"].clone(),
            "deputy" if is_secretary => out["prompts"]["deputy"].clone(),
            "worker" => out["prompts"]["worker"].clone(),
            _ => return Err(StatusCode::BAD_REQUEST.into()),
        };
        out["role"] = json!(role);
        out["prompt"] = selected;
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
pub struct Reorder {
    group_ids: Vec<GroupId>,
}
pub async fn reorder(State(app): State<App>, mode: Mode, Json(input): Json<Reorder>) -> Api {
    mode.operator()?;
    let mut db = app.db.lock().await;
    let groups = db.reorder_groups(&input.group_ids)?;
    let group_ids: Vec<GroupId> = groups.iter().map(|group| group.id).collect();
    app.emit(&db, None, EventPayload::GroupsReordered { group_ids })?;
    Ok(Json(json!({"groups": groups})))
}
