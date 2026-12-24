use super::{AlertCandidate, DEFAULT_COOLDOWN_SECS, fire_at, resolve_by_fingerprint};
use crate::App;
use serde_json::json;
use time::{Duration, OffsetDateTime};
use workshop_core::{
    AlertKind, AlertSeverity, Channel, ChannelDelivery, ChannelId, DeliveryKind, DeliveryStatus,
    IngressEvent, IngressStatus, InteractionStatus,
};
use workshop_store::Store;

const DEFAULT_INGRESS_SLA_SECS: u64 = 300;
const LOOKBACK_HOURS: i64 = 24;

fn sla_secs() -> u64 {
    std::env::var("WORKSHOP_ALERT_INGRESS_SLA_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_INGRESS_SLA_SECS)
}

fn is_skipped_reason(reason: Option<&str>) -> bool {
    let Some(raw) = reason else {
        return false;
    };
    let lower = raw.to_ascii_lowercase();
    lower.contains("muted") || lower.contains("silent") || lower.contains("archived")
}

fn is_replied(event: &IngressEvent, deliveries: &[ChannelDelivery]) -> bool {
    let iid = event.id.to_string();
    deliveries.iter().any(|d| {
        if matches!(
            d.status,
            DeliveryStatus::FailedTerminal | DeliveryStatus::Cancelled
        ) {
            return false;
        }
        let linked = d.data.get("ingress_id").and_then(|v| v.as_str()) == Some(iid.as_str())
            || d.data.get("source_ingress_id").and_then(|v| v.as_str()) == Some(iid.as_str());
        if linked {
            return true;
        }
        d.data.get("chat_id").and_then(|v| v.as_str()) == Some(event.chat_id.as_str())
            && d.created_at > event.created_at
    })
}

fn has_active_target_group(db: &Store, event: &IngressEvent) -> bool {
    event.posted_group_ids.iter().any(|gid| {
        db.get_group(*gid)
            .ok()
            .flatten()
            .is_some_and(|g| !g.is_retired())
    })
}

fn has_pending_interaction(db: &Store, event: &IngressEvent) -> bool {
    let mut groups = event.posted_group_ids.clone();
    for d in db.list_dispatches_for_ingress(event.id).unwrap_or_default() {
        if !groups.contains(&d.target_group_id) {
            groups.push(d.target_group_id);
        }
    }
    groups.into_iter().any(|gid| {
        !db.list_interactions(Some(InteractionStatus::Pending), None, Some(gid), 50)
            .unwrap_or_default()
            .is_empty()
    })
}

fn collect_channel(
    db: &Store,
    channel: &Channel,
    now: OffsetDateTime,
    sla: u64,
    high: u64,
) -> Vec<AlertCandidate> {
    let cutoff = now - Duration::hours(LOOKBACK_HOURS);
    let events = db
        .list_ingress(Some(channel.id), None, 200)
        .unwrap_or_default();
    let deliveries = db
        .list_channel_deliveries(Some(channel.id))
        .unwrap_or_default();
    let mut out = Vec::new();
    for ev in events {
        if ev.created_at < cutoff || ev.status != IngressStatus::Woke {
            continue;
        }
        if is_skipped_reason(ev.disposition_reason.as_deref())
            || !has_active_target_group(db, &ev)
            || has_pending_interaction(db, &ev)
        {
            continue;
        }
        let fp = format!("channel_ingress_unreplied:{}:{}", channel.id, ev.id);
        if is_replied(&ev, &deliveries) {
            resolve_by_fingerprint(db, &fp, now, "outbound_delivery");
            continue;
        }
        if db.has_resolved_by_fingerprint(&fp).unwrap_or(false) {
            continue;
        }
        let stalled_fp = format!("channel_live_status_stalled:{}:{}", channel.id, ev.id);
        if db
            .get_firing_by_fingerprint(&stalled_fp)
            .ok()
            .flatten()
            .is_some()
        {
            continue;
        }
        let age = (now - ev.created_at).whole_seconds();
        if age < sla as i64 {
            continue;
        }
        let severity = if age >= high as i64 {
            AlertSeverity::High
        } else {
            AlertSeverity::Warn
        };
        out.push(AlertCandidate {
            kind: AlertKind::ChannelIngressUnreplied,
            severity,
            fingerprint: fp,
            cooldown_secs: DEFAULT_COOLDOWN_SECS,
            source_group_id: ev.posted_group_ids.first().copied(),
            source_agent_id: None,
            subject_id: Some(ev.id.to_string()),
            preferred_agent_id: channel.alert_agent_id,
            summary: format!(
                "Ingress {} on {} unreplied for {age}s (>= {sla}s)",
                ev.id, channel.name
            ),
            suggested_action: "Verify target group progress and send a reply or status update."
                .into(),
            evidence_json: json!({
                "channel_id": channel.id,
                "channel_name": channel.name,
                "ingress_id": ev.id,
                "chat_id": ev.chat_id,
                "age_secs": age,
                "sla_secs": sla,
            }),
        });
    }
    out
}

pub(crate) async fn sweep_unreplied_ingress(app: &App, now: OffsetDateTime) {
    let sla = sla_secs();
    let high = sla.saturating_mul(3).max(900);
    let candidates = {
        let db = app.db.lock().await;
        let mut items = Vec::new();
        for ch in db.list_channels().unwrap_or_default() {
            if ch.is_retired() {
                continue;
            }
            items.extend(collect_channel(&db, &ch, now, sla, high));
        }
        items
    };
    for candidate in candidates {
        let _ = fire_at(app, candidate, now).await;
    }
}

pub(crate) fn on_delivery_updated(db: &Store, cid: ChannelId, row: &ChannelDelivery) {
    if row.delivery_kind != DeliveryKind::Message || row.status != DeliveryStatus::Applied {
        return;
    }
    let chat = row.data.get("chat_id").and_then(|v| v.as_str());
    let ing = row
        .data
        .get("ingress_id")
        .or_else(|| row.data.get("source_ingress_id"))
        .and_then(|v| v.as_str());
    on_outbound_delivery(db, cid, chat, ing, row.updated_at);
}

pub(crate) fn on_outbound_delivery(
    db: &Store,
    channel_id: ChannelId,
    chat_id: Option<&str>,
    ingress_id: Option<&str>,
    now: OffsetDateTime,
) {
    if let Some(iid) = ingress_id {
        let fp = format!("channel_ingress_unreplied:{channel_id}:{iid}");
        resolve_by_fingerprint(db, &fp, now, "outbound_delivery");
    }
    let Some(chat) = chat_id else {
        return;
    };
    let prefix = format!("channel_ingress_unreplied:{channel_id}:");
    for alert in db.list_firing_alerts_by_prefix(&prefix).unwrap_or_default() {
        if alert.evidence_json.get("chat_id").and_then(|v| v.as_str()) == Some(chat) {
            resolve_by_fingerprint(db, &alert.fingerprint, now, "outbound_delivery");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::alert::tests::{j, make_agent, rfc, secs, world};
    use workshop_core::{
        ChannelKind, ChannelMode, ChannelStatus, DeliveryPolicy, FooterMode, IngressId,
        LiveStageEntry,
    };
    use workshop_store::channel::live;

    #[tokio::test]
    async fn channel_ingress_unreplied_and_watchdog_deputy_routing() {
        let w = world();
        let (cid, iid, ts) = (ChannelId::new(), IngressId::new(), rfc(w.now));
        let envoy = {
            let mut db = w.app.db.lock().await;
            let envoy = make_agent(&mut db, w.secretary, "Envoy", &["secretary:envoy"], w.now);
            let ch: Channel = j(json!({
                "id": cid, "name": "chat", "kind": ChannelKind::Feishu,
                "mode": ChannelMode::IngressAndDelivery, "status": ChannelStatus::Connected,
                "delivery_policy": DeliveryPolicy::SecretaryOnly, "footer_mode": FooterMode::CardOnly,
                "app_id": null, "bot_open_id": null, "admin_open_id": null, "has_credentials": false,
                "credential_hint": null, "last_event_at": null, "last_error": null,
                "created_at": ts, "updated_at": ts, "alert_agent_id": w.leader,
            }));
            db.save_channel(&ch).unwrap();
            let ev: IngressEvent = j(json!({
                "id": iid, "channel_id": cid, "external_id": "om_1", "chat_id": "oc_1",
                "chat_type": "group", "root_id": null, "parent_id": null, "anchor_key": "oc_1:r",
                "sender_id": "u1", "sender_name": "Tester", "sender_type": "user", "mentions": [],
                "mentioned_bot": true, "direct_bot_reply": false, "text": "ping",
                "raw_event_type": "im.message.receive_v1", "msg_type": "text",
                "matched_route_ids": [], "posted_group_ids": [w.secretary],
                "status": IngressStatus::Woke, "created_at": ts,
            }));
            db.record_ingress(&ev).unwrap();
            envoy
        };
        sweep_unreplied_ingress(&w.app, w.now + secs(301)).await;
        let ps = w.app.db.lock().await.list_posts(w.secretary, 0).unwrap();
        assert!(ps.len() == 1 && ps[0].woke_agent_ids == vec![envoy]);
        {
            let db = w.app.db.lock().await;
            on_outbound_delivery(
                &db,
                cid,
                Some("oc_1"),
                Some(&iid.to_string()),
                w.now + secs(310),
            );
            let fp = format!("channel_ingress_unreplied:{cid}:{iid}");
            assert!(db.get_firing_by_fingerprint(&fp).unwrap().is_none());
            let st = LiveStageEntry {
                label: "Received".into(),
                state: "active".into(),
                at: ts.clone(),
                detail: None,
                eta: None,
            };
            live::save_live_status(
                &db,
                iid,
                cid,
                Some(w.secretary),
                "oc_1",
                "om_1",
                &[st],
                false,
            )
            .unwrap();
            live::set_live_updated_at(&db, iid, &ts).unwrap();
        }
        crate::bridge::channel::ack::watchdog::tick_at(&w.app, w.now + secs(180)).await;
        let ps2 = w.app.db.lock().await.list_posts(w.secretary, 0).unwrap();
        assert!(ps2.len() == 2 && ps2[1].woke_agent_ids == vec![envoy]);
    }

    #[tokio::test]
    async fn ephemeral_ack_does_not_count_as_reply() {
        let w = world();
        let (cid, iid, ts) = (ChannelId::new(), IngressId::new(), rfc(w.now));
        let later = rfc(w.now + secs(5));
        {
            let mut db = w.app.db.lock().await;
            let _ = make_agent(&mut db, w.secretary, "Envoy", &["secretary:envoy"], w.now);
            let ch: Channel = j(json!({
                "id": cid, "name": "chat", "kind": ChannelKind::Feishu,
                "mode": ChannelMode::IngressAndDelivery, "status": ChannelStatus::Connected,
                "delivery_policy": DeliveryPolicy::SecretaryOnly, "footer_mode": FooterMode::CardOnly,
                "app_id": null, "bot_open_id": null, "admin_open_id": null, "has_credentials": false,
                "credential_hint": null, "last_event_at": null, "last_error": null,
                "created_at": ts, "updated_at": ts, "alert_agent_id": w.leader,
            }));
            db.save_channel(&ch).unwrap();
            let ev: IngressEvent = j(json!({
                "id": iid, "channel_id": cid, "external_id": "om_ack", "chat_id": "oc_ack",
                "chat_type": "group", "root_id": null, "parent_id": null, "anchor_key": "oc_ack:r",
                "sender_id": "u1", "sender_name": "Tester", "sender_type": "user", "mentions": [],
                "mentioned_bot": true, "direct_bot_reply": false, "text": "ping",
                "raw_event_type": "im.message.receive_v1", "msg_type": "text",
                "matched_route_ids": [], "posted_group_ids": [w.secretary],
                "status": IngressStatus::Woke, "created_at": ts,
            }));
            db.record_ingress(&ev).unwrap();
            let ack_data = json!({
                "kind": "add_reaction", "chat_id": "oc_ack", "ingress_id": iid,
                "delivery_kind": "ephemeral_status",
            });
            let ack: ChannelDelivery = j(json!({
                "id": workshop_core::DeliveryId::new(), "channel_id": cid,
                "idempotency_key": format!("ack:{iid}"), "status": DeliveryStatus::Applied,
                "delivery_kind": DeliveryKind::EphemeralStatus,
                "data": ack_data,
                "created_at": later, "updated_at": later,
            }));
            assert!(db.create_channel_delivery(&ack).unwrap());
            on_delivery_updated(&db, cid, &ack);
        }
        sweep_unreplied_ingress(&w.app, w.now + secs(301)).await;
        let db = w.app.db.lock().await;
        let fp = format!("channel_ingress_unreplied:{cid}:{iid}");
        assert!(db.get_firing_by_fingerprint(&fp).unwrap().is_some());
    }

    #[tokio::test]
    async fn resolved_unreplied_fingerprint_is_skipped_on_resweep() {
        let w = world();
        let (cid, iid1, iid2) = (ChannelId::new(), IngressId::new(), IngressId::new());
        let ts = rfc(w.now);
        let fp1 = format!("channel_ingress_unreplied:{cid}:{iid1}");
        let fp2 = format!("channel_ingress_unreplied:{cid}:{iid2}");
        {
            let mut db = w.app.db.lock().await;
            let _ = make_agent(&mut db, w.secretary, "Envoy", &["secretary:envoy"], w.now);
            let ch: Channel = j(json!({
                "id": cid, "name": "chat", "kind": ChannelKind::Feishu,
                "mode": ChannelMode::IngressAndDelivery, "status": ChannelStatus::Connected,
                "delivery_policy": DeliveryPolicy::SecretaryOnly, "footer_mode": FooterMode::CardOnly,
                "app_id": null, "bot_open_id": null, "admin_open_id": null, "has_credentials": false,
                "credential_hint": null, "last_event_at": null, "last_error": null,
                "created_at": ts, "updated_at": ts, "alert_agent_id": w.leader,
            }));
            db.save_channel(&ch).unwrap();
            let ev1: IngressEvent = j(json!({
                "id": iid1, "channel_id": cid, "external_id": "om_1", "chat_id": "oc_1",
                "chat_type": "group", "root_id": null, "parent_id": null, "anchor_key": "oc_1:r",
                "sender_id": "u1", "sender_name": "Tester", "sender_type": "user", "mentions": [],
                "mentioned_bot": true, "direct_bot_reply": false, "text": "first",
                "raw_event_type": "im.message.receive_v1", "msg_type": "text",
                "matched_route_ids": [], "posted_group_ids": [w.secretary],
                "status": IngressStatus::Woke, "created_at": ts,
            }));
            db.record_ingress(&ev1).unwrap();
        }
        sweep_unreplied_ingress(&w.app, w.now + secs(301)).await;
        {
            let db = w.app.db.lock().await;
            let fired = db.get_firing_by_fingerprint(&fp1).unwrap().unwrap();
            db.resolve_alert_by_id(fired.id, w.now + secs(320), Some("manual"))
                .unwrap();
        }
        sweep_unreplied_ingress(&w.app, w.now + secs(1200)).await;
        {
            let db = w.app.db.lock().await;
            assert!(db.get_firing_by_fingerprint(&fp1).unwrap().is_none());
            let (all, _, _) = db.list_alerts(None, None, 50, None).unwrap();
            let for_iid1: Vec<_> = all.iter().filter(|a| a.fingerprint == fp1).collect();
            assert_eq!(for_iid1.len(), 1);
            assert_eq!(for_iid1[0].state, workshop_core::AlertState::Resolved);
            let ts2 = rfc(w.now + secs(1210));
            let ev2: IngressEvent = j(json!({
                "id": iid2, "channel_id": cid, "external_id": "om_2", "chat_id": "oc_1",
                "chat_type": "group", "root_id": null, "parent_id": null, "anchor_key": "oc_1:r",
                "sender_id": "u1", "sender_name": "Tester", "sender_type": "user", "mentions": [],
                "mentioned_bot": true, "direct_bot_reply": false, "text": "second",
                "raw_event_type": "im.message.receive_v1", "msg_type": "text",
                "matched_route_ids": [], "posted_group_ids": [w.secretary],
                "status": IngressStatus::Woke, "created_at": ts2,
            }));
            db.record_ingress(&ev2).unwrap();
        }
        sweep_unreplied_ingress(&w.app, w.now + secs(1600)).await;
        let db = w.app.db.lock().await;
        assert!(db.get_firing_by_fingerprint(&fp1).unwrap().is_none());
        assert!(db.get_firing_by_fingerprint(&fp2).unwrap().is_some());
    }
}
