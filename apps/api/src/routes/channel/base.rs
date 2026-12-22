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
    pub alert_agent_id: Option<String>,
    pub alert_agent: Option<String>,
}
#[derive(Clone, Deserialize, Default)]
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
    pub target_agent_id: Option<String>,
    pub target_agent: Option<String>,
    pub burst_window_ms: Option<u64>,
    pub context_limit: Option<usize>,
    pub signal_patterns: Option<Vec<String>>,
    pub signal_cooldown_secs: Option<u64>,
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
pub(super) fn outbound(mode: &Mode, db: &Store) -> Api<()> {
    if matches!(mode, Mode::Operator) || mode.secretary_envoy(db)?.is_some() {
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
fn resolve_agent(db: &Store, group_id: GroupId, raw: &str) -> Api<AgentId> {
    if let Ok(id) = raw.parse() {
        if db.list_agents(group_id)?.iter().any(|agent| agent.id == id) {
            return Ok(id);
        }
    }
    let matches = db
        .list_agents(group_id)?
        .into_iter()
        .filter(|agent| agent.name == raw.trim())
        .map(|agent| agent.id)
        .collect::<Vec<_>>();
    match matches.as_slice() {
        [id] => Ok(*id),
        _ => Err(StatusCode::BAD_REQUEST.into()),
    }
}
fn resolve_secretary_agent(db: &Store, raw: &str) -> Api<AgentId> {
    let group = db
        .get_secretary_config()?
        .group_id
        .ok_or(StatusCode::BAD_REQUEST)?;
    resolve_agent(db, group, raw)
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
        alert_agent_id: match req.alert_agent_id.as_deref().or(req.alert_agent.as_deref()) {
            Some(raw) => Some(resolve_secretary_agent(&db, raw)?),
            None => None,
        },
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
    pub alert_agent_id: Option<String>,
    pub alert_agent: Option<String>,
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
        if req.alert_agent_id.is_some() || req.alert_agent.is_some() {
            let raw = req.alert_agent_id.as_deref().or(req.alert_agent.as_deref());
            if let Some(raw) = raw {
                c.alert_agent_id = Some(resolve_secretary_agent(&db, raw)?);
            }
        }
        c.updated_at = now();
        db.save_channel(&c)?;
        app.emit(&db, None, EventPayload::ChannelChanged(c.clone()))?;
        c
    };
    synced(&app, id, c).await
}
