use workshop_core::IngressEvent;

const THANKS: &[&str] = &[
    "谢谢",
    "谢谢啦",
    "谢谢你",
    "感谢",
    "非常感谢",
    "多谢",
    "辛苦了",
    "辛苦啦",
    "辛苦",
    "麻烦了",
    "thanks",
    "thank you",
    "thx",
    "ty",
    "tysm",
    "appreciate it",
];
const CLOSING: &[&str] = &[
    "收到",
    "好的",
    "好滴",
    "好哒",
    "好",
    "明白",
    "明白了",
    "了解了",
    "了解",
    "知道了",
    "懂了",
    "太好了",
    "赞",
    "棒",
    "没问题",
    "ok",
    "okay",
    "got it",
    "roger",
    "noted",
    "sgtm",
    "sounds good",
    "np",
    "no problem",
    "👌",
    "👍",
    "🙏",
    "✅",
];

pub fn pure_ack(
    event: &IngressEvent,
    recent_outbound: bool,
    pending_intake: bool,
) -> Option<&'static str> {
    if event
        .msg_type
        .as_deref()
        .is_some_and(|kind| !kind.eq_ignore_ascii_case("text"))
        || event.text.contains("http://")
        || event.text.contains("https://")
        || event.text.contains("```")
        || event.text.contains('?')
        || event.text.contains('？')
        || event
            .mentions
            .iter()
            .any(|mention| mention.open_id.is_some())
    {
        return None;
    }
    if recent_outbound
        && !pending_intake
        && event.text.trim().chars().count() == 1
        && "👌👍🙏✅".contains(event.text.trim())
    {
        return Some("closing");
    }
    let normalized: String = event
        .text
        .chars()
        .filter(|ch| !"~!！。.，,🙏👌👍🤝😊😄✅".contains(*ch))
        .collect::<String>();
    let normalized = normalized
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if normalized.chars().count() > 20 {
        return None;
    }
    if THANKS.contains(&normalized.as_str()) {
        return Some("thanks");
    }
    if recent_outbound && !pending_intake && CLOSING.contains(&normalized.as_str()) {
        return Some("closing");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use workshop_core::{ChannelId, IngressId};

    fn event(text: &str, msg_type: Option<&str>) -> IngressEvent {
        IngressEvent {
            id: IngressId::new(),
            channel_id: ChannelId::new(),
            external_id: "external".into(),
            chat_id: "chat".into(),
            chat_type: "group".into(),
            root_id: None,
            parent_id: None,
            anchor_key: "anchor".into(),
            sender_id: "sender".into(),
            sender_name: None,
            sender_type: "user".into(),
            mentions: Vec::new(),
            mentioned_bot: true,
            direct_bot_reply: false,
            text: text.into(),
            raw_event_type: "message".into(),
            msg_type: msg_type.map(String::from),
            raw_payload_json: None,
            risk_flags: Vec::new(),
            matched_route_ids: Vec::new(),
            posted_group_ids: Vec::new(),
            status: workshop_core::IngressStatus::Recorded,
            disposition_reason: None,
            matched_rule_id: None,
            ack_reaction_id: None,
            live_message_id: None,
            live_stages: Vec::new(),
            created_at: time::OffsetDateTime::now_utc(),
        }
    }

    #[test]
    fn classifies_rules_and_rejects_context() {
        assert_eq!(
            pure_ack(&event("谢谢！", None), false, true),
            Some("thanks")
        );
        assert_eq!(
            pure_ack(&event("thank you!", None), false, true),
            Some("thanks")
        );
        assert_eq!(
            pure_ack(&event("appreciate it", None), false, true),
            Some("thanks")
        );
        assert_eq!(
            pure_ack(&event("好的", Some("text")), true, false),
            Some("closing")
        );
        assert_eq!(
            pure_ack(&event("got it", None), true, false),
            Some("closing")
        );
        assert_eq!(
            pure_ack(&event("sounds good!", None), true, false),
            Some("closing")
        );
        assert_eq!(
            pure_ack(&event("no problem", None), true, false),
            Some("closing")
        );
        assert_eq!(pure_ack(&event("好的", None), true, true), None);
        assert_eq!(pure_ack(&event("ok", None), true, true), None);
        assert_eq!(pure_ack(&event("好的", None), false, false), None);
        assert_eq!(pure_ack(&event("收到？", None), true, false), None);
        assert_eq!(
            pure_ack(&event("https://example.com", None), true, false),
            None
        );
        assert_eq!(pure_ack(&event("👍", None), true, false), Some("closing"));
        assert_eq!(pure_ack(&event("好的", Some("image")), true, false), None);
        assert_eq!(pure_ack(&event("好的，顺便问下", None), true, false), None);
    }
}
