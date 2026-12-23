mod admission;
mod broker;
pub(crate) mod callback;
mod draft;
mod im;
mod metrics;
mod office;
pub(super) use crate::bridge::channel::alert::{check_user_write, wants_user_identity};
use crate::{auth::Mode, bridge::channel, *};
use axum::{
    Router,
    extract::{Json, Path, Query, State},
    routing::{get, patch, post},
};
use serde::Deserialize;
use workshop_channel::DeliveryAction;
pub(super) fn prepare_outbound(
    channel: &Channel,
    action: DeliveryAction,
    actor: Option<(String, String)>,
    elapsed_secs: Option<u64>,
    footer_override: Option<&str>,
    raw_text: bool,
    preserve_periods: Option<bool>,
) -> DeliveryAction {
    let keep = preserve_periods.unwrap_or(channel.preserve_periods);
    let automatic = channel.footer_mode != FooterMode::Off;
    let auto_footer = automatic
        .then(|| {
            workshop_channel::build_auto_footer(
                actor.as_ref().map(|v| v.0.as_str()),
                actor.as_ref().map(|v| v.1.as_str()),
                elapsed_secs,
            )
        })
        .flatten();
    let footer = footer_override
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(String::from)
        .or(auto_footer);
    match action {
        DeliveryAction::SendMessage {
            receive_id_type,
            receive_id,
            msg_type,
            content,
        } => {
            let (msg_type, content) = transform_message(
                channel,
                msg_type,
                content,
                footer.as_deref(),
                keep,
                raw_text,
            );
            DeliveryAction::SendMessage {
                receive_id_type,
                receive_id,
                msg_type,
                content,
            }
        }
        DeliveryAction::ReplyMessage {
            message_id,
            msg_type,
            content,
            reply_in_thread,
        } => {
            let (msg_type, content) = transform_message(
                channel,
                msg_type,
                content,
                footer.as_deref(),
                keep,
                raw_text,
            );
            DeliveryAction::ReplyMessage {
                message_id,
                msg_type,
                content,
                reply_in_thread,
            }
        }
        DeliveryAction::PatchCard {
            message_id,
            mut card,
        } => {
            if !keep {
                workshop_channel::sanitize_card_markdown(&mut card);
            }
            if let Some(value) = footer {
                workshop_channel::append_card_footer(&mut card, &value);
            }
            DeliveryAction::PatchCard { message_id, card }
        }
        value => value,
    }
}
pub(super) fn resolve_footer_meta(
    mode: &Mode,
    db: &Store,
    fallback_agent: Option<AgentId>,
    ingress: Option<IngressId>,
) -> (Option<(String, String)>, Option<u64>) {
    let id = mode
        .lease(db)
        .ok()
        .flatten()
        .map(|v| v.agent_id)
        .or(fallback_agent);
    let actor = id.and_then(|id| db.get_agent(id).ok().flatten().map(|v| (v.name, v.model)));
    let elapsed = ingress
        .and_then(|id| db.get_ingress(id).ok().flatten())
        .map(|event| (Clock::now_utc() - event.created_at).whole_seconds().max(0) as u64);
    (actor, elapsed)
}
fn transform_message(
    channel: &Channel,
    msg_type: String,
    content: String,
    footer: Option<&str>,
    keep: bool,
    raw: bool,
) -> (String, String) {
    if msg_type != "text" && msg_type != "interactive" {
        return (msg_type, content);
    }
    if msg_type == "text" {
        let mut text = serde_json::from_str::<serde_json::Value>(&content)
            .ok()
            .and_then(|v| v["text"].as_str().map(String::from))
            .unwrap_or(content);
        if !keep {
            text = workshop_channel::strip_trailing_cjk_periods(&text);
        }
        if channel.footer_mode == FooterMode::Auto && !raw && footer.is_some() {
            let value = footer.unwrap();
            return (
                "interactive".into(),
                workshop_channel::plain_with_footer(&text, Some(value)).to_string(),
            );
        }
        return ("text".into(), serde_json::json!({"text":text}).to_string());
    }
    let mut card = serde_json::from_str(&content).unwrap_or_else(|_| serde_json::json!({}));
    if !keep {
        workshop_channel::sanitize_card_markdown(&mut card);
    }
    if let Some(value) = footer {
        workshop_channel::append_card_footer(&mut card, value);
    }
    ("interactive".into(), card.to_string())
}
#[derive(Deserialize, Default)]
pub struct Create {
    pub name: String,
    pub kind: Option<ChannelKind>,
    pub mode: Option<ChannelMode>,
    pub delivery_policy: Option<DeliveryPolicy>,
    pub footer_mode: Option<FooterMode>,
    pub preserve_periods: Option<bool>,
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
    pub live_status: Option<bool>,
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
    pub chat_id: Option<String>,
    pub ingress_id: Option<IngressId>,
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
pub(super) fn isolated_envoy(mode: &Mode, db: &Store) -> Api<Option<String>> {
    if matches!(mode, Mode::Operator) {
        return Ok(None);
    }
    let Some((agent, _)) = mode.secretary_member(db).ok().flatten() else {
        return Ok(None);
    };
    if agent.is_leader() || !agent.tags.iter().any(|tag| tag == "secretary:envoy") {
        return Ok(None);
    }
    Ok(Some(agent.name))
}
pub(super) fn reject_unscoped_envoy(
    db: &Store,
    channel_id: Option<ChannelId>,
    actor: String,
    code: &str,
) -> Failure {
    let target = channel_id.or_else(|| {
        db.list_channels()
            .ok()
            .and_then(|xs| xs.first().map(|c| c.id))
    });
    if let Some(cid) = target {
        let sec = ChannelSecurityEvent {
            id: ChannelSecurityEventId::new(),
            channel_id: cid,
            chat_id: None,
            thread_id: None,
            direction: "api".into(),
            severity: ChannelSecuritySeverity::Warning,
            kind: ChannelSecurityKind::IsolationRejected,
            code: code.into(),
            summary: "envoy query rejected without chat_id or ingress_id anchor".into(),
            detail_json: Some(json!({"code": code, "actor": actor}).to_string()),
            risk_flags: vec!["isolation_rejected".into()],
            source_ref: None,
            actor_label: Some(actor),
            created_at: now(),
        };
        let _ = db.record_security_event(&sec);
    }
    Failure(
        StatusCode::FORBIDDEN,
        "envoy queries require chat_id or ingress_id anchor".into(),
    )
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
        .route("/channels/{id}/threads", get(metrics::threads))
        .route("/channels/{id}/threads/{chat_id}", get(metrics::thread))
        .route(
            "/channels/{id}/threads/{chat_id}/tags",
            patch(metrics::set_thread_tags),
        )
        .route(
            "/channels/{id}/threads/{chat_id}/profile",
            patch(metrics::set_thread_profile),
        )
        .route("/channels/{id}/callback", post(callback::callback))
        .merge(callback::intake::router())
        .route(
            "/channels/{id}/feishu/auth/status",
            get(callback::auth::status),
        )
        .route(
            "/channels/{id}/feishu/auth/login",
            post(callback::auth::login),
        )
        .route(
            "/channels/{id}/feishu/auth/poll",
            post(callback::auth::poll),
        )
        .route(
            "/channels/{id}/feishu/auth/refresh",
            post(callback::auth::refresh),
        )
        .route(
            "/channels/{id}/feishu/auth/recover",
            post(callback::auth::recover),
        )
        .route(
            "/channels/{id}/feishu/auth/revoke",
            post(callback::auth::revoke),
        )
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
        .route("/channels/{id}/im/status", post(im::status))
        .route("/channels/{id}/im/progress", post(progress_by_channel))
        .route("/channels/im/progress", post(progress_auto))
        .route("/channels/{id}/office", post(office::execute))
        .route("/channels/{id}/broker", post(broker::execute))
        .route("/channels/{id}/broker/rules", get(broker::rules))
        .route("/channels/{id}/broker/audits", get(broker::audits))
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
pub async fn list(State(app): State<App>, mode: Mode, Query(page): Query<PageQuery>) -> Api {
    let db = app.db.lock().await;
    reader(&mode, &db)?;
    crate::routes::system::page::channels_response(db.list_channels()?, &page)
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
        preserve_periods: req.preserve_periods.unwrap_or(false),
        footer_mode: req.footer_mode.unwrap_or_default(),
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
    pub footer_mode: Option<FooterMode>,
    pub preserve_periods: Option<bool>,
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
        if let Some(v) = req.footer_mode {
            c.footer_mode = v;
        }
        if let Some(v) = req.preserve_periods {
            c.preserve_periods = v;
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
