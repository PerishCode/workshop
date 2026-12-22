use super::super::*;
use serde::Deserialize;
use std::path::{Component, Path, PathBuf};

#[derive(Deserialize)]
pub struct Input {
    path: String,
    line: Option<u32>,
    col: Option<u32>,
    reveal: Option<bool>,
    cwd: Option<String>,
}

fn path_value(raw: &str) -> Api<String> {
    if raw.chars().any(char::is_control) {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    if let Some(value) = raw.strip_prefix("file://") {
        let value = value.strip_prefix("localhost").unwrap_or(value);
        return decode_path(value);
    }
    Ok(raw.to_owned())
}
fn decode_path(value: &str) -> Api<String> {
    let mut out = Vec::with_capacity(value.len());
    let bytes = value.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3])
                .map_err(|_| StatusCode::BAD_REQUEST)?;
            out.push(u8::from_str_radix(hex, 16).map_err(|_| StatusCode::BAD_REQUEST)?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).map_err(|_| StatusCode::BAD_REQUEST.into())
}
fn valid(path: &Path) -> bool {
    path.components()
        .all(|component| !matches!(component, Component::ParentDir))
}
async fn resolve(app: &App, raw: &str, cwd: Option<&str>) -> Api<PathBuf> {
    let raw = path_value(raw)?;
    let raw = if let Some(value) = raw.strip_prefix("~/") {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or(StatusCode::BAD_REQUEST)?
            .join(value)
    } else {
        PathBuf::from(raw)
    };
    if !valid(&raw) {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    if raw.is_absolute() {
        return raw
            .exists()
            .then_some(raw)
            .ok_or(StatusCode::NOT_FOUND.into());
    }
    if let Some(base) = cwd.map(PathBuf::from).filter(|base| valid(base)) {
        let candidate = base.join(&raw);
        if candidate.exists() {
            return Ok(candidate);
        }
    }
    let db = app.db.lock().await;
    let candidate = db
        .list_groups()?
        .into_iter()
        .flat_map(|group| db.list_agents(group.id).unwrap_or_default())
        .flat_map(|agent| [agent.repo_root, agent.cwd])
        .flatten()
        .map(|base| base.join(&raw))
        .find(|path| path.exists());
    candidate.ok_or(StatusCode::NOT_FOUND.into())
}
fn editor_candidates() -> Vec<String> {
    let mut values = Vec::new();
    if let Ok(value) = std::env::var("WORKSHOP_LOCAL_EDITOR") {
        values.push(value);
    }
    values.extend(["code", "cursor", "zed"].into_iter().map(String::from));
    values.extend(
        [
            "/usr/local/bin/code",
            "/opt/homebrew/bin/code",
            "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
        ]
        .into_iter()
        .map(String::from),
    );
    values
}
async fn spawn_open(path: &Path, line: Option<u32>, col: Option<u32>, reveal: bool) -> Api<()> {
    let opener = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "xdg-open"
    };
    if reveal {
        tokio::process::Command::new(opener)
            .arg("-R")
            .arg(path)
            .spawn()
            .map_err(|_| StatusCode::BAD_REQUEST)?;
        return Ok(());
    }
    if let Some(line) = line {
        let value = format!("{}:{}:{}", path.display(), line, col.unwrap_or(1));
        for editor in editor_candidates() {
            if tokio::process::Command::new(&editor)
                .arg("--goto")
                .arg(&value)
                .spawn()
                .is_ok()
            {
                return Ok(());
            }
        }
    }
    tokio::process::Command::new(opener)
        .arg(path)
        .spawn()
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    Ok(())
}
pub async fn open(State(app): State<App>, mode: Mode, Json(input): Json<Input>) -> Api {
    mode.operator()?;
    let path = resolve(&app, &input.path, input.cwd.as_deref()).await?;
    spawn_open(&path, input.line, input.col, input.reveal.unwrap_or(false)).await?;
    Ok(Json(json!({"path": path})))
}
