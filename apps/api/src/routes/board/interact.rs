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
    action: Option<InteractionAction>,
}

fn bad(message: impl Into<String>) -> Failure {
    Failure(StatusCode::BAD_REQUEST, message.into())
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
    if title.is_empty() || title.chars().count() > INTERACT_TITLE_MAX {
        return Err(bad("title must be 1..=60 characters"));
    }
    if req.facts.len() > INTERACT_FACTS_MAX {
        return Err(bad("at most 3 facts"));
    }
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
        let policy = req.on_timeout.unwrap_or_default();
        let facts = check_input(&db, group_id, &req, policy)?;
        let ttl = req.ttl_secs.unwrap_or(INTERACT_TTL_DEFAULT);
        if !(INTERACT_TTL_MIN..=INTERACT_TTL_MAX).contains(&ttl) {
            return Err(bad("ttl_secs must be within 1..=86400"));
        }
        let priority = req.priority.unwrap_or_default();
        let origin = Start {
            target: req.target,
            route: req.route,
            priority,
        };
        let ((target, holder), route) = start(&db, &group, caller.as_ref(), &origin)?;
        let now = Clock::now_utc();
        let item = Interaction {
            id: InteractionId::new(),
            source_group_id: group_id,
            source_agent_id: lease.as_ref().map(|l| l.agent_id),
            task_id: req.task_id,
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
    if let Some(frame) = frame {
        wake(&app, frame).await;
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
    let items = db.list_interactions(q.status, q.target, scope, q.limit.unwrap_or(200))?;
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
    Ok(Json(
        json!({"interaction": item, "source_group_context": source_group_context}),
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
