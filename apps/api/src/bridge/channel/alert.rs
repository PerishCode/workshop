use crate::{Api, App, Store};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::Instant,
};
use time::{Duration, OffsetDateTime};
use workshop_channel::{AlertCard, parse_alert};
use workshop_core::{
    Channel, ChannelId, ChannelSecurityEvent, ChannelSecurityEventId, ChannelSecurityKind,
    ChannelSecuritySeverity, IngressId,
};

pub(crate) fn parse(text: &str) -> Option<AlertCard> {
    parse_alert(&Value::Null, text)
}

pub(crate) fn folded(
    db: &Store,
    channel: ChannelId,
    current: IngressId,
    alert: &AlertCard,
    now: OffsetDateTime,
) -> Api<bool> {
    let events = db.list_ingress(Some(channel), None, 1000)?;
    let needle = format!("fingerprint={}", alert.fingerprint);
    Ok(events.iter().any(|event| {
        event.created_at >= now - Duration::minutes(15)
            && event.id != current
            && (event.text.contains(&needle)
                || parse(&event.text).is_some_and(|prior| prior.fingerprint == alert.fingerprint))
    }))
}

pub(crate) fn metadata(alert: &AlertCard) -> String {
    format!(
        "[Alert fingerprint={} severity={} service={}] ",
        alert.fingerprint, alert.severity, alert.service
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn make_security_event(
    channel_id: ChannelId,
    chat_id: Option<String>,
    thread_id: Option<String>,
    direction: &str,
    severity: ChannelSecuritySeverity,
    kind: ChannelSecurityKind,
    code: &str,
    summary: &str,
    detail_json: Option<String>,
    risk_flags: Vec<String>,
    source_ref: Option<String>,
    actor_label: Option<String>,
) -> ChannelSecurityEvent {
    ChannelSecurityEvent {
        id: ChannelSecurityEventId::new(),
        channel_id,
        chat_id,
        thread_id,
        direction: direction.into(),
        severity,
        kind,
        code: code.into(),
        summary: summary.into(),
        detail_json,
        risk_flags,
        source_ref,
        actor_label,
        created_at: OffsetDateTime::now_utc(),
    }
}

fn red_light_cooldown(channel_id: ChannelId, code: &str, chat_id: Option<&str>) -> bool {
    static SEEN: OnceLock<Mutex<HashMap<(String, String, String), Instant>>> = OnceLock::new();
    let map = SEEN.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (
        channel_id.to_string(),
        code.to_string(),
        chat_id.unwrap_or("").to_string(),
    );
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if guard
        .get(&key)
        .is_some_and(|at| now.duration_since(*at) < std::time::Duration::from_secs(60))
    {
        return false;
    }
    guard.insert(key, now);
    true
}

pub(crate) async fn red_light(app: &App, channel: &Channel, event: &ChannelSecurityEvent) {
    if !event.severity.is_red_light() {
        return;
    }
    if !red_light_cooldown(channel.id, &event.code, event.chat_id.as_deref()) {
        return;
    }
    let severity = match event.severity {
        ChannelSecuritySeverity::Critical => super::notify::AlertSeverity::Critical,
        _ => super::notify::AlertSeverity::High,
    };
    let category = match event.kind {
        ChannelSecurityKind::IronCageBlock => "iron_cage",
        ChannelSecurityKind::IronCageRedaction => "iron_cage_redaction",
        ChannelSecurityKind::InboundRisk => "inbound_risk",
        ChannelSecurityKind::PolicyDenial => "policy_denial",
        ChannelSecurityKind::IsolationRejected => "isolation_rejected",
    };
    let rule = event
        .detail_json
        .as_deref()
        .and_then(|value| serde_json::from_str::<serde_json::Value>(value).ok())
        .and_then(|value| value["rule"].as_str().map(String::from));
    let detail = match rule {
        Some(rule) => format!(
            "code={} rule={} flags={}",
            event.code,
            rule,
            event.risk_flags.join(",")
        ),
        None => format!("code={} flags={}", event.code, event.risk_flags.join(",")),
    };
    let _ = super::notify::dispatch_alert(
        app,
        super::notify::ChannelAlert {
            channel_id: channel.id,
            channel_name: channel.name.clone(),
            alert_agent_id: channel.alert_agent_id,
            category: category.into(),
            severity,
            summary: event.summary.clone(),
            detail,
            force_leader_fallback: event.severity == ChannelSecuritySeverity::Critical,
        },
    )
    .await;
}
