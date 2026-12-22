use super::*;

pub async fn get_config(State(app): State<App>, mode: Mode) -> Api {
    let db = app.db.lock().await;
    mode.lease(&db)?;
    Ok(Json(json!({"feedback": db.get_feedback_config()?})))
}

#[derive(Deserialize)]
pub struct PatchConfig {
    group_id: Option<GroupId>,
}

pub async fn patch_config(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<PatchConfig>,
) -> Api {
    mode.operator()?;
    let db = app.db.lock().await;
    if let Some(gid) = input.group_id {
        super::ensure_active(&db, gid)?;
    }
    let cfg = FeedbackConfig {
        group_id: input.group_id,
    };
    db.save_feedback_config(&cfg)?;
    app.emit(&db, None, EventPayload::FeedbackConfigChanged(cfg.clone()))?;
    Ok(Json(json!({"feedback": cfg})))
}

fn require_feedback_access(mode: &Mode, db: &Store) -> Api<()> {
    let Some(lease) = mode.lease(db)? else {
        return Ok(());
    };
    if db.get_feedback_config()?.group_id == Some(lease.group_id) {
        return Ok(());
    }
    Err(StatusCode::FORBIDDEN.into())
}

fn clean_opt(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

#[derive(Deserialize)]
pub struct CreateSignal {
    kind: SignalKind,
    title: String,
    #[serde(default)]
    detail: String,
    target: Option<String>,
}

pub async fn create(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<CreateSignal>,
) -> Api<(StatusCode, Json<Value>)> {
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "title cannot be empty".into(),
        ));
    }
    let db = app.db.lock().await;
    let lease = mode.lease(&db)?;
    let now = Clock::now_utc();
    let agent = match &lease {
        Some(l) => db.get_agent(l.agent_id)?,
        None => None,
    };
    let signal = Signal {
        id: SignalId::new(),
        kind: input.kind,
        status: SignalStatus::Open,
        title,
        detail: input.detail.trim().to_string(),
        target: clean_opt(input.target),
        source_group_id: lease.as_ref().map(|l| l.group_id),
        source_agent_id: lease.as_ref().map(|l| l.agent_id),
        source_lease_id: lease.as_ref().map(|l| l.id),
        source_harness: lease.as_ref().map(|l| l.harness),
        source_model: lease.as_ref().map(|l| l.model.clone()),
        source_cwd: agent
            .as_ref()
            .and_then(|a| a.effective_dir().map(std::path::Path::to_path_buf)),
        source_repo_root: agent.and_then(|a| a.repo_root),
        resolution: None,
        item_id: None,
        external_ref: None,
        created_at: now,
        updated_at: now,
    };
    db.create_signal(&signal)?;
    app.emit(&db, None, EventPayload::SignalChanged(signal.clone()))?;
    if let Some(gid) = db.get_feedback_config()?.group_id
        && let Some(mut group) = db.get_group(gid)?
        && !group.is_retired()
        && group.hint_consecutive > 0
    {
        group.hint_consecutive = 0;
        group.updated_at = now;
        db.update_group(&group)?;
        app.emit(&db, Some(gid), EventPayload::GroupChanged(group))?;
    }
    Ok((StatusCode::CREATED, Json(json!({"signal": signal}))))
}

#[derive(Default, Deserialize)]
pub struct ListQuery {
    status: Option<SignalStatus>,
    kind: Option<SignalKind>,
    limit: Option<usize>,
}

pub async fn list(State(app): State<App>, mode: Mode, Query(q): Query<ListQuery>) -> Api {
    let db = app.db.lock().await;
    if require_feedback_access(&mode, &db).is_err() && mode.secretary_member(&db).is_err() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let signals = db.list_signals(q.status, q.kind, limit)?;
    Ok(Json(json!({"signals": signals})))
}

#[derive(Deserialize)]
pub struct PatchSignal {
    status: Option<SignalStatus>,
    resolution: Option<String>,
    item_id: Option<ItemId>,
    external_ref: Option<String>,
}

pub async fn patch(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<SignalId>,
    Json(input): Json<PatchSignal>,
) -> Api {
    let db = app.db.lock().await;
    require_feedback_access(&mode, &db)?;
    let mut signal = db.get_signal(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if let Some(status) = input.status {
        signal.status = status;
    }
    if let Some(resolution) = input.resolution {
        signal.resolution = clean_opt(Some(resolution));
    }
    if let Some(item_id) = input.item_id {
        signal.item_id = Some(item_id);
    }
    if let Some(external_ref) = input.external_ref {
        signal.external_ref = clean_opt(Some(external_ref));
    }
    signal.updated_at = Clock::now_utc();
    db.update_signal(&signal)?;
    app.emit(&db, None, EventPayload::SignalChanged(signal.clone()))?;
    Ok(Json(json!({"signal": signal})))
}
