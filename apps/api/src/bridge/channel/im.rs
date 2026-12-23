use super::{DeliveryHost, vault};
use crate::{Api, App, Failure};
use time::OffsetDateTime;
use workshop_channel::delivery::cage::Ironcage;
use workshop_channel::{BotSecret, DeliveryAction, DeliveryCommand, ImReadCommand, ImReadQuery};
use workshop_core::{
    ActorKind, Channel, ChannelDelivery, ChannelSecurityKind, ChannelSecuritySeverity, DeliveryId,
    DeliveryKind, DeliveryStatus,
};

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
async fn store_external_id(app: &App, channel: workshop_core::ChannelId, key: &str, ext: &str) {
    let db = app.db.lock().await;
    let Ok(Some(mut row)) = db.get_channel_delivery_by_key(channel, key) else {
        return;
    };
    if let Some(obj) = row.data.as_object_mut() {
        obj.insert("external_message_id".into(), serde_json::json!(ext));
    }
    row.updated_at = OffsetDateTime::now_utc();
    let _ = db.update_channel_delivery(&row);
}

async fn update_record(
    app: &App,
    channel_id: workshop_core::ChannelId,
    key: &str,
    status: DeliveryStatus,
    intent_id: Option<&str>,
) {
    let db = app.db.lock().await;
    let Ok(Some(mut row)) = db.get_channel_delivery_by_key(channel_id, key) else {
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

fn delivery_meta(
    db: &crate::Store,
    channel: &Channel,
    action: &DeliveryAction,
) -> serde_json::Value {
    match action {
        DeliveryAction::SendMessage {
            receive_id_type,
            receive_id,
            msg_type,
            content,
        } => {
            let chat_id = (receive_id_type == "chat_id").then(|| receive_id.clone());
            serde_json::json!({
                "kind": action.kind_name(),
                "chat_id": chat_id,
                "receive_id": receive_id,
                "msg_type": msg_type,
                "rendered_text": workshop_channel::flatten_message(msg_type, content),
                "raw_payload_json": content,
            })
        }
        DeliveryAction::ReplyMessage {
            message_id,
            msg_type,
            content,
            ..
        } => {
            let found = db
                .find_ingress_by_external_id(channel.id, message_id)
                .ok()
                .flatten();
            serde_json::json!({
                "kind": action.kind_name(),
                "chat_id": found.as_ref().map(|e| e.chat_id.clone()),
                "thread_id": found.as_ref().and_then(|e| e.root_id.clone()),
                "reply_to": message_id,
                "msg_type": msg_type,
                "rendered_text": workshop_channel::flatten_message(msg_type, content),
                "raw_payload_json": content,
            })
        }
        DeliveryAction::PatchCard { message_id, card } => {
            let (chat_id, thread_id) = patch_card_meta(db, channel.id, message_id);
            serde_json::json!({
                "kind": action.kind_name(),
                "chat_id": chat_id,
                "thread_id": thread_id,
                "reply_to": message_id,
                "msg_type": "interactive",
                "rendered_text": workshop_channel::flatten_value("interactive", card),
                "raw_payload_json": card.to_string(),
            })
        }
        _ => serde_json::json!({"kind": action.kind_name()}),
    }
}

pub async fn deliver(
    app: &App,
    channel: &Channel,
    key: String,
    action: DeliveryAction,
) -> Api<workshop_core::DeliveryIntent> {
    deliver_kind_with_actor(
        app,
        channel,
        key,
        action,
        DeliveryKind::Message,
        ActorKind::Bot,
        None,
    )
    .await
}

pub async fn deliver_with_actor(
    app: &App,
    channel: &Channel,
    key: String,
    action: DeliveryAction,
    actor_kind: ActorKind,
    delegated_by: Option<String>,
) -> Api<workshop_core::DeliveryIntent> {
    deliver_kind_with_actor(
        app,
        channel,
        key,
        action,
        DeliveryKind::Message,
        actor_kind,
        delegated_by,
    )
    .await
}

pub async fn deliver_kind(
    app: &App,
    channel: &Channel,
    key: String,
    action: DeliveryAction,
    delivery_kind: DeliveryKind,
) -> Api<workshop_core::DeliveryIntent> {
    deliver_kind_with_actor(
        app,
        channel,
        key,
        action,
        delivery_kind,
        ActorKind::Bot,
        None,
    )
    .await
}

pub async fn deliver_kind_with_actor(
    app: &App,
    channel: &Channel,
    key: String,
    action: DeliveryAction,
    delivery_kind: DeliveryKind,
    actor_kind: ActorKind,
    delegated_by: Option<String>,
) -> Api<workshop_core::DeliveryIntent> {
    if key.trim().is_empty() {
        return Err(Failure(
            axum::http::StatusCode::BAD_REQUEST,
            "idempotency_key required".into(),
        ));
    }
    let now = OffsetDateTime::now_utc();
    let (data, chat_id, thread_id) = {
        let db = app.db.lock().await;
        let mut data = delivery_meta(&db, channel, &action);
        if let Some(obj) = data.as_object_mut() {
            obj.insert(
                "delivery_kind".into(),
                serde_json::json!(delivery_kind.as_str()),
            );
            obj.insert("actor_kind".into(), serde_json::json!(actor_kind.as_str()));
            if let Some(by) = delegated_by.as_deref() {
                obj.insert("delegated_by".into(), serde_json::json!(by));
            }
        }
        let chat = data
            .get("chat_id")
            .and_then(|v| v.as_str())
            .map(String::from);
        let thread = data
            .get("thread_id")
            .and_then(|v| v.as_str())
            .map(String::from);
        (data, chat, thread)
    };
    let mut record = ChannelDelivery {
        id: DeliveryId::new(),
        channel_id: channel.id,
        idempotency_key: key.clone(),
        status: DeliveryStatus::Pending,
        delivery_kind,
        data,
        created_at: now,
        updated_at: now,
    };
    {
        let db = app.db.lock().await;
        let _ = db.create_channel_delivery(&record)?;
    }
    if let Err(violation) = Ironcage::global().check(&action) {
        record.data = serde_json::json!({
            "kind": action.kind_name(),
            "chat_id": chat_id,
            "thread_id": thread_id,
            "rendered_text": "[blocked by ironcage]",
            "code": violation.code,
        });
        record.status = DeliveryStatus::FailedTerminal;
        record.updated_at = OffsetDateTime::now_utc();
        let sev = if violation.force_leader_fallback {
            ChannelSecuritySeverity::Critical
        } else {
            ChannelSecuritySeverity::High
        };
        let sec = super::alert::make_security_event(
            channel.id,
            chat_id,
            thread_id,
            "outbound",
            sev,
            ChannelSecurityKind::IronCageBlock,
            violation.code,
            "outbound delivery blocked by ironcage",
            Some(
                serde_json::json!({"code": violation.code, "rule": violation.subrule, "reason": violation.reason}).to_string(),
            ),
            vec![violation.code.into()],
            Some(record.id.to_string()),
            None,
        );
        {
            let db = app.db.lock().await;
            let _ = db.update_channel_delivery(&record);
            let _ = db.record_security_event(&sec);
        }
        super::alert::red_light(app, channel, &sec).await;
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
            if let Some(ext) = intent
                .receipt
                .as_ref()
                .and_then(|r| r.external_message_id.as_deref())
            {
                store_external_id(app, channel.id, &record.idempotency_key, ext).await;
            }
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
            let mut parts = reason.split('|');
            let code = parts.next().unwrap_or("capability_denied");
            let rule = parts.next();
            update_record(
                app,
                channel.id,
                &record.idempotency_key,
                DeliveryStatus::FailedTerminal,
                None,
            )
            .await;
            let sev = if code == "credential_leak" {
                ChannelSecuritySeverity::Critical
            } else {
                ChannelSecuritySeverity::High
            };
            let sec = super::alert::make_security_event(
                channel.id,
                chat_id,
                thread_id,
                "outbound",
                sev,
                ChannelSecurityKind::IronCageBlock,
                code,
                "outbound delivery blocked by delivery host",
                Some(serde_json::json!({"code": code, "rule": rule}).to_string()),
                vec![code.to_string()],
                Some(record.id.to_string()),
                None,
            );
            {
                let db = app.db.lock().await;
                let _ = db.record_security_event(&sec);
            }
            super::alert::red_light(app, channel, &sec).await;
            let body = format!(
                "{{\"error\":\"delivery blocked\",\"code\":\"iron_cage\",\"reason\":\"{code}\"}}"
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
    if let Ok(mut rows) = db.list_channel_deliveries_including_ephemeral(None) {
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
    read_meta(app, channel, query)
        .await
        .map_err(|_| Failure(axum::http::StatusCode::BAD_GATEWAY, "IM read failed".into()))
}

pub(crate) async fn read_meta(
    app: &App,
    channel: &Channel,
    query: ImReadQuery,
) -> std::result::Result<serde_json::Value, String> {
    let credential = credentials(app, channel).await.map_err(|e| e.1)?;
    let host = DeliveryHost::connect(&app.config.dir)
        .await
        .map_err(|_| "delivery host unavailable".to_string())?;
    host.client()
        .read(ImReadCommand {
            credential,
            api_base: std::env::var("WORKSHOP_FEISHU_API_BASE").ok(),
            query,
        })
        .await
        .map_err(|err| workshop_channel::sanitize_error(&err.to_string()))
}

fn patch_card_meta(
    db: &workshop_store::Store,
    channel_id: workshop_core::ChannelId,
    message_id: &str,
) -> (Option<String>, Option<String>) {
    if let Ok(Some(ev)) = db.find_ingress_by_external_id(channel_id, message_id) {
        return (Some(ev.chat_id), ev.root_id);
    }
    let Ok(Some(live)) =
        workshop_store::channel::live::find_live_status_by_message_id(db, channel_id, message_id)
    else {
        return (None, None);
    };
    let root = db
        .get_ingress(live.ingress_id)
        .ok()
        .flatten()
        .and_then(|ev| ev.root_id);
    (Some(live.chat_id), root)
}
