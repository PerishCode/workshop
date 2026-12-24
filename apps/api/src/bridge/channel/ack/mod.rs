pub(crate) mod callback;
pub(crate) mod filter;
pub(crate) mod intake;
pub(crate) mod live;
#[cfg(test)]
mod livetests;
pub(crate) mod resolve;
pub(crate) mod throttle;
pub(crate) mod watchdog;
#[cfg(test)]
mod watchtests;

use crate::{App, bridge::channel::im};
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};
use workshop_channel::DeliveryAction;
use workshop_core::{Channel, DeliveryKind, IngressEvent, LiveStageEntry};

pub(crate) const LIVE_TITLE: &str = "处理进度";
pub(crate) const STAGE_RECEIVED: &str = "已收到，正在读取上下文";
pub(crate) const STAGE_REVIEWING: &str = "正在核实问题与关联信息";
pub(crate) const STAGE_DISPATCHED: &str = "已转交专项组深入排查";
pub(crate) const STAGE_AWAITING_CONFIRM: &str = "内部核查已完成，正在等待确认";
pub(crate) const STAGE_DONE_PENDING_REPLY: &str = "内部核查已完成，正在整理回复";

fn parse_tz_offset(raw: &str) -> Option<UtcOffset> {
    let trimmed = raw.trim().trim_start_matches(':');
    if trimmed.is_empty() {
        return None;
    }
    match trimmed {
        "UTC" | "GMT" | "Z" | "Etc/UTC" | "Etc/GMT" => return Some(UtcOffset::UTC),
        "Asia/Shanghai" | "Asia/Chongqing" | "Asia/Harbin" | "Asia/Urumqi" | "Asia/Hong_Kong"
        | "Asia/Taipei" | "Asia/Singapore" | "Asia/Macau" | "PRC" | "CST" => {
            return UtcOffset::from_hms(8, 0, 0).ok();
        }
        "Asia/Tokyo" | "Asia/Seoul" | "JST" | "KST" => {
            return UtcOffset::from_hms(9, 0, 0).ok();
        }
        _ => {}
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 3 && (bytes[0] == b'+' || bytes[0] == b'-') {
        let sign: i8 = if bytes[0] == b'-' { -1 } else { 1 };
        let rest = &trimmed[1..];
        let (h, m) = match rest.split_once(':') {
            Some((h, m)) => (h.parse::<i8>().ok()?, m.parse::<i8>().ok()?),
            None if rest.len() == 4 => {
                (rest[..2].parse::<i8>().ok()?, rest[2..].parse::<i8>().ok()?)
            }
            None if rest.len() <= 2 => (rest.parse::<i8>().ok()?, 0),
            None => return None,
        };
        return UtcOffset::from_hms(sign * h, sign * m, 0).ok();
    }
    None
}

pub(crate) fn local_offset() -> UtcOffset {
    std::env::var("TZ")
        .ok()
        .as_deref()
        .and_then(parse_tz_offset)
        .unwrap_or_else(|| UtcOffset::from_hms(8, 0, 0).unwrap_or(UtcOffset::UTC))
}

pub(crate) fn local_hm(ts: OffsetDateTime) -> String {
    let local = ts.to_offset(local_offset());
    format!("{:02}:{:02}", local.hour(), local.minute())
}

fn format_stage_at(raw: &str) -> String {
    OffsetDateTime::parse(raw, &Rfc3339)
        .map(local_hm)
        .unwrap_or_else(|_| raw.to_string())
}

pub(crate) fn status_card_with_meta(
    current: &str,
    stages: &[LiveStageEntry],
    subtitle: Option<&str>,
    eta: Option<&str>,
    updated_at: OffsetDateTime,
) -> serde_json::Value {
    let items = stages
        .iter()
        .map(|stage| {
            serde_json::json!({
                "label": stage.label,
                "state": stage.state,
                "at": format_stage_at(&stage.at),
                "detail": stage.detail,
            })
        })
        .collect::<Vec<_>>();
    let mut payload = serde_json::json!({
        "title": LIVE_TITLE,
        "heading": "当前进度",
        "stage": current,
        "updated_at": local_hm(updated_at),
        "stages": items,
    });
    if let Some(sub) = subtitle.map(str::trim).filter(|v| !v.is_empty()) {
        payload["subtitle"] = serde_json::json!(sub);
    }
    if let Some(eta) = eta.map(str::trim).filter(|v| !v.is_empty()) {
        payload["eta"] = serde_json::json!(eta);
    }
    workshop_channel::render_card_template("status", &payload).unwrap_or_else(|_| {
        serde_json::json!({
            "schema": "2.0",
            "config": {"update_multi": true, "width_mode": "default"},
            "body": {"elements": []}
        })
    })
}

pub async fn trigger(app: &App, channel: &Channel, event: &IngressEvent) {
    let action = DeliveryAction::AddReaction {
        message_id: event.external_id.clone(),
        emoji_type: "OnIt".into(),
    };
    let intent = match im::deliver_kind(
        app,
        channel,
        format!("ack:{}", event.id),
        action,
        DeliveryKind::EphemeralStatus,
    )
    .await
    {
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
    if im::deliver_kind(
        app,
        channel,
        format!("withdraw:{reaction_id}"),
        action,
        DeliveryKind::EphemeralStatus,
    )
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
        if im::deliver_kind(
            app,
            channel,
            format!("withdraw:{reaction_id}"),
            action,
            DeliveryKind::EphemeralStatus,
        )
        .await
        .is_ok()
        {
            let db = app.db.lock().await;
            let _ = db.withdraw_ack_by_id(channel.id, &reaction_id);
        }
    }
}

pub(crate) fn initial_stage(now: OffsetDateTime) -> LiveStageEntry {
    LiveStageEntry {
        label: STAGE_RECEIVED.into(),
        state: "active".into(),
        at: now.format(&Rfc3339).unwrap_or_default(),
        detail: None,
        eta: None,
    }
}

pub(crate) fn spawn_post_admit(
    app: &App,
    channel: &Channel,
    event: &IngressEvent,
    routes: &[workshop_core::ChannelRoute],
) {
    if event.direct_bot_reply || event.posted_group_ids.is_empty() {
        return;
    }
    if filter::should_ack_onit(channel, routes) {
        let owned = app.clone();
        let channel_copy = channel.clone();
        let event_copy = event.clone();
        tokio::spawn(async move {
            trigger(&owned, &channel_copy, &event_copy).await;
        });
    }
    let live_group = routes
        .iter()
        .find(|route| {
            route.allow_wake
                && route.feed_mode == workshop_core::FeedMode::PostAndWake
                && route.live_status
                && event.posted_group_ids.contains(&route.target_group_id)
        })
        .map(|route| route.target_group_id);
    if channel.allows_ack_onit()
        && let Some(group_id) = live_group
    {
        let owned = app.clone();
        let channel_copy = channel.clone();
        let event_copy = event.clone();
        let mode = live::LiveStatusMode::environment();
        if mode.opens_card() {
            tokio::spawn(async move {
                live::open_live_delayed(&owned, &channel_copy, &event_copy, Some(group_id)).await;
            });
        }
    }
}

pub async fn open_live(
    app: &App,
    channel: &Channel,
    event: &IngressEvent,
    group_id: Option<workshop_core::GroupId>,
) {
    let now = crate::Clock::now_utc();
    let stage = initial_stage(now);
    let card = status_card_with_meta(
        STAGE_RECEIVED,
        std::slice::from_ref(&stage),
        None,
        None,
        now,
    );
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
        return;
    };
    let Some(message_id) = intent
        .receipt
        .and_then(|receipt| receipt.external_message_id)
    else {
        return;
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
    advance_live_with_meta(app, ingress_id, label, detail, None).await
}

pub async fn advance_live_with_meta(
    app: &App,
    ingress_id: workshop_core::IngressId,
    label: &str,
    detail: Option<&str>,
    eta: Option<&str>,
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
        db.get_channel(status.channel_id).ok().flatten()?
    };
    let db = app.db.lock().await;
    let next = workshop_store::channel::live::append_live_stage_with_eta(
        &db, ingress_id, label, detail, eta, "active",
    )
    .ok()
    .flatten()?;
    drop(db);
    let now = crate::Clock::now_utc();
    let card = status_card_with_meta(label, &next.stages, None, eta, now);
    let key = match eta.map(str::trim).filter(|v| !v.is_empty()) {
        Some(value) => {
            let tag = hex::encode(value.as_bytes());
            let short = &tag[..tag.len().min(12)];
            format!("live:{ingress_id}:{}:eta:{short}", next.stages.len())
        }
        None => format!("live:{ingress_id}:{}", next.stages.len()),
    };
    let action = DeliveryAction::PatchCard {
        message_id: next.message_id.clone(),
        card,
    };
    im::deliver_kind(app, &channel, key, action, DeliveryKind::EphemeralStatus)
        .await
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_hm_respects_offset_format() {
        let ts = OffsetDateTime::parse("2026-01-01T02:15:00Z", &Rfc3339).unwrap();
        assert_eq!(parse_tz_offset("UTC"), Some(UtcOffset::UTC));
        assert_eq!(
            parse_tz_offset("+08:00"),
            Some(UtcOffset::from_hms(8, 0, 0).unwrap())
        );
        assert_eq!(
            parse_tz_offset("-05:30"),
            Some(UtcOffset::from_hms(-5, -30, 0).unwrap())
        );
        let shifted = ts.to_offset(UtcOffset::from_hms(8, 0, 0).unwrap());
        assert_eq!(
            format!("{:02}:{:02}", shifted.hour(), shifted.minute()),
            "10:15"
        );
    }

    #[test]
    fn status_card_renders_chinese_copy_and_eta() {
        let ts = OffsetDateTime::parse("2026-01-01T02:15:00Z", &Rfc3339).unwrap();
        let stage = initial_stage(ts);
        let card = status_card_with_meta(
            STAGE_RECEIVED,
            &[stage],
            Some("正在定位异常"),
            Some("2~3 分钟"),
            ts,
        );
        let rendered = card.to_string();
        assert!(rendered.contains("处理进度"));
        assert!(rendered.contains("当前进度"));
        assert!(rendered.contains(STAGE_RECEIVED));
        assert!(rendered.contains("预计耗时：2~3 分钟"));
        assert!(rendered.contains("更新"));
        assert!(rendered.contains("正在定位异常"));
    }

    #[tokio::test]
    async fn ack_and_withdraw_persist_ephemeral_delivery_kind() {
        let dir = tempfile::tempdir().unwrap();
        let db = workshop_store::Store::open(dir.path().join("workshop.db")).unwrap();
        let now = OffsetDateTime::now_utc();
        let at = now.format(&Rfc3339).unwrap();
        let cid = workshop_core::ChannelId::new();
        let iid = workshop_core::IngressId::new();
        let ch: Channel = serde_json::from_value(serde_json::json!({
            "id": cid, "name": "ack-test", "kind": workshop_core::ChannelKind::Feishu,
            "mode": workshop_core::ChannelMode::IngressAndDelivery,
            "status": workshop_core::ChannelStatus::Connected,
            "delivery_policy": workshop_core::DeliveryPolicy::SecretaryOnly,
            "footer_mode": workshop_core::FooterMode::CardOnly,
            "app_id": null, "bot_open_id": null, "admin_open_id": null,
            "has_credentials": false, "credential_hint": null,
            "last_event_at": null, "last_error": null, "created_at": at, "updated_at": at,
        }))
        .unwrap();
        let ev: IngressEvent = serde_json::from_value(serde_json::json!({
            "id": iid, "channel_id": cid, "external_id": "om_ack_1", "chat_id": "oc_ack_1",
            "chat_type": "group", "root_id": null, "parent_id": null, "anchor_key": "oc_ack_1:r",
            "sender_id": "u1", "sender_name": "Tester", "sender_type": "user", "mentions": [],
            "mentioned_bot": true, "direct_bot_reply": false, "text": "hi",
            "raw_event_type": "im.message.receive_v1", "msg_type": "text",
            "matched_route_ids": [], "posted_group_ids": [],
            "status": workshop_core::IngressStatus::Woke, "created_at": at,
        }))
        .unwrap();
        db.save_channel(&ch).unwrap();
        db.save_ack_reaction(cid, "om_w_1", "rx_1", "oc_w_1", "ing_1")
            .unwrap();
        db.save_ack_reaction(cid, "om_w_2", "rx_2", "oc_w_2", "ing_2")
            .unwrap();
        let mut cfg = crate::config::Config {
            runtime: None,
            dir: dir.path().to_path_buf(),
            bind: "127.0.0.1:0".parse().unwrap(),
            host: "localhost".into(),
            web: None,
            inbox_timeout: std::time::Duration::from_secs(60),
        };
        let bridge = crate::bridge::Runtime::new(&mut cfg);
        let upgrade = crate::upgrade::Upgrade::new(&cfg);
        let quota = std::sync::Arc::new(crate::routes::dashboard::quota::QuotaCache::new(false));
        let app: App = std::sync::Arc::new(crate::Context {
            db: tokio::sync::Mutex::new(db),
            bus: tokio::sync::broadcast::channel(16).0,
            operations: Default::default(),
            prompts: Default::default(),
            inbox: Default::default(),
            bridge,
            browser: Default::default(),
            gui: Default::default(),
            upgrade,
            quota,
            read_limit: Default::default(),
            config: cfg,
        });
        trigger(&app, &ch, &ev).await;
        withdraw(&app, &ch, "om_w_1").await;
        withdraw_chat(&app, &ch, "oc_w_2").await;
        let db = app.db.lock().await;
        for key in [
            format!("ack:{iid}"),
            "withdraw:rx_1".into(),
            "withdraw:rx_2".into(),
        ] {
            let row = db.get_channel_delivery_by_key(cid, &key).unwrap().unwrap();
            assert_eq!(row.delivery_kind, DeliveryKind::EphemeralStatus, "{key}");
            assert_eq!(
                row.data.get("delivery_kind").and_then(|v| v.as_str()),
                Some("ephemeral_status"),
                "{key}"
            );
        }
    }
}
