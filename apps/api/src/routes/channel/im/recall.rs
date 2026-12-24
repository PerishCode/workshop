use super::*;
use axum::Json;
use axum::extract::{Path, State};
use serde::Deserialize;
use workshop_channel::DeliveryAction;

fn external_message_id(data: &Value) -> Option<&str> {
    data.get("external_message_id")
        .and_then(Value::as_str)
        .or_else(|| {
            data.pointer("/receipt/external_message_id")
                .and_then(Value::as_str)
        })
        .or_else(|| {
            data.pointer("/data/external_message_id")
                .and_then(Value::as_str)
        })
}

#[derive(Deserialize)]
pub(crate) struct RecallInput {
    pub message_id: String,
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub fallback_archive: bool,
    pub user_access_token: Option<String>,
    pub identity_mode: Option<String>,
    pub actor_kind: Option<ActorKind>,
}

pub(crate) async fn recall(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<RecallInput>,
) -> Api {
    let db = app.db.lock().await;
    admin(&mode, &db)?;
    if wants_user_identity(
        req.user_access_token.is_some(),
        req.identity_mode.as_deref(),
        req.actor_kind,
    ) {
        return Err(StatusCode::FORBIDDEN.into());
    }
    let channel = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let owned = db
        .list_channel_deliveries_including_ephemeral(Some(id))?
        .into_iter()
        .any(|row| {
            external_message_id(&row.data) == Some(req.message_id.as_str())
                && row.data.get("actor_kind").and_then(Value::as_str) != Some("user")
        });
    let live =
        workshop_store::channel::live::find_live_status_by_message_id(&db, id, &req.message_id)?
            .is_some();
    if !owned && !live {
        return Err(StatusCode::NOT_FOUND.into());
    }
    let _ =
        workshop_store::channel::live::close_live_statuses_by_message_id(&db, id, &req.message_id);
    drop(db);
    let intent = bridge::deliver_kind(
        &app,
        &channel,
        req.idempotency_key
            .unwrap_or_else(|| format!("recall:{}", req.message_id)),
        DeliveryAction::DeleteMessage {
            message_id: req.message_id.clone(),
        },
        DeliveryKind::EphemeralStatus,
    )
    .await?;
    if req.fallback_archive
        && !matches!(
            intent.outcome,
            workshop_core::DeliveryOutcome::Applied { .. }
        )
    {
        let clock = crate::bridge::channel::ack::local_hm(crate::Clock::now_utc());
        let card = crate::bridge::channel::ack::live::text_card(&format!(
            "<font color='grey'>✓ 已归档 · {clock}</font>"
        ));
        let archive = bridge::deliver_kind(
            &app,
            &channel,
            format!("recall:{}:archive", req.message_id),
            DeliveryAction::PatchCard {
                message_id: req.message_id.clone(),
                card,
            },
            DeliveryKind::EphemeralStatus,
        )
        .await?;
        return Ok(Json(json!({"intent": intent, "archive": archive})));
    }
    Ok(Json(json!({"intent": intent})))
}
