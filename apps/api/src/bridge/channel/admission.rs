use super::{DeliveryHost, vault};
use crate::{App, Clock};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex as StdMutex, OnceLock},
};
use tokio::sync::Mutex;
use workshop_channel::{
    AdmissionEngine, BotSecret, ChannelError, DeliveryAction, DeliveryCommand, StaticPayload,
};
use workshop_core::{
    Channel, ChannelDelivery, ChannelMode, DeliveryId, DeliveryPolicy, DeliveryStatus, IngressEvent,
};

type EngineMap = HashMap<PathBuf, Arc<Mutex<AdmissionEngine>>>;

static ENGINES: OnceLock<StdMutex<EngineMap>> = OnceLock::new();

pub(crate) fn parent_id(raw: Option<&str>) -> Option<String> {
    raw.and_then(|value| serde_json::from_str::<Value>(value).ok())
        .and_then(|value| {
            value
                .get("parent_id")
                .or_else(|| value.get("parent_message_id"))
                .and_then(Value::as_str)
                .map(String::from)
        })
}

pub(crate) fn engine(dir: &Path) -> Arc<Mutex<AdmissionEngine>> {
    let key = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let map = ENGINES.get_or_init(|| StdMutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(key)
        .or_insert_with(|| Arc::new(Mutex::new(AdmissionEngine::new())))
        .clone()
}

fn secret_from_value(value: &serde_json::Value) -> Option<BotSecret> {
    let app_id = value.get("app_id")?.as_str()?;
    let app_secret = value.get("app_secret")?.as_str()?;
    Some(BotSecret {
        app_id: app_id.into(),
        app_secret: app_secret.into(),
        encrypt_key: value
            .get("encrypt_key")
            .and_then(serde_json::Value::as_str)
            .map(String::from),
        verification_token: value
            .get("verification_token")
            .and_then(serde_json::Value::as_str)
            .map(String::from),
    })
}

fn build_action(event: &IngressEvent, payload: StaticPayload) -> DeliveryAction {
    let (msg_type, content) = match payload.card_json {
        Some(card) => (
            "interactive".to_string(),
            serde_json::to_string(&card).unwrap_or_else(|_| "{}".into()),
        ),
        None => (
            "text".to_string(),
            serde_json::json!({ "text": payload.text.unwrap_or_default() }).to_string(),
        ),
    };
    DeliveryAction::ReplyMessage {
        message_id: event.external_id.clone(),
        msg_type,
        content,
        reply_in_thread: event.root_id.is_some(),
    }
}

fn can_deliver(channel: &Channel) -> bool {
    channel.has_credentials
        && channel.mode == ChannelMode::IngressAndDelivery
        && channel.delivery_policy != DeliveryPolicy::Disabled
}

async fn finish_delivery(
    app: &App,
    mut record: ChannelDelivery,
    status: DeliveryStatus,
    note: &str,
) {
    record.status = status;
    record.updated_at = Clock::now_utc();
    if let Some(obj) = record.data.as_object_mut() {
        obj.insert("outcome".into(), serde_json::json!(note));
    }
    let db = app.db.lock().await;
    let _ = db.update_channel_delivery(&record);
}

fn load_secret(dir: &Path, db: &workshop_store::Store, channel: &Channel) -> Option<BotSecret> {
    if !can_deliver(channel) {
        return None;
    }
    let (ct, nonce, _) = db.get_channel_secret(channel.id).ok()??;
    let val = vault::open(dir, channel.id, &ct, &nonce).ok()?;
    secret_from_value(&val)
}

pub(crate) async fn dispatch_static_reply(
    app: &App,
    channel: &Channel,
    event: &IngressEvent,
    decision_label: &str,
    payload: StaticPayload,
) {
    let now = Clock::now_utc();
    let idempotency_key = format!("admission:{}:{}", event.channel_id, event.external_id);
    let action = build_action(event, payload);
    let record = ChannelDelivery {
        id: DeliveryId::new(),
        channel_id: channel.id,
        idempotency_key: idempotency_key.clone(),
        status: DeliveryStatus::Pending,
        delivery_kind: workshop_core::DeliveryKind::Message,
        data: serde_json::json!({
            "kind": "admission_static_reply",
            "decision": decision_label,
            "ingress_id": event.id,
            "external_id": event.external_id,
            "chat_id": event.chat_id,
        }),
        created_at: now,
        updated_at: now,
    };
    let secret = {
        let db = app.db.lock().await;
        match db.create_channel_delivery(&record) {
            Ok(true) => {}
            _ => return,
        }
        load_secret(&app.config.dir, &db, channel)
    };
    let Some(secret) = secret else {
        finish_delivery(
            app,
            record,
            DeliveryStatus::Cancelled,
            "delivery_disabled_or_no_credentials",
        )
        .await;
        return;
    };
    let credential = match vault::ensure_delivery_handle(&app.config.dir, channel.id, &secret) {
        Ok(handle) => handle,
        Err(_) => {
            finish_delivery(
                app,
                record,
                DeliveryStatus::Cancelled,
                "credential_handle_unavailable",
            )
            .await;
            return;
        }
    };
    drop(secret);
    let host = match DeliveryHost::connect(&app.config.dir).await {
        Ok(host) => host,
        Err(_) => {
            finish_delivery(
                app,
                record,
                DeliveryStatus::Cancelled,
                "delivery_host_unavailable",
            )
            .await;
            return;
        }
    };
    let command = DeliveryCommand {
        idempotency_key,
        credential,
        api_base: std::env::var("WORKSHOP_FEISHU_API_BASE").ok(),
        action,
    };
    match host.client().execute(command).await {
        Ok(intent) => {
            let status = intent.outcome.status();
            finish_delivery(app, record, status, &intent.intent_id).await;
        }
        Err(ChannelError::UnknownOutcome { reason, .. }) => {
            finish_delivery(app, record, DeliveryStatus::Unknown, &reason).await;
        }
        Err(err) => {
            finish_delivery(app, record, DeliveryStatus::Cancelled, &err.to_string()).await;
        }
    }
}
