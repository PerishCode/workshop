use super::{
    enforce_read_limit, isolated_envoy, member_reader, reject_unscoped_envoy, secretary_reader, *,
};
use axum::extract::{Path, Query, State};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct OverviewQuery {
    pub window: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ThreadsQuery {
    pub chat_id: Option<String>,
    pub actor: Option<String>,
    pub chat_type: Option<String>,
    pub q: Option<String>,
    pub tag: Option<String>,
    pub limit: Option<u32>,
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ThreadTagsInput {
    pub tags: Vec<String>,
    #[serde(default)]
    pub trust: Option<ProfileTrust>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ThreadQuery {
    pub thread_id: Option<String>,
    pub actor: Option<String>,
    pub limit: Option<u32>,
    pub cursor: Option<String>,
    pub order: Option<String>,
    pub include_ephemeral: Option<bool>,
    pub before: Option<String>,
    pub after: Option<String>,
}

fn parse_actor(raw: Option<&str>) -> Api<Option<ActorKind>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some("bot") => Ok(Some(ActorKind::Bot)),
        Some("user") => Ok(Some(ActorKind::User)),
        Some(_) => Err(Failure(
            StatusCode::BAD_REQUEST,
            "actor must be bot or user".into(),
        )),
    }
}

fn parse_chat_type(raw: Option<&str>) -> Api<Option<&'static str>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some("p2p") => Ok(Some("p2p")),
        Some("group") => Ok(Some("group")),
        Some(_) => Err(Failure(
            StatusCode::BAD_REQUEST,
            "chat_type must be p2p or group".into(),
        )),
    }
}

pub async fn overview(
    State(app): State<App>,
    mode: Mode,
    Query(query): Query<OverviewQuery>,
) -> Api {
    let window = query.window.as_deref().unwrap_or("24h");
    let window = ChannelMetricsWindow::parse(window).ok_or_else(|| {
        Failure(
            StatusCode::BAD_REQUEST,
            "window must be 24h, 7d, 30d, or all".into(),
        )
    })?;
    let db = app.db.lock().await;
    secretary_reader(&mode, &db)?;
    let (summary, channels) = db.channel_overview(window)?;
    Ok(Json(
        json!({"window": window.label(), "summary": summary, "channels": channels}),
    ))
}

pub async fn threads(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Query(query): Query<ThreadsQuery>,
) -> Api {
    let actor = parse_actor(query.actor.as_deref())?;
    let chat_type = parse_chat_type(query.chat_type.as_deref())?;
    let db = app.db.lock().await;
    let caller = member_reader(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let chat = query
        .chat_id
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    if chat.is_none()
        && let Some(actor) = isolated_envoy(&mode, &db)?
    {
        return Err(reject_unscoped_envoy(
            &db,
            Some(id),
            actor,
            "envoy_unscoped_threads",
        ));
    }
    enforce_read_limit(&app, &db, Some(id), &caller)?;
    let page = db.list_channel_threads_with_type(
        id,
        chat,
        actor,
        chat_type,
        query.q.as_deref(),
        query.tag.as_deref(),
        query.limit.unwrap_or(50).min(200),
        query.cursor.as_deref(),
    )?;
    Ok(Json(
        serde_json::to_value(page).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
    ))
}

pub async fn set_thread_tags(
    State(app): State<App>,
    mode: Mode,
    Path((id, chat_id)): Path<(ChannelId, String)>,
    Json(req): Json<ThreadTagsInput>,
) -> Api {
    let chat = chat_id.trim();
    if chat.is_empty() {
        return Err(Failure(StatusCode::BAD_REQUEST, "chat_id required".into()));
    }
    let normalized = workshop_store::channel::thread::normalize_chat_tags(&req.tags)
        .map_err(|msg| Failure(StatusCode::BAD_REQUEST, msg))?;
    let db = app.db.lock().await;
    secretary_reader(&mode, &db)?;
    let channel = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let saved = db.set_chat_tags_with_trust(
        id,
        chat,
        &normalized,
        req.trust.unwrap_or(ProfileTrust::Verified),
    )?;
    app.emit(&db, None, EventPayload::ChannelChanged(channel))?;
    Ok(Json(json!({"chat_id": chat, "tags": saved})))
}

pub async fn set_thread_profile(
    State(app): State<App>,
    mode: Mode,
    Path((id, chat_id)): Path<(ChannelId, String)>,
    Json(patch): Json<ChatProfilePatch>,
) -> Api {
    let chat = chat_id.trim();
    if chat.is_empty() {
        return Err(Failure(StatusCode::BAD_REQUEST, "chat_id required".into()));
    }
    if let Some(tags) = patch.tags.as_deref() {
        workshop_store::channel::thread::normalize_chat_tags(tags)
            .map_err(|msg| Failure(StatusCode::BAD_REQUEST, msg))?;
    }
    let db = app.db.lock().await;
    secretary_reader(&mode, &db)?;
    let channel = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let saved = db.set_chat_profile(id, chat, &patch, ProfileTrust::Verified)?;
    app.emit(&db, None, EventPayload::ChannelChanged(channel))?;
    Ok(Json(json!({"chat_id": chat, "chat_profile": saved})))
}

pub async fn thread(
    State(app): State<App>,
    mode: Mode,
    Path((id, chat_id)): Path<(ChannelId, String)>,
    Query(query): Query<ThreadQuery>,
) -> Api {
    let chat = chat_id.trim();
    if chat.is_empty() {
        return Err(Failure(StatusCode::BAD_REQUEST, "chat_id required".into()));
    }
    let desc = match query.order.as_deref().unwrap_or("asc") {
        "asc" => false,
        "desc" => true,
        _ => {
            return Err(Failure(
                StatusCode::BAD_REQUEST,
                "order must be asc or desc".into(),
            ));
        }
    };
    let actor = parse_actor(query.actor.as_deref())?;
    let db = app.db.lock().await;
    let caller = member_reader(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    enforce_read_limit(&app, &db, Some(id), &caller)?;
    let timeline = db.get_channel_thread_timeline_for_actor(
        id,
        chat,
        query.thread_id.as_deref(),
        actor,
        query.limit.unwrap_or(40).clamp(1, 500),
        query.cursor.as_deref(),
        query.before.as_deref(),
        query.after.as_deref(),
        desc,
        query.include_ephemeral.unwrap_or(false),
    )?;
    Ok(Json(
        serde_json::to_value(timeline).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
    ))
}
