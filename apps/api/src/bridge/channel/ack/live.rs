use super::{initial_stage, local_hm};
use crate::{App, bridge::channel::im};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};
use time::OffsetDateTime;
use workshop_channel::DeliveryAction;
use workshop_core::{Channel, DeliveryKind, DeliveryOutcome, IngressEvent, IngressStatus};

pub(crate) const DEFAULT_DELAY_SECS: u64 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiveStatusMode {
    DelayedMicro,
    ReactionOnly,
    ImmediateMicro,
}

impl LiveStatusMode {
    pub(crate) fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "reaction_only" => Self::ReactionOnly,
            "immediate_micro" => Self::ImmediateMicro,
            _ => Self::DelayedMicro,
        }
    }

    pub(crate) fn environment() -> Self {
        Self::parse(&std::env::var("WORKSHOP_LIVE_STATUS_MODE").unwrap_or_default())
    }

    pub(crate) fn opens_card(self) -> bool {
        self != Self::ReactionOnly
    }
}

pub(crate) fn delay_secs() -> u64 {
    std::env::var("WORKSHOP_LIVE_STATUS_DELAY_SECS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_DELAY_SECS)
}

pub(crate) fn effective_delay(mode: LiveStatusMode, configured: u64) -> u64 {
    if mode == LiveStatusMode::ImmediateMicro {
        0
    } else {
        configured
    }
}

pub(crate) fn slot_key(event: &IngressEvent) -> String {
    if event.chat_type == "group" {
        event
            .root_id
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(|root| format!("{}:root:{root}", event.chat_id))
            .unwrap_or_else(|| event.chat_id.clone())
    } else {
        event.chat_id.clone()
    }
}

pub(crate) fn headless_micro_card(
    stage: &str,
    count: usize,
    now: OffsetDateTime,
) -> serde_json::Value {
    let clock = local_hm(now);
    let content = if count >= 2 {
        format!("<font color='grey'>⏳ {stage}（{count} 条消息） · {clock}</font>")
    } else {
        format!("<font color='grey'>⏳ {stage} · {clock}</font>")
    };
    text_card(&content)
}

pub(crate) fn text_card(content: &str) -> serde_json::Value {
    serde_json::json!({
        "schema": "2.0",
        "config": {"update_multi": true, "width_mode": "default"},
        "body": {"elements": [{"tag": "markdown", "content": content}]}
    })
}

fn locks() -> &'static Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>> {
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = OnceLock::new();
    LOCKS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn slot_lock(key: String) -> Arc<tokio::sync::Mutex<()>> {
    let mut locks = locks().lock().unwrap();
    locks
        .entry(key)
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

fn delivery_chat(data: &serde_json::Value) -> Option<&str> {
    data.get("chat_id").and_then(serde_json::Value::as_str)
}

async fn close_message_rows(app: &App, channel: &Channel, message_id: &str) {
    let db = app.db.lock().await;
    let _ = workshop_store::channel::live::close_live_statuses_by_message_id(
        &db, channel.id, message_id,
    );
}

async fn recall_message(
    app: &App,
    channel: &Channel,
    message_id: &str,
) -> crate::Api<workshop_core::DeliveryIntent> {
    im::deliver_kind(
        app,
        channel,
        format!("live:{message_id}:recall"),
        DeliveryAction::DeleteMessage {
            message_id: message_id.into(),
        },
        DeliveryKind::EphemeralStatus,
    )
    .await
}

async fn archive_message(app: &App, channel: &Channel, message_id: String) {
    let clock = local_hm(crate::Clock::now_utc());
    let card = text_card(&format!("<font color='grey'>✓ 已回复 · {clock}</font>"));
    let _ = im::deliver_kind(
        app,
        channel,
        format!("live:{message_id}:archive"),
        DeliveryAction::PatchCard { message_id, card },
        DeliveryKind::EphemeralStatus,
    )
    .await;
}

async fn formal_reply_exists(app: &App, channel: &Channel, event: &IngressEvent) -> bool {
    let db = app.db.lock().await;
    db.list_channel_deliveries_including_ephemeral(Some(channel.id))
        .unwrap_or_default()
        .into_iter()
        .any(|row| {
            row.delivery_kind == DeliveryKind::Message
                && row.status == workshop_core::DeliveryStatus::Applied
                && row.created_at >= event.created_at
                && delivery_chat(&row.data) == Some(event.chat_id.as_str())
        })
}

pub(crate) async fn open_live_delayed(
    app: &App,
    channel: &Channel,
    event: &IngressEvent,
    group_id: Option<workshop_core::GroupId>,
) {
    let delay = effective_delay(LiveStatusMode::environment(), delay_secs());
    if delay > 0 {
        tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
    }
    let Some(event) = ({
        let db = app.db.lock().await;
        db.get_ingress(event.id).ok().flatten()
    }) else {
        return;
    };
    if formal_reply_exists(app, channel, &event).await
        || !matches!(event.status, IngressStatus::Recorded | IngressStatus::Woke)
    {
        return;
    }
    let lock_key = format!("{}:{}", channel.id, slot_key(&event));
    let slot_mutex = slot_lock(lock_key);
    let guard = slot_mutex.lock().await;
    if channel.is_retired()
        || formal_reply_exists(app, channel, &event).await
        || !matches!(event.status, IngressStatus::Recorded | IngressStatus::Woke)
    {
        drop(guard);
        return;
    }
    let slot = slot_key(&event);
    let open = {
        let db = app.db.lock().await;
        workshop_store::channel::live::list_open_live_statuses_for_slot(&db, channel.id, &slot)
            .unwrap_or_default()
    };
    let now = crate::Clock::now_utc();
    if let Some(current) = open.first() {
        let count = {
            let db = app.db.lock().await;
            workshop_store::channel::live::save_live_status_with_slot(
                &db,
                event.id,
                channel.id,
                group_id,
                &event.chat_id,
                &slot,
                &current.message_id,
                &[initial_stage(now)],
                false,
            )
            .ok();
            workshop_store::channel::live::count_open_ingresses_for_message(
                &db,
                channel.id,
                &current.message_id,
            )
            .unwrap_or(open.len() + 1)
        };
        let card = headless_micro_card("正在一并处理", count, now);
        let _ = im::deliver_kind(
            app,
            channel,
            format!("live:{}:coalesce:{count}:{}", current.message_id, event.id),
            DeliveryAction::PatchCard {
                message_id: current.message_id.clone(),
                card,
            },
            DeliveryKind::EphemeralStatus,
        )
        .await;
        drop(guard);
        return;
    }
    let stage = initial_stage(now);
    let card = headless_micro_card("正在处理…", 1, now);
    let action = if event.chat_type == "p2p" {
        DeliveryAction::SendMessage {
            receive_id_type: "chat_id".into(),
            receive_id: event.chat_id.clone(),
            msg_type: "interactive".into(),
            content: card.to_string(),
        }
    } else {
        DeliveryAction::ReplyMessage {
            message_id: event.external_id.clone(),
            msg_type: "interactive".into(),
            content: card.to_string(),
            reply_in_thread: false,
        }
    };
    let Ok(intent) = im::deliver_kind(
        app,
        channel,
        format!("live:{}:open", event.id),
        action,
        DeliveryKind::EphemeralStatus,
    )
    .await
    else {
        drop(guard);
        return;
    };
    let Some(message_id) = intent
        .receipt
        .and_then(|receipt| receipt.external_message_id)
    else {
        drop(guard);
        return;
    };
    let db = app.db.lock().await;
    let _ = workshop_store::channel::live::save_live_status_with_slot(
        &db,
        event.id,
        channel.id,
        group_id,
        &event.chat_id,
        &slot,
        &message_id,
        &[stage],
        false,
    );
    drop(guard);
}

pub(crate) fn close_and_recall_chat_live<'a>(
    app: &'a App,
    channel: &'a Channel,
    chat_id: &'a str,
    exclude_message_id: Option<&'a str>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>> {
    Box::pin(async move {
        let rows = {
            let db = app.db.lock().await;
            workshop_store::channel::live::list_open_live_statuses_for_chat(
                &db, channel.id, chat_id,
            )
            .unwrap_or_default()
        };
        if !rows.is_empty() {
            super::withdraw_chat(app, channel, chat_id).await;
        }
        let mut message_ids = rows
            .into_iter()
            .map(|row| row.message_id)
            .collect::<Vec<_>>();
        message_ids.sort();
        message_ids.dedup();
        for message_id in message_ids {
            close_message_rows(app, channel, &message_id).await;
            if Some(message_id.as_str()) == exclude_message_id {
                continue;
            }
            let intent = recall_message(app, channel, &message_id).await;
            if !matches!(
                intent.as_ref().map(|value| &value.outcome),
                Ok(DeliveryOutcome::Applied { .. })
            ) {
                archive_message(app, channel, message_id).await;
            }
        }
    })
}

pub(crate) fn close_and_recall_ingress_live<'a>(
    app: &'a App,
    channel: &'a Channel,
    ingress_id: workshop_core::IngressId,
    exclude_message_id: Option<&'a str>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>> {
    Box::pin(async move {
        let chat = {
            let db = app.db.lock().await;
            workshop_store::channel::live::get_live_status(&db, ingress_id)
                .ok()
                .flatten()
                .map(|row| row.chat_id)
        };
        if let Some(chat) = chat {
            close_and_recall_chat_live(app, channel, &chat, exclude_message_id).await;
        }
    })
}
