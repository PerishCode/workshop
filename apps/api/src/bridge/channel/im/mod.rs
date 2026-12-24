mod backfill;

use super::{DeliveryHost, vault};
use crate::{Api, App, Failure};
use axum::http::StatusCode;
use backfill::{applied_ids, update_record};
use serde_json::{Value, json};
use time::OffsetDateTime;
use workshop_channel::delivery::cage::Ironcage;
use workshop_channel::{ChannelError, DeliveryAction, DeliveryCommand, ImReadCommand, ImReadQuery};
use workshop_core::{
    ActorKind, CapabilityScope, Channel, ChannelDelivery, ChannelId, ChannelSecurityKind,
    ChannelSecuritySeverity, DeliveryId, DeliveryIntent, DeliveryKind, DeliveryStatus,
};

fn spawn_post_withdraw(app: &App, channel: &Channel, withdrawal: Option<(String, Option<String>)>) {
    let Some((message_id, chat)) = withdrawal else {
        return;
    };
    let (owned, copy) = (app.clone(), channel.clone());
    tokio::spawn(async move {
        match chat {
            Some(c) => super::ack::withdraw_chat(&owned, &copy, &c).await,
            None => super::ack::withdraw(&owned, &copy, &message_id).await,
        }
    });
}

async fn connect_host(app: &App) -> Api<DeliveryHost> {
    DeliveryHost::connect(&app.config.dir).await.map_err(|_| {
        Failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "delivery host unavailable".into(),
        )
    })
}

fn reply_meta(
    db: &crate::Store,
    cid: ChannelId,
    action: &DeliveryAction,
    mid: &str,
    msg_type: Option<&str>,
    rendered: String,
    raw: Option<String>,
) -> Value {
    let (chat_id, thread_id) = patch_card_meta(db, cid, mid);
    let mut obj = json!({
        "kind": action.kind_name(), "chat_id": chat_id, "thread_id": thread_id,
        "reply_to": mid, "rendered_text": rendered,
    });
    if let Some(mt) = msg_type {
        obj["msg_type"] = json!(mt);
    }
    if let Some(r) = raw {
        obj["raw_payload_json"] = json!(r);
    }
    obj
}

fn deliver_meta(db: &crate::Store, channel: &Channel, action: &DeliveryAction) -> Value {
    let cid = channel.id;
    match action {
        DeliveryAction::SendMessage {
            receive_id_type,
            receive_id,
            msg_type,
            content,
        } => json!({
            "kind": action.kind_name(),
            "chat_id": (receive_id_type == "chat_id").then(|| receive_id.clone()),
            "receive_id_type": receive_id_type,
            "receive_id": receive_id,
            "msg_type": msg_type,
            "rendered_text": workshop_channel::flatten_message(msg_type, content),
            "raw_payload_json": content,
        }),
        DeliveryAction::ReplyMessage {
            message_id,
            msg_type,
            content,
            ..
        }
        | DeliveryAction::EditMessage {
            message_id,
            msg_type,
            content,
        } => {
            let text = workshop_channel::flatten_message(msg_type, content);
            reply_meta(
                db,
                cid,
                action,
                message_id,
                Some(msg_type),
                text,
                Some(content.clone()),
            )
        }
        DeliveryAction::PatchCard { message_id, card } => {
            let text = workshop_channel::flatten_value("interactive", card);
            reply_meta(
                db,
                cid,
                action,
                message_id,
                Some("interactive"),
                text,
                Some(card.to_string()),
            )
        }
        DeliveryAction::AddReaction {
            message_id,
            emoji_type,
        } => {
            let text = format!("[react:{emoji_type}]");
            reply_meta(db, cid, action, message_id, None, text, None)
        }
        DeliveryAction::DeleteReaction {
            message_id,
            reaction_id,
        } => {
            let text = format!("[unreact:{reaction_id}]");
            reply_meta(db, cid, action, message_id, None, text, None)
        }
        DeliveryAction::DeleteMessage { message_id } => json!({
            "kind": action.kind_name(),
            "rendered_text": format!("[recall:{message_id}]"),
        }),
        DeliveryAction::UploadMedia {
            kind,
            file_name,
            content_type,
            ..
        } => json!({
            "kind": action.kind_name(),
            "rendered_text": format!("[upload:{kind:?}:{file_name}]"),
            "msg_type": content_type,
        }),
    }
}

struct BlockMeta<'a> {
    chat: Option<String>,
    thread: Option<String>,
    critical: bool,
    code: &'a str,
    summary: &'a str,
    detail: Value,
    update_row: bool,
}

async fn alert_block(app: &App, channel: &Channel, record: &ChannelDelivery, meta: BlockMeta<'_>) {
    let sev = if meta.critical {
        ChannelSecuritySeverity::Critical
    } else {
        ChannelSecuritySeverity::High
    };
    let sec = super::alert::make_security_event(
        channel.id,
        meta.chat,
        meta.thread,
        "outbound",
        sev,
        ChannelSecurityKind::IronCageBlock,
        meta.code,
        meta.summary,
        Some(meta.detail.to_string()),
        vec![meta.code.into()],
        Some(record.id.to_string()),
        None,
    );
    let db = app.db.lock().await;
    if meta.update_row {
        let _ = db.update_channel_delivery(record);
    }
    let _ = db.record_security_event(&sec);
    drop(db);
    super::alert::red_light(app, channel, &sec).await;
}

pub async fn deliver(
    app: &App,
    channel: &Channel,
    key: String,
    action: DeliveryAction,
) -> Api<DeliveryIntent> {
    let (k, a) = (DeliveryKind::Message, ActorKind::Bot);
    deliver_kind_with_actor(app, channel, key, action, k, a, None).await
}

pub async fn deliver_with_actor(
    app: &App,
    channel: &Channel,
    key: String,
    action: DeliveryAction,
    actor_kind: ActorKind,
    delegated_by: Option<String>,
) -> Api<DeliveryIntent> {
    let k = DeliveryKind::Message;
    deliver_kind_with_actor(app, channel, key, action, k, actor_kind, delegated_by).await
}

pub async fn deliver_kind(
    app: &App,
    channel: &Channel,
    key: String,
    action: DeliveryAction,
    delivery_kind: DeliveryKind,
) -> Api<DeliveryIntent> {
    let a = ActorKind::Bot;
    deliver_kind_with_actor(app, channel, key, action, delivery_kind, a, None).await
}

pub async fn deliver_kind_with_actor(
    app: &App,
    channel: &Channel,
    key: String,
    action: DeliveryAction,
    delivery_kind: DeliveryKind,
    actor_kind: ActorKind,
    delegated_by: Option<String>,
) -> Api<DeliveryIntent> {
    if key.trim().is_empty() {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "idempotency_key required".into(),
        ));
    }
    let now = OffsetDateTime::now_utc();
    let (data, chat_id, thread_id) = {
        let db = app.db.lock().await;
        let mut data = deliver_meta(&db, channel, &action);
        if let Some(obj) = data.as_object_mut() {
            obj.insert("delivery_kind".into(), json!(delivery_kind.as_str()));
            obj.insert("actor_kind".into(), json!(actor_kind.as_str()));
            if let Some(by) = delegated_by.as_deref() {
                obj.insert("delegated_by".into(), json!(by));
            }
        }
        let chat = data
            .get("chat_id")
            .and_then(Value::as_str)
            .map(String::from);
        let thread = data
            .get("thread_id")
            .and_then(Value::as_str)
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
    let db = app.db.lock().await;
    let _ = db.create_channel_delivery(&record)?;
    drop(db);
    if let Err(v) = Ironcage::global().check(&action) {
        record.data = json!({
            "kind": action.kind_name(), "chat_id": chat_id, "thread_id": thread_id,
            "delivery_kind": delivery_kind.as_str(), "actor_kind": actor_kind.as_str(),
            "delegated_by": delegated_by, "rendered_text": "[blocked by ironcage]", "code": v.code,
        });
        record.status = DeliveryStatus::FailedTerminal;
        record.updated_at = OffsetDateTime::now_utc();
        let meta = BlockMeta {
            chat: chat_id,
            thread: thread_id,
            critical: v.force_leader_fallback,
            code: v.code,
            summary: "outbound delivery blocked by ironcage",
            detail: json!({"code": v.code, "rule": v.subrule, "reason": v.reason}),
            update_row: true,
        };
        alert_block(app, channel, &record, meta).await;
        let body = json!({"error":"delivery blocked","code":v.code,"reason":v.reason}).to_string();
        return Err(Failure(StatusCode::UNPROCESSABLE_ENTITY, body));
    }
    let credential =
        vault::delivery_credential(app, channel, actor_kind, CapabilityScope::UserWrite).await?;
    let host = connect_host(app).await?;
    let command = DeliveryCommand {
        idempotency_key: key,
        credential,
        api_base: std::env::var("WORKSHOP_FEISHU_API_BASE").ok(),
        action,
    };
    let formal_chat = chat_id.clone();
    let formal_reply = delivery_kind == DeliveryKind::Message
        && matches!(
            command.action,
            DeliveryAction::SendMessage { .. } | DeliveryAction::ReplyMessage { .. }
        );
    let withdrawal = match &command.action {
        DeliveryAction::ReplyMessage { message_id, .. } => Some((message_id.clone(), None)),
        DeliveryAction::SendMessage { receive_id, .. } => {
            Some((String::new(), Some(receive_id.clone())))
        }
        _ => None,
    };
    match host.client().execute(command).await {
        Ok(intent) => {
            let (ext, resolved_chat) = applied_ids(&intent);
            let (cid, key) = (channel.id, &record.idempotency_key);
            update_record(
                app,
                cid,
                key,
                Some(intent.outcome.status()),
                Some(&intent.intent_id),
                ext,
                resolved_chat,
            )
            .await;
            if !formal_reply {
                spawn_post_withdraw(app, channel, withdrawal);
                return Ok(intent);
            }
            if let Some(chat) = formal_chat.as_deref().or(resolved_chat) {
                super::ack::live::close_and_recall_chat_live(app, channel, chat, None).await;
            }
            spawn_post_withdraw(app, channel, withdrawal);
            Ok(intent)
        }
        Err(ChannelError::UnknownOutcome { intent_id, reason }) => {
            let (cid, key) = (channel.id, &record.idempotency_key);
            update_record(
                app,
                cid,
                key,
                Some(DeliveryStatus::Unknown),
                Some(&intent_id),
                None,
                None,
            )
            .await;
            Err(Failure(
                StatusCode::CONFLICT,
                format!("unknown outcome {intent_id}: {reason}"),
            ))
        }
        Err(ChannelError::CapabilityDenied(reason)) => {
            let mut parts = reason.split('|');
            let code = parts.next().unwrap_or("capability_denied");
            let detail = json!({"code": code, "rule": parts.next()});
            let (cid, key) = (channel.id, &record.idempotency_key);
            update_record(
                app,
                cid,
                key,
                Some(DeliveryStatus::FailedTerminal),
                None,
                None,
                None,
            )
            .await;
            let meta = BlockMeta {
                chat: chat_id,
                thread: thread_id,
                critical: code == "credential_leak",
                code,
                summary: "outbound delivery blocked by delivery host",
                detail,
                update_row: false,
            };
            alert_block(app, channel, &record, meta).await;
            let body = format!(
                "{{\"error\":\"delivery blocked\",\"code\":\"iron_cage\",\"reason\":\"{code}\"}}"
            );
            Err(Failure(StatusCode::UNPROCESSABLE_ENTITY, body))
        }
        Err(err) => Err(Failure(StatusCode::CONFLICT, err.to_string())),
    }
}

pub async fn inspect(app: &App, key: &str) -> Api<Option<DeliveryIntent>> {
    let host = connect_host(app).await?;
    host.client()
        .inspect_intent(key)
        .await
        .map_err(|_| Failure(StatusCode::BAD_GATEWAY, "intent lookup failed".into()))
}

pub async fn reconcile(
    app: &App,
    intent_id: &str,
    resolution: workshop_channel::ReconcileAction,
) -> Api<DeliveryIntent> {
    let host = connect_host(app).await?;
    let intent = host
        .client()
        .reconcile(intent_id, resolution)
        .await
        .map_err(|_| Failure(StatusCode::BAD_GATEWAY, "intent reconcile failed".into()))?;
    let db = app.db.lock().await;
    if let Ok(mut rows) = db.list_channel_deliveries_including_ephemeral(None)
        && let Some(mut row) = rows
            .drain(..)
            .find(|item| item.data.get("intent_id").and_then(Value::as_str) == Some(intent_id))
    {
        row.status = intent.outcome.status();
        row.updated_at = OffsetDateTime::now_utc();
        let _ = db.update_channel_delivery(&row);
    }
    Ok(intent)
}

pub async fn read(app: &App, channel: &Channel, query: ImReadQuery) -> Api<Value> {
    read_with_actor(app, channel, query, ActorKind::Bot).await
}

pub async fn read_with_actor(
    app: &App,
    channel: &Channel,
    query: ImReadQuery,
    actor: ActorKind,
) -> Api<Value> {
    let is_batch = matches!(query, ImReadQuery::BatchGetMessages { .. });
    let mut data = read_meta_with_actor(app, channel, query, actor)
        .await
        .map_err(|_| Failure(StatusCode::BAD_GATEWAY, "IM read failed".into()))?;
    if !is_batch {
        return Ok(data);
    }
    let db = app.db.lock().await;
    if let Ok(ids) = db.list_channel_identities(channel.id) {
        let names = ids
            .into_iter()
            .filter_map(|i| i.display_name.map(|n| (i.open_id, n)))
            .collect();
        workshop_channel::apply_sender_names(&mut data, &names);
    }
    Ok(data)
}

pub(crate) async fn read_meta(
    app: &App,
    channel: &Channel,
    query: ImReadQuery,
) -> std::result::Result<Value, String> {
    read_meta_with_actor(app, channel, query, ActorKind::Bot).await
}

pub(crate) async fn read_meta_with_actor(
    app: &App,
    channel: &Channel,
    query: ImReadQuery,
    actor: ActorKind,
) -> std::result::Result<Value, String> {
    let credential = vault::delivery_credential(app, channel, actor, CapabilityScope::UserRead)
        .await
        .map_err(|e| e.1)?;
    let host = DeliveryHost::connect(&app.config.dir)
        .await
        .map_err(|_| "delivery host unavailable".to_string())?;
    let cmd = ImReadCommand {
        credential,
        api_base: std::env::var("WORKSHOP_FEISHU_API_BASE").ok(),
        query,
    };
    host.client()
        .read(cmd)
        .await
        .map_err(|err| workshop_channel::sanitize_error(&err.to_string()))
}

fn patch_card_meta(
    db: &crate::Store,
    cid: ChannelId,
    mid: &str,
) -> (Option<String>, Option<String>) {
    if let Ok(Some(ev)) = db.find_ingress_by_external_id(cid, mid) {
        return (Some(ev.chat_id), ev.root_id);
    }
    let Ok(Some(live)) =
        workshop_store::channel::live::find_live_status_by_message_id(db, cid, mid)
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
