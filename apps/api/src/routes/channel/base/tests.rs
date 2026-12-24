use super::outbound::transform_message;
use workshop_core::{
    Channel, ChannelId, ChannelKind, ChannelMode, ChannelStatus, DeliveryPolicy, FooterMode,
};

fn test_channel(kind: ChannelKind, footer_mode: FooterMode) -> Channel {
    let now = time::OffsetDateTime::now_utc();
    Channel {
        id: ChannelId::new(),
        name: "chan".into(),
        kind,
        mode: ChannelMode::IngressAndDelivery,
        status: ChannelStatus::Connected,
        delivery_policy: DeliveryPolicy::SecretaryOnly,
        preserve_periods: false,
        footer_mode,
        app_id: None,
        bot_open_id: None,
        admin_open_id: None,
        has_credentials: true,
        credential_hint: None,
        last_event_at: None,
        last_error: None,
        created_at: now,
        updated_at: now,
        retired_at: None,
        alert_agent_id: None,
    }
}

#[test]
fn feishu_markdown_upgrades_to_post() {
    let channel = test_channel(ChannelKind::Feishu, FooterMode::Off);
    let raw = serde_json::json!({"text": "Done: **ok** with [link](https://example.com)"});
    let (msg_type, content) =
        transform_message(&channel, "text".into(), raw.to_string(), None, true, false);
    assert_eq!(msg_type, "post");
    let parsed: serde_json::Value = serde_json::from_str(&content).expect("json");
    assert!(parsed.pointer("/zh_cn/content").is_some());
}

#[test]
fn raw_text_skips_post_upgrade() {
    let channel = test_channel(ChannelKind::Feishu, FooterMode::Off);
    let raw = serde_json::json!({"text": "**literal**"});
    let (msg_type, content) =
        transform_message(&channel, "text".into(), raw.to_string(), None, true, true);
    assert_eq!(msg_type, "text");
    let parsed: serde_json::Value = serde_json::from_str(&content).expect("json");
    assert_eq!(parsed["text"], "**literal**");
}

#[test]
fn plain_text_stays_text_on_feishu() {
    let channel = test_channel(ChannelKind::Feishu, FooterMode::Off);
    let raw = serde_json::json!({"text": "收到，马上处理"});
    let (msg_type, content) =
        transform_message(&channel, "text".into(), raw.to_string(), None, true, false);
    assert_eq!(msg_type, "text");
    let parsed: serde_json::Value = serde_json::from_str(&content).expect("json");
    assert_eq!(parsed["text"], "收到，马上处理");
}

#[test]
fn auto_footer_keeps_interactive_plain_with_footer() {
    let channel = test_channel(ChannelKind::Feishu, FooterMode::Auto);
    let raw = serde_json::json!({"text": "**done**"});
    let (msg_type, content) = transform_message(
        &channel,
        "text".into(),
        raw.to_string(),
        Some("agent · 2s"),
        true,
        false,
    );
    assert_eq!(msg_type, "interactive");
    let parsed: serde_json::Value = serde_json::from_str(&content).expect("json");
    assert!(parsed.pointer("/body/elements").is_some() || parsed.get("elements").is_some());
}
