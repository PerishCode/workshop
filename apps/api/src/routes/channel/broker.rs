use super::*;
use crate::bridge::channel::office as bridge;
use axum::{
    Json,
    extract::{Path, Query, State},
};
use workshop_channel::{BrokerPolicy, DEFAULT_RATE_LIMIT, DEFAULT_RATE_WINDOW};

#[derive(Deserialize)]
pub struct BrokerInput {
    #[serde(flatten)]
    pub request: BrokerRequest,
    #[serde(default)]
    pub granted_scopes: Option<Vec<String>>,
    #[serde(default)]
    pub scopes: Option<Vec<String>>,
    #[serde(default)]
    pub actor: Option<ActorKind>,
    #[serde(default)]
    pub actor_kind: Option<ActorKind>,
    #[serde(default)]
    pub identity_mode: Option<String>,
    #[serde(default)]
    pub user_access_token: Option<String>,
    #[serde(default)]
    pub raw_api: bool,
}

#[derive(Deserialize, Default)]
pub struct AuditQuery {
    pub limit: Option<u32>,
}

pub async fn rules(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    let db = app.db.lock().await;
    secretary_reader(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let recent_audits = db.list_broker_audits(id, 20)?;
    drop(db);
    let rules = bridge::broker_rules(&app)?;
    Ok(Json(json!({
        "channel_id": id,
        "rules": rules,
        "hard_blocked": bridge::HARD_BLOCKED,
        "rate_limit": DEFAULT_RATE_LIMIT,
        "rate_window_secs": DEFAULT_RATE_WINDOW.as_secs(),
        "recent_audits": recent_audits,
    })))
}

pub async fn audits(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Query(query): Query<AuditQuery>,
) -> Api {
    let db = app.db.lock().await;
    secretary_reader(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let audits = db.list_broker_audits(id, limit)?;
    Ok(Json(json!({
        "channel_id": id,
        "audits": audits,
    })))
}

pub async fn execute(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(input): Json<BrokerInput>,
) -> Api {
    let is_write = input.request.method.is_write();
    let wants_user = wants_user_identity(
        input.user_access_token.is_some(),
        input.identity_mode.as_deref(),
        input.actor_kind.or(input.actor),
    );
    let db = app.db.lock().await;
    let (_, delegated_by) = check_user_write(&mode, &db, id, is_write && wants_user)?;
    if input.raw_api {
        admin(&mode, &db)?;
    } else if is_write {
        executive(&mode, &db)?;
    } else {
        secretary_reader(&mode, &db)?;
    }
    let channel = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if channel.is_retired() || !channel.has_credentials {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if is_write && channel.status == ChannelStatus::Paused {
        return Err(StatusCode::FORBIDDEN.into());
    }
    drop(db);
    let scopes = input
        .granted_scopes
        .or(input.scopes)
        .filter(|list| !list.is_empty());
    let policy = if is_write {
        BrokerPolicy::with_writes(scopes)
    } else {
        BrokerPolicy {
            allowed_writes: false,
            granted_scopes: scopes,
        }
    };
    let actor = if wants_user {
        ActorKind::User
    } else {
        ActorKind::Bot
    };
    let (response, audit) =
        bridge::execute_broker(&app, &channel, &input.request, &policy, actor, delegated_by)
            .await?;
    Ok(Json(json!({
        "response": response,
        "audit": audit,
    })))
}
