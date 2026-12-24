use super::*;
use crate::bridge::channel::vault as bridge;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;
use workshop_channel::{ChannelError, DevicePollResult};
use workshop_core::ActorKind;

#[derive(Deserialize, Default)]
pub struct LoginInput {
    #[serde(default)]
    pub expected_open_id: Option<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub force: bool,
}

#[derive(Deserialize, Default)]
pub struct PollInput {
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub device_code_handle: Option<String>,
    #[serde(default)]
    pub force: bool,
}

#[derive(Deserialize, Default)]
pub struct RecoverInput {
    #[serde(default)]
    pub payload: Option<String>,
    #[serde(default)]
    pub verified_open_id: Option<String>,
}

fn map_error(err: ChannelError) -> Failure {
    match err {
        ChannelError::Auth(msg) => {
            let status = if msg.contains("uncertain")
                || msg.contains("already exists")
                || msg.contains("already active")
            {
                StatusCode::CONFLICT
            } else {
                StatusCode::BAD_REQUEST
            };
            Failure(status, msg)
        }
        ChannelError::Http(err) => Failure(StatusCode::BAD_GATEWAY, err.to_string()),
        ChannelError::Permission(msg) | ChannelError::Crypto(msg) => {
            Failure(StatusCode::INTERNAL_SERVER_ERROR, msg)
        }
        other => Failure(StatusCode::BAD_REQUEST, other.to_string()),
    }
}

pub async fn status(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    {
        let db = app.db.lock().await;
        secretary_reader(&mode, &db)?;
        db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    }
    let oauth = bridge::feishu_oauth(&app.config.dir)?;
    let slot = ActorKind::User.default_slot();
    let summary = oauth.status(id, slot).map_err(map_error)?;
    Ok(Json(json!({"auth": summary})))
}

pub async fn login(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    req: Option<Json<LoginInput>>,
) -> Api {
    {
        let db = app.db.lock().await;
        admin(&mode, &db)?;
        db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    }
    bridge::ensure_bot_slot(&app, id).await?;
    let input = req.map(|Json(v)| v).unwrap_or_default();
    let oauth = bridge::feishu_oauth(&app.config.dir)?;
    let slot = ActorKind::User.default_slot();
    let started = oauth
        .start_device_login(
            id,
            slot,
            &input.scopes,
            input.expected_open_id.as_deref(),
            input.force,
            None,
        )
        .await
        .map_err(map_error)?;
    Ok(Json(json!({"device_auth": started})))
}

pub async fn poll(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    req: Option<Json<PollInput>>,
) -> Api {
    {
        let db = app.db.lock().await;
        admin(&mode, &db)?;
        db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    }
    let input = req.map(|Json(v)| v).unwrap_or_default();
    let session_id = input.session_id.or(input.device_code_handle);
    let oauth = bridge::feishu_oauth(&app.config.dir)?;
    let slot = ActorKind::User.default_slot();
    match oauth
        .poll_device_login(id, slot, session_id.as_deref(), input.force, None)
        .await
        .map_err(map_error)?
    {
        DevicePollResult::Pending { interval } => {
            Ok(Json(json!({"status": "pending", "interval": interval})))
        }
        DevicePollResult::SlowDown { interval } => {
            Ok(Json(json!({"status": "slow_down", "interval": interval})))
        }
        DevicePollResult::Authorized(_) => {
            let summary = oauth.status(id, slot).map_err(map_error)?;
            Ok(Json(json!({"status": "authorized", "auth": summary})))
        }
    }
}

pub async fn refresh(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    {
        let db = app.db.lock().await;
        admin(&mode, &db)?;
        db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    }
    let oauth = bridge::feishu_oauth(&app.config.dir)?;
    let slot = ActorKind::User.default_slot();
    oauth
        .refresh_user_grant(id, slot, None)
        .await
        .map_err(map_error)?;
    let summary = oauth.status(id, slot).map_err(map_error)?;
    Ok(Json(json!({"auth": summary})))
}

pub async fn recover(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    req: Option<Json<RecoverInput>>,
) -> Api {
    {
        let db = app.db.lock().await;
        admin(&mode, &db)?;
        db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    }
    let input = req.map(|Json(v)| v).unwrap_or_default();
    let oauth = bridge::feishu_oauth(&app.config.dir)?;
    let slot = ActorKind::User.default_slot();
    oauth
        .recover(
            id,
            slot,
            input.payload.as_deref(),
            input.verified_open_id.as_deref(),
        )
        .map_err(map_error)?;
    let summary = oauth.status(id, slot).map_err(map_error)?;
    Ok(Json(json!({"auth": summary})))
}

pub async fn revoke(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    {
        let db = app.db.lock().await;
        admin(&mode, &db)?;
        db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    }
    let oauth = bridge::feishu_oauth(&app.config.dir)?;
    let slot = ActorKind::User.default_slot();
    oauth.revoke(id, slot).map_err(map_error)?;
    let summary = oauth.status(id, slot).map_err(map_error)?;
    Ok(Json(json!({"auth": summary})))
}
