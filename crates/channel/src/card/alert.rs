use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertCard {
    pub title: String,
    pub severity: String,
    pub service: String,
    pub component: Option<String>,
    pub fingerprint: String,
}

pub fn parse_alert(payload: &Value, text: &str) -> Option<AlertCard> {
    let object = payload.as_object();
    let title = object
        .and_then(|v| v.get("title"))
        .and_then(Value::as_str)
        .or_else(|| {
            object
                .and_then(|v| v.get("alert_title"))
                .and_then(Value::as_str)
        });
    let severity = object
        .and_then(|v| v.get("severity"))
        .and_then(Value::as_str);
    let service = object
        .and_then(|v| v.get("service"))
        .and_then(Value::as_str);
    let component = object
        .and_then(|v| v.get("component"))
        .and_then(Value::as_str);
    let fingerprint = object
        .and_then(|v| v.get("fingerprint"))
        .and_then(Value::as_str);
    let title = title.or_else(|| text.lines().find_map(|line| line.strip_prefix("title=")))?;
    let severity =
        severity.or_else(|| text.lines().find_map(|line| line.strip_prefix("severity=")))?;
    let service =
        service.or_else(|| text.lines().find_map(|line| line.strip_prefix("service=")))?;
    if !matches!(severity, "critical" | "warning" | "info") {
        return None;
    }
    let component = component
        .or_else(|| {
            text.lines()
                .find_map(|line| line.strip_prefix("component="))
                .filter(|v| !v.is_empty())
        })
        .map(str::to_owned);
    let fingerprint = fingerprint
        .map(str::to_owned)
        .unwrap_or_else(|| alert_fingerprint(title, severity, service, component.as_deref()));
    Some(AlertCard {
        title: title.to_owned(),
        severity: severity.to_owned(),
        service: service.to_owned(),
        component,
        fingerprint,
    })
}

pub fn alert_fingerprint(
    title: &str,
    severity: &str,
    service: &str,
    component: Option<&str>,
) -> String {
    let mut hash = Sha256::new();
    hash.update(title.trim().to_ascii_lowercase());
    hash.update([0]);
    hash.update(severity.trim().to_ascii_lowercase());
    hash.update([0]);
    hash.update(service.trim().to_ascii_lowercase());
    hash.update([0]);
    hash.update(component.unwrap_or("").trim().to_ascii_lowercase());
    format!("sha256:{}", hex::encode(hash.finalize()))
}
