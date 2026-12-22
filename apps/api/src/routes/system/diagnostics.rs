use crate::{auth::Mode, *};
use axum::{
    Json,
    extract::{Query, State},
};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, sync::Mutex};
use time::OffsetDateTime;

const KINDS: &[&str] = &[
    "jank",
    "freeze",
    "longtask",
    "sse_disconnect",
    "sse_reconnect",
    "sse_error",
    "sse_burst",
    "boot_change",
    "web_change",
    "snapshot_fetch",
    "snapshot_apply",
    "reload",
    "error",
    "breadcrumb",
];
const MAX_LINES: usize = 2_000;
const MAX_BYTES: usize = 2 * 1024 * 1024;
static WRITE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Deserialize)]
pub(crate) struct Input {
    session_id: String,
    client_version: Option<String>,
    boot_id: Option<String>,
    web_version: Option<String>,
    route: Option<String>,
    events: Vec<Event>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Event {
    at: String,
    kind: String,
    #[serde(default)]
    duration_ms: u64,
    #[serde(default)]
    bytes: u64,
    #[serde(default)]
    count: u64,
    route: Option<String>,
    boot_id: Option<String>,
    web_version: Option<String>,
    detail: Option<String>,
}

#[derive(Deserialize, Default)]
pub(crate) struct Filter {
    limit: Option<usize>,
    kind: Option<String>,
}

fn path(app: &App) -> PathBuf {
    app.config.dir.join("diagnostics/client-freeze.jsonl")
}

fn clipped(value: Option<String>, max: usize) -> Option<String> {
    value.map(|v| v.chars().take(max).collect())
}

fn redact(value: Option<String>) -> Option<String> {
    let Some(value) = value else { return None };
    let lower = value.to_ascii_lowercase();
    let markers = [
        "bearer ",
        "token=",
        "cookie",
        "authorization",
        "password",
        "secret=",
    ];
    let mut output = String::new();
    let mut index = 0;
    while index < value.len() {
        let found = markers
            .iter()
            .find(|marker| lower[index..].starts_with(*marker));
        let Some(marker) = found else {
            let ch = value[index..].chars().next().unwrap();
            output.push(ch);
            index += ch.len_utf8();
            continue;
        };
        output.push_str("[redacted]");
        index += marker.len();
        while index < value.len() && !matches!(value.as_bytes()[index], b' ' | b'&' | b',' | b';') {
            index += 1;
        }
    }
    Some(output.chars().take(256).collect())
}

fn validate(input: &Input) -> Api<()> {
    if input.session_id.is_empty() || input.events.is_empty() || input.events.len() > 100 {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    if input
        .events
        .iter()
        .any(|event| !KINDS.contains(&event.kind.as_str()) || event.at.is_empty())
    {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    Ok(())
}

fn read(path: &PathBuf, kind: Option<&str>) -> Vec<Value> {
    fs::read_to_string(path)
        .ok()
        .into_iter()
        .flat_map(|text| {
            text.lines()
                .filter_map(|line| serde_json::from_str(line).ok())
                .collect::<Vec<Value>>()
        })
        .filter(|entry: &Value| kind.is_none_or(|wanted| entry["kind"].as_str() == Some(wanted)))
        .collect()
}

fn write(path: &PathBuf, mut entries: Vec<Value>) -> std::io::Result<usize> {
    let mut lines = entries
        .drain(..)
        .map(|entry| serde_json::to_string(&entry))
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(std::io::Error::other)?;
    let mut total_bytes = lines.iter().map(|line| line.len() + 1).sum::<usize>();
    let mut first = 0;
    while lines.len() - first > MAX_LINES || total_bytes > MAX_BYTES {
        total_bytes -= lines[first].len() + 1;
        first += 1;
    }
    lines.drain(..first);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_file_name(format!(".client-freeze-{}.tmp", uuid::Uuid::now_v7()));
    let mut data = lines.join("\n");
    if !data.is_empty() {
        data.push('\n');
    }
    fs::write(&temp, data)?;
    fs::rename(temp, path)?;
    Ok(lines.len())
}

pub(crate) async fn post(State(app): State<App>, mode: Mode, Json(mut input): Json<Input>) -> Api {
    mode.operator()?;
    validate(&input)?;
    input.session_id = input.session_id.chars().take(64).collect();
    input.client_version = clipped(input.client_version, 64);
    input.boot_id = clipped(input.boot_id, 64);
    input.web_version = clipped(input.web_version, 64);
    input.route = redact(clipped(input.route, 256));
    let status = app.upgrade.status(&app).await?;
    let server_boot_id = status.boot_id.to_string();
    let server_web_version = status.web_version;
    let received_at = OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let file = path(&app);
    let accepted = input.events.len();
    let _write_lock = WRITE_LOCK
        .lock()
        .map_err(|_| std::io::Error::other("diagnostics write lock poisoned"))?;
    let mut entries = read(&file, None);
    for mut event in input.events {
        event.route = redact(clipped(event.route.or_else(|| input.route.clone()), 256));
        event.detail = redact(clipped(event.detail, 256));
        event.boot_id = clipped(event.boot_id.or_else(|| input.boot_id.clone()), 64);
        event.web_version = clipped(event.web_version.or_else(|| input.web_version.clone()), 64);
        entries.push(json!({"at": event.at, "kind": event.kind, "duration_ms": event.duration_ms, "bytes": event.bytes, "count": event.count, "route": event.route, "boot_id": event.boot_id, "web_version": event.web_version, "detail": event.detail, "received_at": received_at, "session_id": input.session_id, "client_version": input.client_version, "server_boot_id": server_boot_id, "server_web_version": server_web_version}));
    }
    let total_stored = write(&file, entries)?;
    Ok(Json(
        json!({"accepted": accepted, "total_stored": total_stored, "path": file}),
    ))
}

pub(crate) async fn get(State(app): State<App>, mode: Mode, Query(query): Query<Filter>) -> Api {
    let db = app.db.lock().await;
    if !matches!(mode, Mode::Operator) {
        mode.secretary_member(&db)?;
    }
    if let Some(kind) = query.kind.as_deref() {
        if !KINDS.contains(&kind) {
            return Err(StatusCode::BAD_REQUEST.into());
        }
    }
    let entries = read(&path(&app), query.kind.as_deref());
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let entries = entries.into_iter().rev().take(limit).collect::<Vec<_>>();
    Ok(Json(
        json!({"path": path(&app), "count": entries.len(), "entries": entries}),
    ))
}
