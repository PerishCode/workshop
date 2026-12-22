use crate::{Api, Store};
use serde_json::Value;
use time::{Duration, OffsetDateTime};
use workshop_channel::{AlertCard, parse_alert};
use workshop_core::{ChannelId, IngressId};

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
