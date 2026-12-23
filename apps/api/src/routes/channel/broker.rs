use super::*;
use crate::bridge::channel::office as bridge;
use axum::{
    Json,
    extract::{Path, State},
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
}

pub async fn rules(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    let db = app.db.lock().await;
    reader(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    drop(db);
    let rules = bridge::broker_rules(&app)?;
    Ok(Json(json!({
        "channel_id": id,
        "rules": rules,
        "hard_blocked": bridge::HARD_BLOCKED,
        "rate_limit": DEFAULT_RATE_LIMIT,
        "rate_window_secs": DEFAULT_RATE_WINDOW.as_secs(),
    })))
}

pub async fn execute(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(input): Json<BrokerInput>,
) -> Api {
    let is_write = input.request.method.is_write();
    let is_user = is_write
        && wants_user_identity(
            input.user_access_token.is_some(),
            input.identity_mode.as_deref(),
            input.actor_kind.or(input.actor),
        );
    let db = app.db.lock().await;
    check_user_write(&mode, &db, id, is_user)?;
    if is_write {
        executive(&mode, &db)?;
    } else {
        reader(&mode, &db)?;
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
    let (response, audit) = bridge::execute_broker(&app, &channel, &input.request, &policy).await?;
    Ok(Json(json!({
        "response": response,
        "audit": audit,
    })))
}
