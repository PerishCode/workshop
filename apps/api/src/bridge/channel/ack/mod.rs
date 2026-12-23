pub(crate) mod resolve;

use crate::{App, bridge::channel::im};
use workshop_channel::DeliveryAction;
use workshop_core::{Channel, DeliveryKind, IngressEvent, LiveStageEntry};

pub async fn trigger(app: &App, channel: &Channel, event: &IngressEvent) {
    let action = DeliveryAction::AddReaction {
        message_id: event.external_id.clone(),
        emoji_type: "OnIt".into(),
    };
    let intent = match im::deliver(app, channel, format!("ack:{}", event.id), action).await {
        Ok(intent) => intent,
        Err(err) => {
            crate::bridge::log::log_line("channel", &format!("ack reaction failed: {err:?}"));
            return;
        }
    };
    let Some(reaction) = intent
        .receipt
        .and_then(|receipt| receipt.external_message_id)
    else {
        return;
    };
    let db = app.db.lock().await;
    let _ = db.save_ack_reaction(
        channel.id,
        &event.external_id,
        &reaction,
        &event.chat_id,
        &event.id.to_string(),
    );
}

pub async fn withdraw(app: &App, channel: &Channel, message_id: &str) {
    let reaction = {
        let db = app.db.lock().await;
        db.unwithdrawn_ack(channel.id, message_id).ok().flatten()
    };
    let Some(reaction_id) = reaction else {
        return;
    };
    let action = DeliveryAction::DeleteReaction {
        message_id: message_id.into(),
        reaction_id: reaction_id.clone(),
    };
    if im::deliver(app, channel, format!("withdraw:{reaction_id}"), action)
        .await
        .is_ok()
    {
        let db = app.db.lock().await;
        let _ = db.withdraw_ack_reaction(channel.id, message_id);
    }
}
pub async fn withdraw_chat(app: &App, channel: &Channel, chat: &str) {
    let reactions = {
        let db = app.db.lock().await;
        db.unwithdrawn_acks_by_chat(channel.id, chat)
            .ok()
            .unwrap_or_default()
    };
    for (message_id, reaction_id) in reactions {
        let action = DeliveryAction::DeleteReaction {
            message_id,
            reaction_id: reaction_id.clone(),
        };
        if im::deliver(app, channel, format!("withdraw:{reaction_id}"), action)
            .await
            .is_ok()
        {
            let db = app.db.lock().await;
            let _ = db.withdraw_ack_by_id(channel.id, &reaction_id);
        }
    }
}

fn status_card(current: &str, stages: &[LiveStageEntry]) -> serde_json::Value {
    let stages = stages
        .iter()
        .map(|stage| serde_json::json!({"label":stage.label,"state":stage.state,"at":stage.at,"detail":stage.detail}))
        .collect::<Vec<_>>();
    workshop_channel::render_card_template("status", &serde_json::json!({
        "title": "Live status",
        "stage": current,
        "stages": stages
    })).unwrap_or_else(|_| serde_json::json!({"schema":"2.0","config":{"update_multi":true,"width_mode":"default"},"body":{"elements":[]}}))
}

fn initial_stage() -> LiveStageEntry {
    LiveStageEntry {
        label: "Received · Routing".into(),
        state: "active".into(),
        at: crate::Clock::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
        detail: None,
    }
}

pub async fn open_live(
    app: &App,
    channel: &Channel,
    event: &IngressEvent,
    group_id: Option<workshop_core::GroupId>,
) {
    let action = if event.chat_type == "p2p" {
        DeliveryAction::SendMessage {
            receive_id_type: "chat_id".into(),
            receive_id: event.chat_id.clone(),
            msg_type: "interactive".into(),
            content: status_card("Received · Routing", &[initial_stage()]).to_string(),
        }
    } else {
        DeliveryAction::ReplyMessage {
            message_id: event.external_id.clone(),
            msg_type: "interactive".into(),
            content: status_card("Received · Routing", &[initial_stage()]).to_string(),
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
        return;
    };
    let Some(message_id) = intent
        .receipt
        .and_then(|receipt| receipt.external_message_id)
    else {
        return;
    };
    let stage = LiveStageEntry {
        label: "Received · Routing".into(),
        state: "active".into(),
        at: crate::Clock::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
        detail: None,
    };
    let db = app.db.lock().await;
    let _ = workshop_store::channel::live::save_live_status(
        &db,
        event.id,
        channel.id,
        group_id,
        &event.chat_id,
        &message_id,
        &[stage],
        false,
    );
}

pub async fn advance_live(
    app: &App,
    ingress_id: workshop_core::IngressId,
    label: &str,
    detail: Option<&str>,
) -> Option<workshop_core::DeliveryIntent> {
    let channel = {
        let db = app.db.lock().await;
        let status = workshop_store::channel::live::get_live_status(&db, ingress_id)
            .ok()
            .flatten()?;
        if status.closed
            || status
                .stages
                .last()
                .is_some_and(|stage| stage.state == "done")
        {
            return None;
        }
        let channel = db.get_channel(status.channel_id).ok().flatten()?;
        channel
    };
    let db = app.db.lock().await;
    let next =
        workshop_store::channel::live::append_live_stage(&db, ingress_id, label, detail, "active")
            .ok()
            .flatten()?;
    drop(db);
    let action = DeliveryAction::PatchCard {
        message_id: next.message_id.clone(),
        card: status_card(label, &next.stages),
    };
    im::deliver_kind(
        app,
        &channel,
        format!("live:{}:{}", ingress_id, next.stages.len()),
        action,
        DeliveryKind::EphemeralStatus,
    )
    .await
    .ok()
}
