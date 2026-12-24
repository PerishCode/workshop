use super::*;
use time::{Duration, OffsetDateTime};
use workshop_core::{
    ChatFilter, FeedMode, GroupId, IngressId, IngressMention, IngressStatus, RouteId,
};

fn event(channel_id: ChannelId, chat_id: &str) -> IngressEvent {
    IngressEvent {
        id: IngressId::new(),
        channel_id,
        external_id: "external".into(),
        chat_id: chat_id.into(),
        chat_type: "group".into(),
        parent_id: None,
        root_id: None,
        anchor_key: "root".into(),
        sender_id: "sender".into(),
        sender_name: None,
        sender_type: "user".into(),
        mentions: vec![IngressMention {
            key: "mention".into(),
            name: "Bot".into(),
            open_id: None,
        }],
        direct_bot_reply: false,
        mentioned_bot: true,
        text: "hello".into(),
        raw_event_type: "message".into(),
        msg_type: None,
        raw_payload_json: None,
        risk_flags: Vec::new(),
        matched_route_ids: Vec::new(),
        posted_group_ids: Vec::new(),
        status: IngressStatus::Recorded,
        disposition_reason: None,
        matched_rule_id: None,
        ack_reaction_id: None,
        live_message_id: None,
        live_stages: Vec::new(),
        created_at: OffsetDateTime::UNIX_EPOCH,
    }
}

fn route(channel_id: ChannelId) -> ChannelRoute {
    ChannelRoute {
        id: RouteId::new(),
        channel_id,
        chat_filter: ChatFilter::Any,
        chat_ids: Vec::new(),
        sender_ids: Vec::new(),
        require_mention: false,
        target_group_id: GroupId::new(),
        feed_mode: FeedMode::PostAndWake,
        ack_onit: false,
        live_status: false,
        allow_wake: true,
        target_agent_id: None,
        burst_window_ms: None,
        context_limit: None,
        signal_patterns: Vec::new(),
        signal_cooldown_secs: None,
        enabled: true,
        created_at: OffsetDateTime::UNIX_EPOCH,
        updated_at: OffsetDateTime::UNIX_EPOCH,
    }
}

fn quota(pct: f64) -> QuotaMinimum {
    QuotaMinimum {
        remaining_pct: pct,
        pool: None,
    }
}

#[test]
fn quota_degrade_uses_default_and_cooldown() {
    let now = OffsetDateTime::UNIX_EPOCH;
    let channel_id = ChannelId::new();
    let config = BreakerConfig::default_for(channel_id, now);
    let routes = [route(channel_id)];
    let mut engine = AdmissionEngine::new();
    let first = engine.evaluate_with_quota(
        &event(channel_id, "chat"),
        &[],
        &routes,
        &config,
        Some(quota(5.0)),
        now,
    );
    let second = engine.evaluate_with_quota(
        &event(channel_id, "chat"),
        &[],
        &routes,
        &config,
        Some(quota(5.0)),
        now + Duration::seconds(1),
    );
    assert!(matches!(
        first,
        AdmissionDecision::QuotaShed {
            reply: Some(ref reply),
            suppressed: false,
            ..
        } if reply == "当前模型配额已触发保护阈值，本条消息暂未进入处理队列，请稍后重试。"
    ));
    assert!(matches!(
        second,
        AdmissionDecision::QuotaShed {
            reply: None,
            suppressed: true,
            ..
        }
    ));
}

#[test]
fn circuit_degrade_uses_default_notice() {
    let now = OffsetDateTime::UNIX_EPOCH;
    let channel_id = ChannelId::new();
    let mut config = BreakerConfig::default_for(channel_id, now);
    config.per_sender_limit = 1;
    let routes = [route(channel_id)];
    let mut engine = AdmissionEngine::new();
    engine.evaluate_with_quota(
        &event(channel_id, "chat"),
        &[],
        &routes,
        &config,
        Some(quota(90.0)),
        now,
    );
    let decision = engine.evaluate_with_quota(
        &event(channel_id, "chat"),
        &[],
        &routes,
        &config,
        Some(quota(90.0)),
        now + Duration::seconds(1),
    );
    assert!(matches!(
        decision,
        AdmissionDecision::CircuitBlocked {
            reply: Some(ref reply),
            suppressed: false,
            ..
        } if reply == "当前通道触发流控保护，本条消息暂未进入处理队列，请稍后再试。"
    ));
}

#[test]
fn degrade_reply_override_and_silent_mode() {
    let now = OffsetDateTime::UNIX_EPOCH;
    let channel_id = ChannelId::new();
    let routes = [route(channel_id)];
    let mut config = BreakerConfig::default_for(channel_id, now);
    config.degrade_reply = Some("custom".into());
    let mut engine = AdmissionEngine::new();
    let custom = engine.evaluate_with_quota(
        &event(channel_id, "custom"),
        &[],
        &routes,
        &config,
        Some(quota(5.0)),
        now,
    );
    assert!(matches!(
        custom,
        AdmissionDecision::QuotaShed {
            reply: Some(ref reply),
            suppressed: false,
            ..
        } if reply == "custom"
    ));

    config.silent_degrade = true;
    let silent = engine.evaluate_with_quota(
        &event(channel_id, "silent"),
        &[],
        &routes,
        &config,
        Some(quota(5.0)),
        now,
    );
    assert!(matches!(
        silent,
        AdmissionDecision::QuotaShed {
            reply: None,
            suppressed: false,
            ..
        }
    ));
}
