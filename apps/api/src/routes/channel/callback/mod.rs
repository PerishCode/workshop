pub mod auth;
pub mod intake;
mod submit;
use super::*;
use crate::bridge::channel::vault;
use crate::inbox::interact::{receipt_wake, wake};
use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::Value;
use workshop_channel::{CallbackSignature, verify_and_parse_callback, verify_feishu_signature};
use workshop_core::{InteractionStatus, split_secrets, validate_payload};

fn header(headers: &HeaderMap, names: &[&str]) -> Option<String> {
    names
        .iter()
        .find_map(|name| headers.get(*name))
        .and_then(|value| value.to_str().ok())
        .map(String::from)
}

pub async fn callback(
    State(app): State<App>,
    Path(channel_id): Path<ChannelId>,
    headers: HeaderMap,
    body: Bytes,
) -> Api<Response> {
    let raw: Value = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let signature = CallbackSignature {
        timestamp: header(
            &headers,
            &["x-lark-request-timestamp", "x-feishu-request-timestamp"],
        )
        .ok_or(StatusCode::UNAUTHORIZED)?,
        nonce: header(
            &headers,
            &["x-lark-request-nonce", "x-feishu-request-nonce"],
        )
        .ok_or(StatusCode::UNAUTHORIZED)?,
        signature: header(&headers, &["x-lark-signature", "x-feishu-signature"])
            .ok_or(StatusCode::UNAUTHORIZED)?,
    };
    let (ciphertext, stored_nonce, _) = {
        let db = app.db.lock().await;
        db.get_channel(channel_id)?.ok_or(StatusCode::NOT_FOUND)?;
        db.get_channel_secret(channel_id)?
            .ok_or(StatusCode::UNAUTHORIZED)?
    };
    let secret = vault::open(&app.config.dir, channel_id, &ciphertext, &stored_nonce)
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let key = secret
        .get("encrypt_key")
        .and_then(Value::as_str)
        .or_else(|| secret.get("verification_token").and_then(Value::as_str))
        .ok_or(StatusCode::UNAUTHORIZED)?;
    verify_feishu_signature(key, &signature, &body).map_err(|_| StatusCode::UNAUTHORIZED)?;
    let is_intake = raw
        .pointer("/event/action/value/intake_id")
        .or_else(|| raw.pointer("/action/value/intake_id"))
        .is_some();
    if is_intake {
        return intake::handle_http_action(&app, channel_id, &raw).await;
    }
    let nonce = raw
        .pointer("/event/action/value/action_nonce")
        .and_then(Value::as_str)
        .or_else(|| {
            raw.pointer("/action/value/action_nonce")
                .and_then(Value::as_str)
        })
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let parsed = verify_and_parse_callback(&body, nonce, Some(key), Some(&signature))
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let item = {
        let db = app.db.lock().await;
        let mut item = db
            .get_interaction(parsed.interaction_id)?
            .ok_or(StatusCode::NOT_FOUND)?;
        if item.status != InteractionStatus::Pending {
            return Err(Failure(
                StatusCode::CONFLICT,
                "interaction is not pending".into(),
            ));
        }
        validate_payload(&item.schema, &parsed.payload).map_err(|_| {
            Failure(
                StatusCode::BAD_REQUEST,
                "invalid interaction payload".into(),
            )
        })?;
        let (redacted, secrets, digests) = split_secrets(&item.schema, &parsed.payload);
        if !secrets.is_empty() {
            return Err(Failure(
                StatusCode::BAD_REQUEST,
                "card callback cannot submit write-only secrets".into(),
            ));
        }
        let now = Clock::now_utc();
        item.status = InteractionStatus::Resolved;
        item.resolved_by = Some(format!("channel:{channel_id}"));
        item.redacted_payload = Some(redacted);
        item.secret_digests = digests;
        item.secret_burned = false;
        item.resolved_at = Some(now);
        item.updated_at = now;
        db.update_interaction(&item)?;
        app.emit(
            &db,
            Some(item.source_group_id),
            EventPayload::InteractionChanged(item.clone()),
        )?;
        item
    };
    wake(&app, receipt_wake(&item)).await;
    Ok(Json(
        json!({"schema":"2.0","status":"resolved","interaction_id":item.id,"payload":item.redacted_payload}),
    )
    .into_response())
}
