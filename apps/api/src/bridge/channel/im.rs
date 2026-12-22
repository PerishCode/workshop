use super::{DeliveryHost, vault};
use crate::{Api, App, Failure};
use time::OffsetDateTime;
use workshop_channel::delivery::cage::Ironcage;
use workshop_channel::{BotSecret, DeliveryAction, DeliveryCommand, ImReadCommand, ImReadQuery};
use workshop_core::{Channel, ChannelDelivery, DeliveryId, DeliveryStatus};

fn secret(value: &serde_json::Value) -> Option<BotSecret> {
    Some(BotSecret {
        app_id: value.get("app_id")?.as_str()?.into(),
        app_secret: value.get("app_secret")?.as_str()?.into(),
        encrypt_key: None,
        verification_token: None,
    })
}
fn spawn_withdraw(app: &App, channel: &Channel, message_id: String) {
    let owned = app.clone();
    let channel_copy = channel.clone();
    tokio::spawn(async move {
        super::ack::withdraw(&owned, &channel_copy, &message_id).await;
    });
}
fn spawn_withdraw_chat(app: &App, channel: &Channel, chat: String) {
    let owned = app.clone();
    let channel_copy = channel.clone();
    tokio::spawn(async move {
        super::ack::withdraw_chat(&owned, &channel_copy, &chat).await;
    });
}
fn spawn_post_withdraw(app: &App, channel: &Channel, withdrawal: Option<(String, Option<String>)>) {
    let Some((message_id, chat)) = withdrawal else {
        return;
    };
    match chat {
        Some(chat) => spawn_withdraw_chat(app, channel, chat),
        None => spawn_withdraw(app, channel, message_id),
    }
}
async fn credentials(app: &App, channel: &Channel) -> Api<workshop_core::CredentialHandle> {
    let db = app.db.lock().await;
    let (ct, nonce, _) = db.get_channel_secret(channel.id)?.ok_or(Failure(
        axum::http::StatusCode::FORBIDDEN,
        "channel credentials required".into(),
    ))?;
    let value = vault::open(&app.config.dir, channel.id, &ct, &nonce)?;
    let bot = secret(&value).ok_or(Failure(
        axum::http::StatusCode::FORBIDDEN,
        "channel credentials required".into(),
    ))?;
    drop(db);
    vault::ensure_delivery_handle(&app.config.dir, channel.id, &bot)
}
async fn update_record(
    app: &App,
    channel_id: workshop_core::ChannelId,
    key: &str,
    status: DeliveryStatus,
    intent_id: Option<&str>,
) {
    let db = app.db.lock().await;
    let Ok(mut rows) = db.list_channel_deliveries(Some(channel_id)) else {
        return;
    };
    let Some(mut row) = rows.drain(..).find(|item| item.idempotency_key == key) else {
        return;
    };
    row.status = status;
    row.updated_at = OffsetDateTime::now_utc();
    if let Some(id) = intent_id {
        if let Some(obj) = row.data.as_object_mut() {
            obj.insert("intent_id".into(), serde_json::json!(id));
        }
    }
    let _ = db.update_channel_delivery(&row);
}

pub async fn deliver(
    app: &App,
    channel: &Channel,
    key: String,
    action: DeliveryAction,
) -> Api<workshop_core::DeliveryIntent> {
    if key.trim().is_empty() {
        return Err(Failure(
            axum::http::StatusCode::BAD_REQUEST,
            "idempotency_key required".into(),
        ));
    }
    let now = OffsetDateTime::now_utc();
    let record = ChannelDelivery {
        id: DeliveryId::new(),
        channel_id: channel.id,
        idempotency_key: key.clone(),
        status: DeliveryStatus::Pending,
        data: serde_json::json!({"kind": action.kind_name()}),
        created_at: now,
        updated_at: now,
    };
    {
        let db = app.db.lock().await;
        let _ = db.create_channel_delivery(&record)?;
    }
    if let Err(violation) = Ironcage::global().check(&action) {
        update_record(
            app,
            channel.id,
            &record.idempotency_key,
            DeliveryStatus::FailedTerminal,
            None,
        )
        .await;
        let _ = super::notify::dispatch_alert(
            app,
            super::notify::ChannelAlert {
                channel_id: channel.id,
                channel_name: channel.name.clone(),
                alert_agent_id: channel.alert_agent_id,
                category: "iron_cage".into(),
                severity: super::notify::AlertSeverity::High,
                summary: "delivery blocked".into(),
                detail: violation.reason.into(),
                force_leader_fallback: violation.force_leader_fallback,
            },
        )
        .await;
        let body = serde_json::json!({"error":"delivery blocked","code":violation.code,"reason":violation.reason}).to_string();
        return Err(Failure(axum::http::StatusCode::UNPROCESSABLE_ENTITY, body));
    }
    let credential = credentials(app, channel).await?;
    let host = DeliveryHost::connect(&app.config.dir).await.map_err(|_| {
        Failure(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            "delivery host unavailable".into(),
        )
    })?;
    let command = DeliveryCommand {
        idempotency_key: key,
        credential,
        api_base: std::env::var("WORKSHOP_FEISHU_API_BASE").ok(),
        action,
    };
    let withdrawal = match &command.action {
        DeliveryAction::ReplyMessage { message_id, .. } => Some((message_id.clone(), None)),
        DeliveryAction::SendMessage { receive_id, .. } => {
            Some((String::new(), Some(receive_id.clone())))
        }
        _ => None,
    };
    let result = host.client().execute(command).await;
    match result {
        Ok(intent) => {
            update_record(
                app,
                channel.id,
                &record.idempotency_key,
                intent.outcome.status(),
                Some(&intent.intent_id),
            )
            .await;
            spawn_post_withdraw(app, channel, withdrawal);
            Ok(intent)
        }
        Err(workshop_channel::ChannelError::UnknownOutcome { intent_id, reason }) => {
            update_record(
                app,
                channel.id,
                &record.idempotency_key,
                DeliveryStatus::Unknown,
                Some(&intent_id),
            )
            .await;
            Err(Failure(
                axum::http::StatusCode::CONFLICT,
                format!("unknown outcome {intent_id}: {reason}"),
            ))
        }
        Err(workshop_channel::ChannelError::CapabilityDenied(reason)) => {
            update_record(
                app,
                channel.id,
                &record.idempotency_key,
                DeliveryStatus::FailedTerminal,
                None,
            )
            .await;
            let alert = super::notify::ChannelAlert {
                channel_id: channel.id,
                channel_name: channel.name.clone(),
                alert_agent_id: channel.alert_agent_id,
                category: "iron_cage".into(),
                severity: super::notify::AlertSeverity::High,
                summary: "delivery blocked".into(),
                detail: reason.clone(),
                force_leader_fallback: reason == "credential_leak",
            };
            let _ = super::notify::dispatch_alert(app, alert).await;
            let body = format!(
                "{{\"error\":\"delivery blocked\",\"code\":\"iron_cage\",\"reason\":\"{reason}\"}}"
            );
            Err(Failure(axum::http::StatusCode::UNPROCESSABLE_ENTITY, body))
        }
        Err(err) => Err(Failure(axum::http::StatusCode::CONFLICT, err.to_string())),
    }
}

pub async fn inspect(app: &App, key: &str) -> Api<Option<workshop_core::DeliveryIntent>> {
    let host = DeliveryHost::connect(&app.config.dir).await.map_err(|_| {
        Failure(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            "delivery host unavailable".into(),
        )
    })?;
    host.client().inspect_intent(key).await.map_err(|_| {
        Failure(
            axum::http::StatusCode::BAD_GATEWAY,
            "intent lookup failed".into(),
        )
    })
}
pub async fn reconcile(
    app: &App,
    intent_id: &str,
    resolution: workshop_channel::ReconcileAction,
) -> Api<workshop_core::DeliveryIntent> {
    let host = DeliveryHost::connect(&app.config.dir).await.map_err(|_| {
        Failure(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            "delivery host unavailable".into(),
        )
    })?;
    let intent = host
        .client()
        .reconcile(intent_id, resolution)
        .await
        .map_err(|_| {
            Failure(
                axum::http::StatusCode::BAD_GATEWAY,
                "intent reconcile failed".into(),
            )
        })?;
    let db = app.db.lock().await;
    if let Ok(mut rows) = db.list_channel_deliveries(None) {
        if let Some(mut row) = rows
            .drain(..)
            .find(|item| item.data.get("intent_id").and_then(|v| v.as_str()) == Some(intent_id))
        {
            row.status = intent.outcome.status();
            row.updated_at = OffsetDateTime::now_utc();
            let _ = db.update_channel_delivery(&row);
        }
    }
    Ok(intent)
}

pub async fn read(app: &App, channel: &Channel, query: ImReadQuery) -> Api<serde_json::Value> {
    let credential = credentials(app, channel).await?;
    let host = DeliveryHost::connect(&app.config.dir).await.map_err(|_| {
        Failure(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            "delivery host unavailable".into(),
        )
    })?;
    host.client()
        .read(ImReadCommand {
            credential,
            api_base: std::env::var("WORKSHOP_FEISHU_API_BASE").ok(),
            query,
        })
        .await
        .map_err(|_| Failure(axum::http::StatusCode::BAD_GATEWAY, "IM read failed".into()))
}
