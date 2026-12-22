use serde_json::Value;
use std::{io, path::Path, process::Stdio, time::Duration};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    time::timeout,
};
use workshop_core::QuotaBucket;

const LIMIT: Duration = Duration::from_secs(15);
const CODEX_REQUESTS: &str = concat!(
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"workshop-quota","version":"0.1.0"},"capabilities":null}}"#,
    "\n",
    r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
    "\n",
    r#"{"jsonrpc":"2.0","id":2,"method":"account/rateLimits/read","params":{}}"#,
    "\n",
);

pub struct Fault {
    pub missing: bool,
    pub message: String,
}

pub struct Reading {
    pub plan: Option<String>,
    pub buckets: Vec<QuotaBucket>,
    pub credits_balance: Option<f64>,
}

impl Fault {
    fn error(message: impl Into<String>) -> Self {
        Self {
            missing: false,
            message: message.into(),
        }
    }

    fn spawn(name: &str, error: io::Error) -> Self {
        Self {
            missing: error.kind() == io::ErrorKind::NotFound,
            message: format!("{name} unavailable: {error}"),
        }
    }
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn bucket(
    id: String,
    label: String,
    window: String,
    remaining: f64,
    reset_at: Option<String>,
    detail: Option<String>,
) -> QuotaBucket {
    let finite = if remaining.is_finite() {
        remaining
    } else {
        0.0
    };
    let remaining_pct = round1(finite.clamp(0.0, 100.0));
    QuotaBucket {
        id,
        label,
        window,
        remaining_pct,
        used_pct: round1(100.0 - remaining_pct),
        reset_at,
        detail,
    }
}

fn instant(text: &str) -> Option<String> {
    let at = OffsetDateTime::parse(text, &Rfc3339).ok()?;
    at.format(&Rfc3339).ok()
}

fn prefix(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("gemini") {
        "Gemini".into()
    } else {
        name.to_string()
    }
}

fn title(window: &str) -> String {
    match window {
        "weekly" => "Weekly".into(),
        other => other.to_string(),
    }
}

fn payload(raw: &str) -> Result<Value, String> {
    let start = raw.find('{').ok_or("no json in output")?;
    serde_json::from_str(&raw[start..]).map_err(|e| format!("unparseable json: {e}"))
}

pub fn parse_agy_usage(raw: &str) -> Result<Vec<QuotaBucket>, String> {
    let root = payload(raw)?;
    let groups = root["command"]["data"]["groups"]
        .as_array()
        .ok_or("agy usage has no groups")?;
    let mut out = Vec::new();
    for group in groups {
        let group_name = group["name"].as_str().unwrap_or("").to_ascii_lowercase();
        if group_name.contains("claude") || group_name.contains("3p") {
            continue;
        }
        let short = prefix(group["name"].as_str().unwrap_or("Unknown"));
        for item in group["buckets"].as_array().into_iter().flatten() {
            let Some(fraction) = item["remaining_fraction"].as_f64() else {
                continue;
            };
            let bucket_id = item["id"].as_str().unwrap_or("").to_ascii_lowercase();
            if bucket_id.contains("claude") || bucket_id.contains("3p") {
                continue;
            }
            let window = item["window"].as_str().unwrap_or("unknown").to_string();
            let id = item["id"]
                .as_str()
                .map(String::from)
                .unwrap_or_else(|| format!("{}-{window}", short.to_ascii_lowercase()));
            out.push(bucket(
                id,
                format!("{short} · {}", title(&window)),
                window,
                fraction * 100.0,
                item["reset_time"].as_str().and_then(instant),
                None,
            ));
        }
    }
    if out.is_empty() {
        return Err("agy usage reported no buckets".into());
    }
    Ok(out)
}

fn span(minutes: Option<u64>) -> String {
    match minutes {
        Some(m) if m >= 1440 && m % 1440 == 0 => format!("{}d", m / 1440),
        Some(m) if m >= 60 && m % 60 == 0 => format!("{}h", m / 60),
        Some(m) => format!("{m}m"),
        None => "unknown".into(),
    }
}

fn credits(value: &Value) -> Option<String> {
    if value["unlimited"].as_bool() == Some(true) {
        return Some("unlimited credits".into());
    }
    let raw = match &value["balance"] {
        Value::String(text) => text.trim().to_string(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    if raw.is_empty() {
        return None;
    }
    match raw.parse::<f64>() {
        Ok(amount) if amount >= 1000.0 => Some(format!("{:.1}k credits", amount / 1000.0)),
        _ => Some(format!("{raw} credits")),
    }
}

fn credits_balance(value: &Value) -> Option<f64> {
    match &value["balance"] {
        Value::String(text) => text.trim().parse().ok(),
        Value::Number(number) => number.as_f64(),
        _ => None,
    }
}

fn window(limits: &Value, key: &str, detail: &Option<String>) -> Option<QuotaBucket> {
    let item = limits.get(key).filter(|v| v.is_object())?;
    let used = item["usedPercent"].as_f64()?;
    let span = span(item["windowDurationMins"].as_u64());
    let reset_at = item["resetsAt"]
        .as_i64()
        .and_then(|secs| OffsetDateTime::from_unix_timestamp(secs).ok())
        .and_then(|at| at.format(&Rfc3339).ok());
    Some(bucket(
        format!("codex-{key}"),
        format!("Codex · {span}"),
        span,
        100.0 - used,
        reset_at,
        detail.clone(),
    ))
}

pub fn parse_codex_limits(raw: &str) -> Result<Reading, String> {
    let root = payload(raw)?;
    let limits = [&root["result"]["rateLimits"], &root["rateLimits"]]
        .into_iter()
        .find(|v| v.is_object())
        .ok_or("codex returned no rate limits")?;
    let detail = credits(&limits["credits"]);
    let buckets: Vec<QuotaBucket> = ["primary", "secondary"]
        .iter()
        .filter_map(|key| window(limits, key, &detail))
        .collect();
    if buckets.is_empty() {
        return Err("codex reported no rate limit windows".into());
    }
    Ok(Reading {
        plan: limits["planType"].as_str().map(String::from),
        buckets,
        credits_balance: credits_balance(&limits["credits"]),
    })
}

pub async fn agy(bin: &Path) -> Result<Reading, Fault> {
    let mut command = Command::new(bin);
    command.args(["usage", "--json"]).kill_on_drop(true);
    let output = timeout(LIMIT, command.output())
        .await
        .map_err(|_| Fault::error("agy usage timed out"))?
        .map_err(|e| Fault::spawn("agy", e))?;
    if !output.status.success() {
        return Err(Fault::error(format!(
            "agy usage exited with {}",
            output.status
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let buckets = parse_agy_usage(&text).map_err(Fault::error)?;
    Ok(Reading {
        plan: None,
        buckets,
        credits_balance: None,
    })
}

pub async fn codex(bin: &Path) -> Result<Reading, Fault> {
    timeout(LIMIT, exchange(bin))
        .await
        .map_err(|_| Fault::error("codex rate limit read timed out"))?
}

async fn exchange(bin: &Path) -> Result<Reading, Fault> {
    let mut child = Command::new(bin)
        .args(["app-server", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| Fault::spawn("codex", e))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or(Fault::error("codex stdin closed"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or(Fault::error("codex stdout closed"))?;
    let written = async {
        stdin.write_all(CODEX_REQUESTS.as_bytes()).await?;
        stdin.flush().await
    }
    .await;
    let result = match written {
        Ok(()) => response(BufReader::new(stdout)).await,
        Err(e) => Err(Fault::error(format!("codex write failed: {e}"))),
    };
    drop(stdin);
    let _ = child.kill().await;
    result
}

async fn response<R: tokio::io::AsyncRead + Unpin>(reader: BufReader<R>) -> Result<Reading, Fault> {
    let mut lines = reader.lines();
    loop {
        let line = lines
            .next_line()
            .await
            .map_err(|e| Fault::error(format!("codex read failed: {e}")))?
            .ok_or(Fault::error("codex exited before replying"))?;
        let Ok(frame) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if frame["id"] != 2 || frame.get("method").is_some() {
            continue;
        }
        if !frame["error"].is_null() {
            let message = frame["error"]["message"].as_str().unwrap_or("rpc error");
            return Err(Fault::error(format!("codex: {message}")));
        }
        return parse_codex_limits(&line).map_err(Fault::error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGY: &str = r#"{"conversation_id":"","status":"SUCCESS","response":"x","command":{"name":"usage","data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.06571704894304276,"reset_time":"2026-12-21T02:53:12Z"},{"id":"gemini-5h","name":"Five Hour Limit Remaining","window":"5h","remaining_fraction":0.9257670640945435,"reset_time":"2026-12-19T07:55:53Z"}]},{"name":"Claude and GPT models","buckets":[{"id":"3p-weekly","name":"Weekly","window":"weekly","remaining_fraction":0.9487048983573914,"reset_time":"2026-12-24T18:12:11Z"},{"id":"3p-5h","name":"Five Hour","window":"5h","remaining_fraction":1.4}]},{"name":"Other","buckets":[{"id":"o-5h","window":"5h","remaining_fraction":-0.2}]}]}}}"#;

    const CODEX: &str = r#"{"jsonrpc":"2.0","id":2,"result":{"rateLimits":{"limitId":"codex","primary":{"usedPercent":13,"windowDurationMins":300,"resetsAt":1766131553},"secondary":{"usedPercent":42.5,"windowDurationMins":10080,"resetsAt":1766563200},"credits":{"hasCredits":true,"unlimited":false,"balance":"53600"},"planType":"pro"}}}"#;

    #[test]
    fn agy_buckets_labels_and_rounding() {
        let buckets = parse_agy_usage(AGY).unwrap();
        let labels: Vec<&str> = buckets.iter().map(|b| b.label.as_str()).collect();
        assert_eq!(labels, ["Gemini · Weekly", "Gemini · 5h", "Other · 5h"]);
        assert_eq!(buckets[0].id, "gemini-weekly");
        assert_eq!(buckets[0].window, "weekly");
        assert_eq!(buckets[0].remaining_pct, 6.6);
        assert_eq!(buckets[0].used_pct, 93.4);
        assert_eq!(buckets[0].reset_at.as_deref(), Some("2026-12-21T02:53:12Z"));
        assert_eq!(buckets[1].remaining_pct, 92.6);
        assert_eq!(buckets[2].remaining_pct, 0.0);
        assert_eq!(buckets[2].used_pct, 100.0);
        assert_eq!(buckets[2].reset_at, None);
    }

    #[test]
    fn agy_rejects_garbage() {
        assert!(parse_agy_usage("not json").is_err());
        assert!(parse_agy_usage("{\"command\":{}}").is_err());
        assert!(parse_agy_usage("{\"command\":{\"data\":{\"groups\":[]}}}").is_err());
        let noisy = format!("warning: update available\n{AGY}");
        assert_eq!(parse_agy_usage(&noisy).unwrap().len(), 3);
    }

    #[test]
    fn codex_windows_plan_and_credits() {
        let reading = parse_codex_limits(CODEX).unwrap();
        assert_eq!(reading.plan.as_deref(), Some("pro"));
        assert_eq!(reading.buckets.len(), 2);
        let primary = &reading.buckets[0];
        assert_eq!(primary.id, "codex-primary");
        assert_eq!(primary.window, "5h");
        assert_eq!(primary.detail.as_deref(), Some("53.6k credits"));
        assert_eq!(reading.credits_balance, Some(53600.0));
        assert_eq!(reading.credits_balance, Some(53600.0));
        assert_eq!(primary.label, "Codex · 5h");
        assert_eq!(primary.remaining_pct, 87.0);
        assert_eq!(primary.used_pct, 13.0);
        assert_eq!(primary.reset_at.as_deref(), Some("2025-12-19T08:05:53Z"));
        assert_eq!(primary.detail.as_deref(), Some("53.6k credits"));
        let secondary = &reading.buckets[1];
        assert_eq!(secondary.window, "7d");
        assert_eq!(secondary.remaining_pct, 57.5);
        assert_eq!(secondary.used_pct, 42.5);
    }

    #[test]
    fn codex_partial_and_invalid() {
        let bare = r#"{"rateLimits":{"primary":{"usedPercent":150,"windowDurationMins":45},"credits":{"balance":""}}}"#;
        let reading = parse_codex_limits(bare).unwrap();
        assert_eq!(reading.plan, None);
        assert_eq!(reading.buckets.len(), 1);
        assert_eq!(reading.buckets[0].window, "45m");
        assert_eq!(reading.buckets[0].remaining_pct, 0.0);
        assert_eq!(reading.buckets[0].used_pct, 100.0);
        assert_eq!(reading.buckets[0].detail, None);
        assert_eq!(reading.buckets[0].reset_at, None);
        assert!(parse_codex_limits("{\"result\":{}}").is_err());
        assert!(parse_codex_limits("nope").is_err());
        assert!(parse_codex_limits("{\"rateLimits\":{\"primary\":null}}").is_err());
    }

    #[test]
    fn credit_formats() {
        assert_eq!(
            credits(&serde_json::json!({"balance":"950"})).as_deref(),
            Some("950 credits")
        );
        assert_eq!(
            credits(&serde_json::json!({"balance":2500})).as_deref(),
            Some("2.5k credits")
        );
        assert_eq!(
            credits(&serde_json::json!({"unlimited":true})).as_deref(),
            Some("unlimited credits")
        );
        assert_eq!(credits(&serde_json::json!({})), None);
    }
}
