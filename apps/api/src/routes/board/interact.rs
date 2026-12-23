use super::{
    hop::{Start, start},
    *,
};
use crate::inbox::interact::{pending_wake, wake};
use workshop_core::validate_schema;

#[derive(Deserialize)]
pub struct Create {
    #[serde(default)]
    source_group_id: Option<GroupId>,
    title: String,
    #[serde(default)]
    facts: Vec<String>,
    schema: Value,
    #[serde(default)]
    target: Option<InteractionTarget>,
    #[serde(default)]
    route: Option<InteractionRoute>,
    #[serde(default)]
    priority: Option<InteractionPriority>,
    #[serde(default)]
    ttl_secs: Option<u64>,
    #[serde(default)]
    on_timeout: Option<TimeoutPolicy>,
    #[serde(default)]
    task_id: Option<TaskId>,
    #[serde(default)]
    dispatch_id: Option<DispatchId>,
    #[serde(default)]
    material_id: Option<MaterialId>,
    #[serde(default)]
    discuss: bool,
    #[serde(default)]
    action: Option<InteractionAction>,
}

fn bad(message: impl Into<String>) -> Failure {
    Failure(StatusCode::BAD_REQUEST, message.into())
}

fn active_agent(db: &Store, id: AgentId) -> bool {
    db.get_agent(id)
        .ok()
        .flatten()
        .is_some_and(|agent| agent.retired_at.is_none())
}

fn source_group(
    mode: &Mode,
    db: &Store,
    requested: Option<GroupId>,
) -> Api<(GroupId, Option<Lease>)> {
    let lease = mode.lease(db)?;
    match (&lease, requested) {
        (Some(l), None) => Ok((l.group_id, lease.clone())),
        (Some(l), Some(g)) if g == l.group_id => Ok((g, lease.clone())),
        (Some(_), Some(_)) => Err(StatusCode::FORBIDDEN.into()),
        (None, Some(g)) => Ok((g, None)),
        (None, None) => Err(bad("source_group_id required")),
    }
}

fn check_input(
    db: &Store,
    group_id: GroupId,
    req: &Create,
    policy: TimeoutPolicy,
) -> Api<Vec<String>> {
    let title = req.title.trim();
    validate_budget(title, &req.facts, &req.schema).map_err(|error| bad(format!("{error}; condense facts or attach full context with --material <UUID>, or use --discuss for a compact session invite")))?;
    validate_schema(&req.schema, policy).map_err(bad)?;
    let owned = |id: TaskId| {
        db.get_task(id)
            .map(|t| t.is_some_and(|t| t.group_id == group_id))
    };
    let linked = req.task_id.into_iter().chain(match &req.action {
        Some(InteractionAction::SettleTask { task_id, .. }) => Some(*task_id),
        _ => None,
    });
    for id in linked {
        if !owned(id)? {
            return Err(bad("task not found in source group"));
        }
    }
    Ok(req.facts.iter().map(|f| f.trim().to_string()).collect())
}

pub async fn create(State(app): State<App>, mode: Mode, Json(req): Json<Create>) -> Created {
    let (item, frame) = {
        let db = app.db.lock().await;
        let (group_id, lease) = source_group(&mode, &db, req.source_group_id)?;
        let group = crate::routes::group::ensure_active(&db, group_id)?;
        let caller = lease
            .as_ref()
            .map(|l| db.get_agent(l.agent_id))
            .transpose()?
            .flatten();
        let priority = req.priority.unwrap_or_default();
        let origin = Start {
            target: req.target.clone(),
            route: req.route,
            priority,
        };
        let ((target, holder), route) = start(&db, &group, caller.as_ref(), &origin)?;
        let is_human = target == InteractionTarget::Operator;
        let policy = req.on_timeout.unwrap_or(if is_human {
            TimeoutPolicy::Hold
        } else {
            TimeoutPolicy::default()
        });
        let facts = check_input(&db, group_id, &req, policy)?;
        if let Some(material_id) = req.material_id {
            let material = db.get_material(material_id)?.ok_or(StatusCode::NOT_FOUND)?;
            if material.group_id != group_id {
                return Err(StatusCode::FORBIDDEN.into());
            }
        }
        let ttl = req.ttl_secs.unwrap_or(if is_human {
            INTERACT_TTL_HUMAN_DEFAULT
        } else {
            INTERACT_TTL_DEFAULT
        });
        if !(INTERACT_TTL_MIN..=INTERACT_TTL_MAX).contains(&ttl) {
            return Err(bad("ttl_secs must be within 1..=86400"));
        }
        let now = Clock::now_utc();
        let item = Interaction {
            id: InteractionId::new(),
            source_group_id: group_id,
            consumer_group_id: None,
            source_agent_id: lease.as_ref().map(|l| l.agent_id),
            task_id: req.task_id,
            dispatch_id: req.dispatch_id,
            material_id: req.material_id,
            target,
            holder_group_id: holder,
            route,
            priority,
            title: req.title.trim().to_string(),
            facts,
            schema: req.schema,
            ttl_secs: ttl,
            expires_at: now + time::Duration::seconds(ttl as i64),
            on_timeout: policy,
            action: req.action,
            status: InteractionStatus::Pending,
            discuss: req.discuss,
            redacted_payload: None,
            secret_digests: Default::default(),
            secret_burned: false,
            note: None,
            resolved_by: None,
            created_at: now,
            updated_at: now,
            resolved_at: None,
        };
        db.create_interaction(&item)?;
        app.emit(
            &db,
            Some(group_id),
            EventPayload::InteractionChanged(item.clone()),
        )?;
        let frame = pending_wake(&db, &item);
        (item, frame)
    };
    let woke_agent = frame.as_ref().and_then(|f| f.agent_id);
    if let Some(frame) = frame {
        wake(&app, frame).await;
    }
    if item.route == InteractionRoute::Escalate {
        crate::bridge::channel::ack::callback::on_hierarchical_interaction(
            &app,
            item.source_group_id,
            item.id,
            item.dispatch_id,
            &item.title,
            woke_agent,
        )
        .await;
    }
    Ok((StatusCode::CREATED, Json(json!({"interaction": item}))))
}

#[derive(Default, Deserialize)]
pub struct Filter {
    status: Option<InteractionStatus>,
    target: Option<InteractionTarget>,
    group_id: Option<GroupId>,
    limit: Option<usize>,
}

pub async fn list(State(app): State<App>, mode: Mode, Query(q): Query<Filter>) -> Api {
    let db = app.db.lock().await;
    let scope = match mode.lease(&db)? {
        Some(l) if mode.secretary_member(&db).is_err() => Some(l.group_id),
        _ => q.group_id,
    };
    let target = q.target.clone();
    let items = db
        .list_interactions(q.status, target.clone(), scope, q.limit.unwrap_or(200))?
        .into_iter()
        .filter(|item| target.is_some() || !matches!(item.target, InteractionTarget::External(_)))
        .collect::<Vec<_>>();
    Ok(Json(json!({"interactions": items})))
}

pub(super) fn load(mode: &Mode, db: &Store, id: InteractionId) -> Api<Interaction> {
    let item = db.get_interaction(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if !hop::visible(mode, db, &item)? {
        return Err(StatusCode::FORBIDDEN.into());
    }
    Ok(item)
}

pub async fn show(State(app): State<App>, mode: Mode, Path(id): Path<InteractionId>) -> Api {
    let db = app.db.lock().await;
    let item = load(&mode, &db, id)?;
    let source_group_context = source_human_hint(&db, item.source_group_id)?;
    let material_summary = item.material_id.and_then(|id| db.get_material(id).ok().flatten()).map(|material| json!({"id": material.id, "name": material.name, "kind": material.kind, "bytes": material.content.len()}));
    Ok(Json(
        json!({"interaction": item, "source_group_context": source_group_context, "material_summary": material_summary}),
    ))
}

#[derive(Deserialize)]
pub struct MaterialQuery {
    interaction_id: Option<InteractionId>,
}

pub async fn material(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<MaterialId>,
    Query(query): Query<MaterialQuery>,
) -> Api {
    let db = app.db.lock().await;
    let item = db.get_material(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let allowed = match query.interaction_id {
        Some(interaction_id) => {
            let interaction = db
                .get_interaction(interaction_id)?
                .ok_or(StatusCode::NOT_FOUND)?;
            interaction.material_id == Some(id) && hop::visible(&mode, &db, &interaction)?
        }
        None => matches!(mode, Mode::Operator) || mode.read_scope(&db, item.group_id).is_ok(),
    };
    if !allowed {
        return Err(StatusCode::FORBIDDEN.into());
    }
    Ok(Json(json!({"material": item})))
}

#[derive(Default, Deserialize)]
pub struct Defer {
    note: Option<String>,
}

pub async fn defer(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<InteractionId>,
    req: Option<Json<Defer>>,
) -> Api {
    let item = {
        let db = app.db.lock().await;
        let mut item = load(&mode, &db, id)?;
        if !item.is_open() {
            return Err(bad("interaction is not pending or held"));
        }
        let group = db
            .get_group(item.source_group_id)?
            .ok_or(StatusCode::NOT_FOUND)?;
        let agent_id = item
            .source_agent_id
            .filter(|agent| active_agent(&db, *agent))
            .or(group
                .leader_agent_id
                .filter(|agent| active_agent(&db, *agent)))
            .or(db
                .list_agents(item.source_group_id)?
                .into_iter()
                .find(|agent| agent.is_leader() && !agent.is_retired())
                .map(|agent| agent.id))
            .ok_or(StatusCode::NOT_FOUND)?;
        let now = Clock::now_utc();
        item.status = InteractionStatus::DeferredToSession;
        item.resolved_at = Some(now);
        item.updated_at = now;
        item.note = req.map(|value| value.0.note).flatten();
        item.resolved_by = Some(super::flow::actor(&mode, &db, &item)?);
        db.update_interaction(&item)?;
        app.emit(
            &db,
            Some(item.source_group_id),
            EventPayload::InteractionChanged(item.clone()),
        )?;
        let group_id = item.source_group_id;
        (item, JumpTarget { group_id, agent_id })
    };
    Ok(Json(
        json!({"interaction": item.0, "woke_agent_ids": [], "jump_target": item.1}),
    ))
}

pub(crate) fn source_human_hint(db: &Store, group_id: GroupId) -> Api<Value> {
    let group_title = db
        .get_group(group_id)?
        .map(|group| group.title)
        .unwrap_or_default();
    let note = db.group_latest_human_note(group_id)?;
    let last_dispatch_at = db
        .list_dispatches(None, Some(group_id), 1)?
        .into_iter()
        .next()
        .map(|dispatch| dispatch.delivered_at.unwrap_or(dispatch.created_at));
    let human_newer_than_dispatch = match (&note, last_dispatch_at) {
        (Some(note), Some(dispatch)) => note.at > dispatch,
        (Some(_), None) => true,
        (None, _) => false,
    };
    let recent_human_2h = note
        .as_ref()
        .is_some_and(|note| Clock::now_utc() - note.at <= time::Duration::hours(2));
    let active = human_newer_than_dispatch || recent_human_2h;
    let fmt = |at: time::OffsetDateTime| {
        at.format(&time::format_description::well_known::Rfc3339)
            .ok()
    };
    Ok(json!({
        "group_title": group_title,
        "last_human_at": note.as_ref().and_then(|note| fmt(note.at)),
        "last_dispatch_at": last_dispatch_at.and_then(fmt),
        "human_newer_than_dispatch": human_newer_than_dispatch,
        "recent_human_2h": recent_human_2h,
        "latest_human_decision": note,
        "alert": active.then_some("Fresh human direct message in source group — verify latest_human_decision before rejecting"),
    }))
}

fn may_cancel(mode: &Mode, db: &Store, item: &Interaction) -> Api<()> {
    let Some(lease) = mode.lease(db)? else {
        return Ok(());
    };
    let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
    let creator = Some(lease.agent_id) == item.source_agent_id;
    if lease.group_id == item.source_group_id && (agent.is_leader() || creator) {
        return Ok(());
    }
    Err(StatusCode::FORBIDDEN.into())
}

pub async fn cancel(State(app): State<App>, mode: Mode, Path(id): Path<InteractionId>) -> Api {
    let item = {
        let db = app.db.lock().await;
        let mut item = load(&mode, &db, id)?;
        may_cancel(&mode, &db, &item)?;
        let vaulted = item.status == InteractionStatus::Resolved && !item.secret_burned;
        if !item.is_open() && !vaulted {
            return Err(Failure(StatusCode::CONFLICT, "interaction is final".into()));
        }
        let burned = db.delete_interaction_secret(id)?;
        let now = Clock::now_utc();
        item.status = InteractionStatus::Cancelled;
        item.secret_burned |= burned;
        item.resolved_by = Some("cancel".into());
        item.updated_at = now;
        item.resolved_at.get_or_insert(now);
        db.update_interaction(&item)?;
        app.emit(
            &db,
            Some(item.source_group_id),
            EventPayload::InteractionChanged(item.clone()),
        )?;
        item
    };
    crate::routes::channel::callback::intake::cancel_linked_intake(&app, item.id).await?;
    Ok(Json(json!({"interaction": item})))
}

pub(crate) fn summary(item: &Interaction) -> Value {
    json!({
        "id": item.id,
        "source_group_id": item.source_group_id,
        "title": item.title,
        "priority": item.priority,
        "target": item.target,
        "route": item.route,
        "on_timeout": item.on_timeout,
        "expires_at": item.expires_at.format(&time::format_description::well_known::Rfc3339).unwrap_or_default(),
        "status": item.status,
    })
}
