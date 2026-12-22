use crate::{App, bridge::channel::im};
use workshop_channel::DeliveryAction;
use workshop_core::{Channel, IngressEvent};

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
