use super::{DeliveryHost, vault};
use crate::{App, Clock};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex as StdMutex, OnceLock},
};
use tokio::sync::Mutex;
use workshop_channel::{
    AdmissionEngine, BotSecret, ChannelError, DeliveryAction, DeliveryCommand, QuotaMinimum,
    StaticPayload, min_quota_pct,
};
use workshop_core::{
    Agent, Channel, ChannelDelivery, ChannelMode, ChannelRoute, DeliveryId, DeliveryPolicy,
    DeliveryStatus, FeedMode, HarnessKind, IngressEvent, QuotaSnapshot,
};
use workshop_store::Store;

type EngineMap = HashMap<PathBuf, Arc<Mutex<AdmissionEngine>>>;

static ENGINES: OnceLock<StdMutex<EngineMap>> = OnceLock::new();

fn provider_minimum(
    snapshot: &QuotaSnapshot,
    harness: HarnessKind,
    model: &str,
) -> Option<QuotaMinimum> {
    let id = match harness {
        HarnessKind::Codex => "codex",
        HarnessKind::Antigravity => "antigravity",
        HarnessKind::Pi => return None,
    };
    let provider = snapshot.providers.iter().find(|provider| {
        provider.id == id && (provider.status == "ok" || provider.status == "stale")
    })?;
    let buckets = if harness == HarnessKind::Antigravity {
        let model = model.trim().to_ascii_lowercase();
        let matching = provider.buckets.iter().filter(|bucket| {
            [
                bucket.id.as_str(),
                bucket.label.as_str(),
                bucket.detail.as_deref().unwrap_or(""),
            ]
            .iter()
            .any(|value| value.to_ascii_lowercase().contains(&model))
        });
        let matching = matching.collect::<Vec<_>>();
        if matching.is_empty() {
            provider.buckets.iter().collect::<Vec<_>>()
        } else {
            matching
        }
    } else {
        provider.buckets.iter().collect::<Vec<_>>()
    };
    buckets
        .into_iter()
        .filter_map(|bucket| {
            bucket
                .remaining_pct
                .is_finite()
                .then_some(bucket.remaining_pct)
        })
        .reduce(f64::min)
        .map(|remaining_pct| QuotaMinimum {
            remaining_pct,
            pool: Some(id.into()),
        })
}

fn target_agent(db: &Store, route: &ChannelRoute) -> Option<Agent> {
    if let Some(id) = route.target_agent_id {
        return db
            .get_agent(id)
            .ok()
            .flatten()
            .filter(|agent| !agent.is_retired());
    }
    db.list_agents(route.target_group_id)
        .ok()?
        .into_iter()
        .find(|agent| agent.is_leader() && !agent.is_retired())
}

pub(crate) fn channel_quota_minimum(
    db: &Store,
    routes: &[ChannelRoute],
    snapshot: &QuotaSnapshot,
) -> Option<QuotaMinimum> {
    let mut resolved = 0;
    let mut minimum: Option<QuotaMinimum> = None;
    for route in routes.iter().filter(|route| {
        route.enabled && route.allow_wake && route.feed_mode == FeedMode::PostAndWake
    }) {
        let Some(agent) = target_agent(db, route) else {
            continue;
        };
        resolved += 1;
        if let Some(quota) = provider_minimum(snapshot, agent.harness, &agent.model) {
            minimum = Some(match minimum {
                Some(current) if current.remaining_pct <= quota.remaining_pct => current,
                _ => quota,
            });
        }
    }
    if resolved == 0 {
        return min_quota_pct(snapshot).map(|remaining_pct| QuotaMinimum {
            remaining_pct,
            pool: None,
        });
    }
    minimum
}

pub(crate) fn parent_id(raw: Option<&str>) -> Option<String> {
    raw.and_then(|value| serde_json::from_str::<Value>(value).ok())
        .and_then(|value| {
            value
                .get("parent_id")
                .or_else(|| value.get("parent_message_id"))
                .and_then(Value::as_str)
                .map(String::from)
        })
}

pub(crate) fn engine(dir: &Path) -> Arc<Mutex<AdmissionEngine>> {
    let key = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let map = ENGINES.get_or_init(|| StdMutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(key)
        .or_insert_with(|| Arc::new(Mutex::new(AdmissionEngine::new())))
        .clone()
}

fn secret_from_value(value: &serde_json::Value) -> Option<BotSecret> {
    let app_id = value.get("app_id")?.as_str()?;
    let app_secret = value.get("app_secret")?.as_str()?;
    Some(BotSecret {
        app_id: app_id.into(),
        app_secret: app_secret.into(),
        encrypt_key: value
            .get("encrypt_key")
            .and_then(serde_json::Value::as_str)
            .map(String::from),
        verification_token: value
            .get("verification_token")
            .and_then(serde_json::Value::as_str)
            .map(String::from),
    })
}

fn build_action(event: &IngressEvent, payload: StaticPayload) -> DeliveryAction {
    let (msg_type, content) = match payload.card_json {
        Some(card) => (
            "interactive".to_string(),
            serde_json::to_string(&card).unwrap_or_else(|_| "{}".into()),
        ),
        None => (
            "text".to_string(),
            serde_json::json!({ "text": payload.text.unwrap_or_default() }).to_string(),
        ),
    };
    DeliveryAction::ReplyMessage {
        message_id: event.external_id.clone(),
        msg_type,
        content,
        reply_in_thread: event.root_id.is_some(),
    }
}

fn can_deliver(channel: &Channel) -> bool {
    channel.has_credentials
        && channel.mode == ChannelMode::IngressAndDelivery
        && channel.delivery_policy != DeliveryPolicy::Disabled
}

async fn finish_delivery(
    app: &App,
    mut record: ChannelDelivery,
    status: DeliveryStatus,
    note: &str,
) {
    record.status = status;
    record.updated_at = Clock::now_utc();
    if let Some(obj) = record.data.as_object_mut() {
        obj.insert("outcome".into(), serde_json::json!(note));
    }
    let db = app.db.lock().await;
    let _ = db.update_channel_delivery(&record);
}

fn load_secret(dir: &Path, db: &workshop_store::Store, channel: &Channel) -> Option<BotSecret> {
    if !can_deliver(channel) {
        return None;
    }
    let (ct, nonce, _) = db.get_channel_secret(channel.id).ok()??;
    let val = vault::open(dir, channel.id, &ct, &nonce).ok()?;
    secret_from_value(&val)
}

pub(crate) async fn dispatch_static_reply(
    app: &App,
    channel: &Channel,
    event: &IngressEvent,
    decision_label: &str,
    payload: StaticPayload,
) {
    let now = Clock::now_utc();
    let idempotency_key = format!("admission:{}:{}", event.channel_id, event.external_id);
    let rendered_text = payload.text.clone().or_else(|| {
        payload.card_json.as_ref().map(|card| {
            let raw = serde_json::to_string(card).unwrap_or_else(|_| "{}".into());
            workshop_channel::flatten_message("interactive", &raw)
        })
    });
    let action = build_action(event, payload);
    let record = ChannelDelivery {
        id: DeliveryId::new(),
        channel_id: channel.id,
        idempotency_key: idempotency_key.clone(),
        status: DeliveryStatus::Pending,
        delivery_kind: workshop_core::DeliveryKind::Message,
        data: serde_json::json!({
            "kind": "admission_static_reply",
            "decision": decision_label,
            "ingress_id": event.id,
            "external_id": event.external_id,
            "chat_id": event.chat_id,
            "rendered_text": rendered_text,
        }),
        created_at: now,
        updated_at: now,
    };
    let secret = {
        let db = app.db.lock().await;
        match db.create_channel_delivery(&record) {
            Ok(true) => {}
            _ => return,
        }
        load_secret(&app.config.dir, &db, channel)
    };
    let Some(secret) = secret else {
        finish_delivery(
            app,
            record,
            DeliveryStatus::Cancelled,
            "delivery_disabled_or_no_credentials",
        )
        .await;
        return;
    };
    let credential = match vault::ensure_delivery_handle(&app.config.dir, channel.id, &secret) {
        Ok(handle) => handle,
        Err(_) => {
            finish_delivery(
                app,
                record,
                DeliveryStatus::Cancelled,
                "credential_handle_unavailable",
            )
            .await;
            return;
        }
    };
    drop(secret);
    let host = match DeliveryHost::connect(&app.config.dir).await {
        Ok(host) => host,
        Err(_) => {
            finish_delivery(
                app,
                record,
                DeliveryStatus::Cancelled,
                "delivery_host_unavailable",
            )
            .await;
            return;
        }
    };
    let command = DeliveryCommand {
        idempotency_key,
        credential,
        api_base: std::env::var("WORKSHOP_FEISHU_API_BASE").ok(),
        action,
    };
    match host.client().execute(command).await {
        Ok(intent) => {
            let status = intent.outcome.status();
            finish_delivery(app, record, status, &intent.intent_id).await;
        }
        Err(ChannelError::UnknownOutcome { reason, .. }) => {
            finish_delivery(app, record, DeliveryStatus::Unknown, &reason).await;
        }
        Err(err) => {
            finish_delivery(app, record, DeliveryStatus::Cancelled, &err.to_string()).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use time::OffsetDateTime;
    use workshop_channel::{AdmissionDecision, AdmissionEngine};
    use workshop_core::{
        AdmissionCounts, AgentId, BreakerConfig, ChannelId, ChannelRoute, GroupId, IngressEvent,
        IngressId, QuotaBucket, QuotaProvider, QuotaSnapshot, RouteId,
    };

    fn agent(db: &Store, harness: HarnessKind, model: &str) -> (GroupId, AgentId) {
        let group_id = GroupId::new();
        let id = AgentId::new();
        let at = "1970-01-01T00:00:00Z";
        db.create_group(
            &serde_json::from_value(json!({
                "id": group_id, "title": "quota-test", "status": "active",
                "created_at": at, "updated_at": at
            }))
            .unwrap(),
        )
        .unwrap();
        db.create_agent(
            &serde_json::from_value(json!({
                "id": id, "group_id": group_id, "name": "quota-test", "tags": [],
                "harness": harness, "tier": "standard", "model": model, "effort": "medium",
                "active_lease": null, "turn_state": "completed", "created_at": at,
                "retired_at": null
            }))
            .unwrap(),
        )
        .unwrap();
        (group_id, id)
    }

    fn route(group_id: GroupId, agent_id: AgentId) -> ChannelRoute {
        serde_json::from_value(json!({
            "id": RouteId::new(), "channel_id": ChannelId::new(),
            "chat_filter": "any", "chat_ids": [], "sender_ids": [],
            "require_mention": false,
            "target_group_id": group_id, "target_agent_id": agent_id,
            "feed_mode": "post_and_wake", "ack_onit": false, "live_status": false,
            "allow_wake": true, "enabled": true,
            "created_at": "1970-01-01T00:00:00Z", "updated_at": "1970-01-01T00:00:00Z"
        }))
        .unwrap()
    }

    fn quota(codex: f64, antigravity: f64) -> QuotaSnapshot {
        let provider = |id: &str, pct: f64| QuotaProvider {
            id: id.into(),
            label: id.into(),
            status: "ok".into(),
            buckets: vec![QuotaBucket {
                id: format!("{id}-weekly"),
                label: id.into(),
                window: "weekly".into(),
                remaining_pct: pct,
                used_pct: 100.0 - pct,
                ..Default::default()
            }],
            ..Default::default()
        };
        QuotaSnapshot {
            providers: vec![
                provider("codex", codex),
                provider("antigravity", antigravity),
            ],
            ..Default::default()
        }
    }

    fn event(channel_id: ChannelId) -> IngressEvent {
        serde_json::from_value(json!({
            "id": IngressId::new(), "channel_id": channel_id, "external_id": "external",
            "chat_id": "chat", "chat_type": "group", "anchor_key": "root",
            "sender_id": "sender", "sender_type": "user", "mentions": [], "mentioned_bot": true,
            "direct_bot_reply": false, "text": "hello", "raw_event_type": "message",
            "matched_route_ids": [], "posted_group_ids": [], "risk_flags": [],
            "status": "recorded", "created_at": "1970-01-01T00:00:00Z"
        }))
        .unwrap()
    }

    fn db() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path().join("state")).unwrap();
        (dir, db)
    }

    #[test]
    fn codex_seat_uses_codex_pool_and_wakes() {
        let (_dir, db) = db();
        let (group_id, agent_id) = agent(&db, HarnessKind::Codex, "gpt-5");
        let route = route(group_id, agent_id);
        let minimum = channel_quota_minimum(&db, &[route.clone()], &quota(80.0, 5.0)).unwrap();
        assert_eq!(minimum.remaining_pct, 80.0);
        assert_eq!(minimum.pool.as_deref(), Some("codex"));
        let channel_id = route.channel_id;
        let config = BreakerConfig::default_for(channel_id, OffsetDateTime::UNIX_EPOCH);
        let decision = AdmissionEngine::new().evaluate_with_quota(
            &event(channel_id),
            &[],
            &[route],
            &config,
            Some(minimum),
            OffsetDateTime::UNIX_EPOCH,
        );
        assert!(matches!(decision, AdmissionDecision::AllowWake { .. }));
    }

    #[test]
    fn antigravity_seat_sheds_with_pool_reason_and_notice() {
        let (_dir, db) = db();
        let (group_id, agent_id) = agent(&db, HarnessKind::Antigravity, "gemini-helium");
        let route = route(group_id, agent_id);
        let minimum = channel_quota_minimum(&db, &[route.clone()], &quota(80.0, 5.0)).unwrap();
        assert_eq!(minimum.remaining_pct, 5.0);
        assert_eq!(minimum.pool.as_deref(), Some("antigravity"));
        let channel_id = route.channel_id;
        let config = BreakerConfig::default_for(channel_id, OffsetDateTime::UNIX_EPOCH);
        let decision = AdmissionEngine::new().evaluate_with_quota(
            &event(channel_id),
            &[],
            &[route],
            &config,
            Some(minimum),
            OffsetDateTime::UNIX_EPOCH,
        );
        assert!(matches!(
            decision,
            AdmissionDecision::QuotaShed { ref reason, reply: Some(ref reply), .. }
                if reason.contains("provider quota (antigravity)") && !reply.is_empty()
        ));
    }

    #[test]
    fn pi_seat_ignores_metered_pools_and_wakes() {
        let (_dir, db) = db();
        let (group_id, agent_id) = agent(&db, HarnessKind::Pi, "deepseek-chat");
        let route = route(group_id, agent_id);
        assert!(channel_quota_minimum(&db, &[route.clone()], &quota(5.0, 5.0)).is_none());
        let channel_id = route.channel_id;
        let config = BreakerConfig::default_for(channel_id, OffsetDateTime::UNIX_EPOCH);
        let decision = AdmissionEngine::new().evaluate_with_quota(
            &event(channel_id),
            &[],
            &[route],
            &config,
            None,
            OffsetDateTime::UNIX_EPOCH,
        );
        assert!(matches!(decision, AdmissionDecision::AllowWake { .. }));
    }

    #[test]
    fn circuit_status_keeps_bound_pool_percentage() {
        let config = BreakerConfig::default_for(ChannelId::new(), OffsetDateTime::UNIX_EPOCH);
        let engine = AdmissionEngine::new();
        let status = engine.status_with_quota(
            &config,
            AdmissionCounts::default(),
            Some(QuotaMinimum {
                remaining_pct: 80.0,
                pool: Some("codex".into()),
            }),
            OffsetDateTime::UNIX_EPOCH,
        );
        assert_eq!(status.quota_min_pct, Some(80.0));
        let encoded = serde_json::to_value(BreakerConfig {
            silent_degrade: true,
            ..config
        })
        .unwrap();
        assert_eq!(encoded["silent_degrade"], true);
    }
}
