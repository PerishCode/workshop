mod admission;
mod broker;
mod callback;
mod draft;
mod im;
mod metrics;
mod office;

use crate::{auth::Mode, bridge::channel, *};
use axum::{
    Router,
    extract::{Json, Path, Query, State},
    routing::{get, patch, post},
};
use serde::Deserialize;

#[derive(Deserialize, Default)]
pub struct Create {
    pub name: String,
    pub kind: Option<ChannelKind>,
    pub mode: Option<ChannelMode>,
    pub delivery_policy: Option<DeliveryPolicy>,
    pub app_id: Option<String>,
    pub bot_open_id: Option<String>,
    pub admin_open_id: Option<String>,
}
#[derive(Deserialize, Default)]
pub struct RouteInput {
    pub chat_filter: Option<ChatFilter>,
    pub chat_ids: Option<Vec<String>>,
    pub sender_ids: Option<Vec<String>>,
    pub require_mention: Option<bool>,
    pub target_group_id: Option<GroupId>,
    pub feed_mode: Option<FeedMode>,
    pub ack_onit: Option<bool>,
    pub allow_wake: Option<bool>,
    pub enabled: Option<bool>,
}
#[derive(Deserialize, Default)]
pub struct IngressQuery {
    pub channel_id: Option<ChannelId>,
    pub group_id: Option<GroupId>,
    pub limit: Option<u32>,
}
#[derive(Deserialize, Default)]
pub struct Onboard {
    pub ttl_secs: Option<u64>,
    pub title: Option<String>,
}
#[derive(Deserialize, Default)]
pub struct Resume {
    pub mode: Option<ChannelMode>,
}
pub(super) fn admin(mode: &Mode, db: &Store) -> Api<()> {
    if matches!(mode, Mode::Operator) || mode.secretary_leader(db)?.is_some() {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN.into())
    }
}
pub(super) fn executive(mode: &Mode, db: &Store) -> Api<()> {
    if matches!(mode, Mode::Operator) {
        return Ok(());
    }
    mode.secretary_executive(db)?;
    Ok(())
}
pub(super) fn reader(mode: &Mode, db: &Store) -> Api<()> {
    if matches!(mode, Mode::Operator) || mode.secretary_member(db).is_ok() {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN.into())
    }
}
pub(super) fn now() -> Clock {
    Clock::now_utc()
}
pub fn router() -> Router<App> {
    Router::new()
        .route("/channels", get(list).post(create))
        .route("/channels/overview", get(metrics::overview))
        .route("/channels/{id}/callback", post(callback::callback))
        .route("/channels/{id}", get(show).patch(update))
        .route("/channels/{id}/onboard", post(onboard))
        .route("/channels/{id}/deliver", post(im::deliver))
        .route(
            "/channels/{id}/drafts",
            get(draft::list).post(draft::create),
        )
        .route("/channels/{id}/drafts/{did}", get(draft::show))
        .route("/channels/{id}/drafts/{did}/publish", post(draft::publish))
        .route("/channels/{id}/drafts/{did}/discard", post(draft::discard))
        .route("/channels/{id}/im/read", post(im::read))
        .route("/channels/{id}/office", post(office::execute))
        .route("/channels/{id}/broker", post(broker::execute))
        .route("/channels/{id}/broker/rules", get(broker::rules))
        .route("/channels/{id}/intents/{key}", get(im::intent))
        .route(
            "/channels/{id}/intents/{intent_id}/reconcile",
            post(im::reconcile),
        )
        .route("/channels/{id}/pause", post(pause))
        .route("/channels/{id}/resume", post(resume))
        .route("/channels/{id}/retire", post(retire))
        .route(
            "/channels/{id}/circuit",
            get(admission::get_circuit).patch(admission::patch_circuit),
        )
        .route(
            "/channels/{id}/rules",
            get(admission::list_rules).post(admission::create_rule),
        )
        .route(
            "/channels/{id}/rules/{rule_id}",
            patch(admission::update_rule).delete(admission::delete_rule),
        )
        .route("/channels/{id}/routes", get(routes).post(add_route))
        .route(
            "/channels/{id}/routes/{route_id}",
            patch(update_route).delete(delete_route),
        )
        .route("/channels/ingress", get(ingress))
        .route("/channels/ingress/{id}", get(event))
}
pub async fn list(State(app): State<App>, mode: Mode) -> Api {
    let db = app.db.lock().await;
    reader(&mode, &db)?;
    Ok(Json(json!({"channels":db.list_channels()?})))
}
pub async fn create(
    State(app): State<App>,
    mode: Mode,
    Json(req): Json<Create>,
) -> Api<(StatusCode, Json<Value>)> {
    let _ = channel::connect(&app, 0).await;
    let db = app.db.lock().await;
    executive(&mode, &db)?;
    if req.name.trim().is_empty() {
        return Err(Failure(StatusCode::BAD_REQUEST, "name required".into()));
    };
    let t = now();
    let c = Channel {
        id: ChannelId::new(),
        name: req.name.trim().into(),
        kind: req.kind.unwrap_or(ChannelKind::Feishu),
        mode: req.mode.unwrap_or(ChannelMode::IngressOnly),
        status: ChannelStatus::Disconnected,
        delivery_policy: req.delivery_policy.unwrap_or(DeliveryPolicy::Disabled),
        app_id: req.app_id,
        bot_open_id: req.bot_open_id,
        admin_open_id: req.admin_open_id,
        has_credentials: false,
        credential_hint: None,
        last_event_at: None,
        last_error: None,
        created_at: t,
        updated_at: t,
        retired_at: None,
    };
    db.save_channel(&c)?;
    app.emit(&db, None, EventPayload::ChannelChanged(c.clone()))?;
    Ok((StatusCode::CREATED, Json(json!({"channel":c}))))
}
#[derive(Deserialize, Default)]
pub struct Update {
    pub mode: Option<ChannelMode>,
    pub delivery_policy: Option<DeliveryPolicy>,
    pub app_id: Option<String>,
    pub bot_open_id: Option<String>,
    pub admin_open_id: Option<String>,
}
async fn synced(app: &App, id: ChannelId, fallback: Channel) -> Api {
    let _ = channel::pump::sync_channel(app, id).await;
    let db = app.db.lock().await;
    let c = db.get_channel(id)?.unwrap_or(fallback);
    Ok(Json(json!({"channel":c})))
}
pub async fn update(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<Update>,
) -> Api {
    let c = {
        let db = app.db.lock().await;
        executive(&mode, &db)?;
        let mut c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
        if let Some(v) = req.mode {
            c.mode = v;
        }
        if let Some(v) = req.delivery_policy {
            c.delivery_policy = v;
        }
        if req.app_id.is_some() {
            c.app_id = req.app_id;
        }
        if req.bot_open_id.is_some() {
            c.bot_open_id = req.bot_open_id;
        }
        if req.admin_open_id.is_some() {
            c.admin_open_id = req.admin_open_id;
        }
        c.updated_at = now();
        db.save_channel(&c)?;
        app.emit(&db, None, EventPayload::ChannelChanged(c.clone()))?;
        c
    };
    synced(&app, id, c).await
}
pub async fn show(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    let db = app.db.lock().await;
    reader(&mode, &db)?;
    let c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(
        json!({"channel":c,"routes":db.list_channel_routes(Some(id))?}),
    ))
}
pub async fn routes(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    let db = app.db.lock().await;
    reader(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(json!({"routes":db.list_channel_routes(Some(id))?})))
}
fn route_value(id: RouteId, channel: ChannelId, r: RouteInput) -> ChannelRoute {
    let t = now();
    let allow_wake = r.allow_wake.unwrap_or(false);
    let default_feed = if allow_wake {
        FeedMode::PostAndWake
    } else {
        FeedMode::PostOnly
    };
    ChannelRoute {
        id,
        channel_id: channel,
        chat_filter: r.chat_filter.unwrap_or(ChatFilter::Any),
        chat_ids: r.chat_ids.unwrap_or_default(),
        sender_ids: r.sender_ids.unwrap_or_default(),
        require_mention: r.require_mention.unwrap_or(false),
        target_group_id: r.target_group_id.unwrap_or_default(),
        feed_mode: r.feed_mode.unwrap_or(default_feed),
        ack_onit: r.ack_onit.unwrap_or(false),
        allow_wake,
        enabled: r.enabled.unwrap_or(true),
        created_at: t,
        updated_at: t,
    }
}
pub async fn add_route(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<RouteInput>,
) -> Api<(StatusCode, Json<Value>)> {
    let db = app.db.lock().await;
    executive(&mode, &db)?;
    let c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let target_group_id = req.target_group_id.ok_or(StatusCode::BAD_REQUEST)?;
    db.get_group(target_group_id)?
        .ok_or(StatusCode::BAD_REQUEST)?;
    let mut r = route_value(RouteId::new(), id, req);
    r.target_group_id = target_group_id;
    r.validate_for_channel(&c)
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e))?;
    db.save_channel_route(&r)?;
    app.emit(&db, None, EventPayload::ChannelRouteChanged(r.clone()))?;
    Ok((StatusCode::CREATED, Json(json!({"route":r}))))
}
pub async fn update_route(
    State(app): State<App>,
    mode: Mode,
    Path((id, rid)): Path<(ChannelId, RouteId)>,
    Json(req): Json<RouteInput>,
) -> Api {
    let db = app.db.lock().await;
    executive(&mode, &db)?;
    let old = db
        .get_channel_route(rid)?
        .filter(|r| r.channel_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    let mut r = old.clone();
    if let Some(value) = req.chat_filter {
        r.chat_filter = value;
    }
    if let Some(value) = req.chat_ids {
        r.chat_ids = value;
    }
    if let Some(value) = req.sender_ids {
        r.sender_ids = value;
    }
    if let Some(value) = req.require_mention {
        r.require_mention = value;
    }
    if let Some(value) = req.target_group_id {
        db.get_group(value)?.ok_or(StatusCode::BAD_REQUEST)?;
        r.target_group_id = value;
    }
    if let Some(value) = req.feed_mode {
        r.feed_mode = value;
    }
    if let Some(value) = req.ack_onit {
        r.ack_onit = value;
    }
    if let Some(value) = req.allow_wake {
        r.allow_wake = value;
    }
    if let Some(value) = req.enabled {
        r.enabled = value;
    }
    r.created_at = old.created_at;
    let c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    r.validate_for_channel(&c)
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e))?;
    db.save_channel_route(&r)?;
    app.emit(&db, None, EventPayload::ChannelRouteChanged(r.clone()))?;
    Ok(Json(json!({"route":r})))
}
pub async fn delete_route(
    State(app): State<App>,
    mode: Mode,
    Path((id, rid)): Path<(ChannelId, RouteId)>,
) -> Api {
    let db = app.db.lock().await;
    executive(&mode, &db)?;
    db.get_channel_route(rid)?
        .filter(|r| r.channel_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    db.delete_channel_route(rid)?;
    app.emit(
        &db,
        None,
        EventPayload::ChannelRouteDeleted {
            channel_id: id,
            route_id: rid,
        },
    )?;
    Ok(Json(json!({"deleted":true,"route_id":rid})))
}
pub async fn pause(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    change_mode(&app, &mode, id, ChannelMode::Paused).await
}
pub async fn resume(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    req: Option<Json<Resume>>,
) -> Api {
    let c = {
        let db = app.db.lock().await;
        executive(&mode, &db)?;
        let mut c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
        let requested = req.and_then(|Json(value)| value.mode);
        if requested == Some(ChannelMode::Paused) {
            return Err(Failure(
                StatusCode::BAD_REQUEST,
                "resume mode cannot be paused".into(),
            ));
        }
        c.mode = requested.unwrap_or_else(|| {
            if c.mode != ChannelMode::Paused {
                c.mode
            } else if c.delivery_policy != DeliveryPolicy::Disabled {
                ChannelMode::IngressAndDelivery
            } else {
                ChannelMode::IngressOnly
            }
        });
        c.status = ChannelStatus::Connecting;
        c.last_error = None;
        c.updated_at = now();
        db.save_channel(&c)?;
        app.emit(&db, None, EventPayload::ChannelChanged(c.clone()))?;
        c
    };
    synced(&app, id, c).await
}
async fn change_mode(app: &App, mode: &Mode, id: ChannelId, value: ChannelMode) -> Api {
    let c = {
        let db = app.db.lock().await;
        executive(mode, &db)?;
        let mut c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
        c.mode = value;
        c.status = if value == ChannelMode::Paused {
            ChannelStatus::Paused
        } else {
            ChannelStatus::Connecting
        };
        c.updated_at = now();
        db.save_channel(&c)?;
        app.emit(&db, None, EventPayload::ChannelChanged(c.clone()))?;
        c
    };
    synced(app, id, c).await
}
pub async fn retire(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    let c = {
        let db = app.db.lock().await;
        admin(&mode, &db)?;
        let mut c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
        c.status = ChannelStatus::Retired;
        c.retired_at = Some(now());
        c.updated_at = now();
        db.save_channel(&c)?;
        if db.get_channel_secret(id)?.is_some() {
            db.delete_channel_secret(id)?;
        }
        channel::vault::delete_channel(&app.config.dir, id);
        app.emit(&db, None, EventPayload::ChannelChanged(c.clone()))?;
        c
    };
    synced(&app, id, c).await
}
pub async fn onboard(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<Onboard>,
) -> Api<(StatusCode, Json<Value>)> {
    let db = app.db.lock().await;
    executive(&mode, &db)?;
    let c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let mut properties = json!({"app_id":{"type":"string"},"app_secret":{"type":"string","writeOnly":true,"format":"secret"},"bot_open_id":{"type":"string"},"admin_open_id":{"type":"string"},"encrypt_key":{"type":"string","writeOnly":true,"format":"secret"},"verification_token":{"type":"string","writeOnly":true,"format":"secret"}});
    for (key, value) in [
        ("app_id", c.app_id.as_deref()),
        ("bot_open_id", c.bot_open_id.as_deref()),
        ("admin_open_id", c.admin_open_id.as_deref()),
    ] {
        if let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) {
            properties[key]["default"] = json!(value);
        }
    }
    let schema =
        json!({"type":"object","properties":properties,"required":["app_id","app_secret"]});
    let t = now();
    let i = Interaction {
        id: InteractionId::new(),
        source_group_id: db
            .get_secretary_config()?
            .group_id
            .or_else(|| db.list_groups().ok().and_then(|v| v.first().map(|g| g.id)))
            .ok_or(StatusCode::BAD_REQUEST)?,
        source_agent_id: None,
        task_id: None,
        target: InteractionTarget::Operator,
        holder_group_id: None,
        route: InteractionRoute::Direct,
        priority: InteractionPriority::Normal,
        title: req
            .title
            .unwrap_or_else(|| format!("Onboard channel · {}", c.name)),
        facts: Vec::new(),
        schema,
        ttl_secs: req.ttl_secs.unwrap_or(INTERACT_TTL_DEFAULT),
        expires_at: t
            + time::Duration::seconds(req.ttl_secs.unwrap_or(INTERACT_TTL_DEFAULT) as i64),
        on_timeout: TimeoutPolicy::Hold,
        action: Some(InteractionAction::OnboardChannel {
            channel_id: Some(id),
            name: Some(c.name),
            mode: Some(c.mode),
            delivery_policy: Some(c.delivery_policy),
        }),
        status: InteractionStatus::Pending,
        redacted_payload: None,
        secret_digests: Default::default(),
        secret_burned: false,
        note: None,
        resolved_by: None,
        created_at: t,
        updated_at: t,
        resolved_at: None,
    };
    db.create_interaction(&i)?;
    Ok((StatusCode::CREATED, Json(json!({"interaction":i}))))
}
pub async fn ingress(State(app): State<App>, mode: Mode, Query(q): Query<IngressQuery>) -> Api {
    let db = app.db.lock().await;
    reader(&mode, &db)?;
    Ok(Json(
        json!({"events":db.list_ingress(q.channel_id,q.group_id,q.limit.unwrap_or(200).min(1000))?}),
    ))
}
pub async fn event(State(app): State<App>, mode: Mode, Path(id): Path<IngressId>) -> Api {
    let db = app.db.lock().await;
    reader(&mode, &db)?;
    let e = db.get_ingress(id)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(json!({"event":e})))
}
