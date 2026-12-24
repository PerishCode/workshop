use crate::{auth::Mode, *};
use workshop_channel::DeliveryAction;

pub(crate) fn prepare_outbound(
    channel: &Channel,
    action: DeliveryAction,
    actor: Option<(String, String)>,
    elapsed_secs: Option<u64>,
    footer_override: Option<&str>,
    raw_text: bool,
    preserve_periods: Option<bool>,
) -> DeliveryAction {
    let keep = preserve_periods.unwrap_or(channel.preserve_periods);
    let automatic = channel.footer_mode != FooterMode::Off;
    let auto_footer = automatic
        .then(|| {
            workshop_channel::build_auto_footer(
                actor.as_ref().map(|v| v.0.as_str()),
                actor.as_ref().map(|v| v.1.as_str()),
                elapsed_secs,
            )
        })
        .flatten();
    let footer = footer_override
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(String::from)
        .or(auto_footer);
    match action {
        DeliveryAction::SendMessage {
            receive_id_type,
            receive_id,
            msg_type,
            content,
        } => {
            let (msg_type, content) = transform_message(
                channel,
                msg_type,
                content,
                footer.as_deref(),
                keep,
                raw_text,
            );
            DeliveryAction::SendMessage {
                receive_id_type,
                receive_id,
                msg_type,
                content,
            }
        }
        DeliveryAction::ReplyMessage {
            message_id,
            msg_type,
            content,
            reply_in_thread,
        } => {
            let (msg_type, content) = transform_message(
                channel,
                msg_type,
                content,
                footer.as_deref(),
                keep,
                raw_text,
            );
            DeliveryAction::ReplyMessage {
                message_id,
                msg_type,
                content,
                reply_in_thread,
            }
        }
        DeliveryAction::PatchCard {
            message_id,
            mut card,
        } => {
            if !keep {
                workshop_channel::sanitize_card_markdown(&mut card);
            }
            if let Some(value) = footer {
                workshop_channel::append_card_footer(&mut card, &value);
            }
            DeliveryAction::PatchCard { message_id, card }
        }
        value => value,
    }
}

pub(crate) fn resolve_footer_meta(
    mode: &Mode,
    db: &Store,
    fallback_agent: Option<AgentId>,
    ingress: Option<IngressId>,
) -> (Option<(String, String)>, Option<u64>) {
    let id = mode
        .lease(db)
        .ok()
        .flatten()
        .map(|v| v.agent_id)
        .or(fallback_agent);
    let actor = id.and_then(|id| db.get_agent(id).ok().flatten().map(|v| (v.name, v.model)));
    let elapsed = ingress
        .and_then(|id| db.get_ingress(id).ok().flatten())
        .map(|event| (Clock::now_utc() - event.created_at).whole_seconds().max(0) as u64);
    (actor, elapsed)
}

pub(super) fn transform_message(
    channel: &Channel,
    msg_type: String,
    content: String,
    footer: Option<&str>,
    keep: bool,
    raw: bool,
) -> (String, String) {
    if msg_type != "text" && msg_type != "interactive" {
        return (msg_type, content);
    }
    if msg_type == "text" {
        let mut text = serde_json::from_str::<serde_json::Value>(&content)
            .ok()
            .and_then(|v| v["text"].as_str().map(String::from))
            .unwrap_or(content);
        if !keep {
            text = workshop_channel::strip_trailing_cjk_periods(&text);
        }
        if channel.footer_mode == FooterMode::Auto && !raw && footer.is_some() {
            let value = footer.unwrap();
            return (
                "interactive".into(),
                workshop_channel::plain_with_footer(&text, Some(value)).to_string(),
            );
        }
        if !raw
            && channel.kind == ChannelKind::Feishu
            && let Some(post) = workshop_channel::text_to_feishu_post_if_markdown(&text)
        {
            return ("post".into(), post.to_string());
        }
        return ("text".into(), serde_json::json!({"text":text}).to_string());
    }
    let mut card = serde_json::from_str(&content).unwrap_or_else(|_| serde_json::json!({}));
    if !keep {
        workshop_channel::sanitize_card_markdown(&mut card);
    }
    if let Some(value) = footer {
        workshop_channel::append_card_footer(&mut card, value);
    }
    ("interactive".into(), card.to_string())
}
