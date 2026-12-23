use crate::{ChannelError, Result};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::{Component, Path, PathBuf},
};

pub const MAX_RESOURCE_BYTES: usize = 10 * 1024 * 1024;

pub fn validate_upload(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_RESOURCE_BYTES {
        return Err(ChannelError::Protocol("media exceeds 10 MiB".into()));
    }
    Ok(())
}

pub fn validate_download_path(raw: &str) -> Result<PathBuf> {
    validate_download_target(raw, None, false)
}

pub fn validate_download_target(
    raw: &str,
    base: Option<&Path>,
    allow_absolute: bool,
) -> Result<PathBuf> {
    if raw.trim().is_empty() || raw.contains('\0') {
        return Err(ChannelError::Protocol("invalid download path".into()));
    }
    let path = Path::new(raw);
    for component in path.components() {
        if matches!(component, Component::ParentDir) {
            return Err(ChannelError::Protocol(
                "download path rejects parent traversal".into(),
            ));
        }
    }
    if path.is_absolute() && !allow_absolute && base.is_none() {
        return Err(ChannelError::Protocol(
            "download path must be relative".into(),
        ));
    }
    let resolved = match (base, path.is_absolute()) {
        (Some(root), false) => root.join(path),
        _ => path.to_path_buf(),
    };
    if let Some(root) = base
        && !resolved.starts_with(root)
    {
        return Err(ChannelError::Protocol(
            "download path escapes target directory".into(),
        ));
    }
    Ok(resolved)
}

pub fn verify_download_bytes(bytes: &[u8], expected_sha256: Option<&str>) -> Result<String> {
    if bytes.len() > MAX_RESOURCE_BYTES {
        return Err(ChannelError::Protocol("resource exceeds 10 MiB".into()));
    }
    let digest = hex::encode(Sha256::digest(bytes));
    if let Some(want) = expected_sha256.map(str::trim).filter(|s| !s.is_empty())
        && !digest.eq_ignore_ascii_case(want)
    {
        return Err(ChannelError::Protocol("resource sha256 mismatch".into()));
    }
    Ok(digest)
}

pub(super) fn validate_id(value: &str, label: &str) -> Result<()> {
    let bad = value.is_empty()
        || value.contains("..")
        || value
            .chars()
            .any(|c| matches!(c, '/' | '\\' | '?' | '#') || c.is_whitespace());
    if bad {
        return Err(ChannelError::Protocol(format!("invalid {label}")));
    }
    Ok(())
}

pub(super) fn missing_sender_chats(payload: &Value) -> HashSet<String> {
    let Some(items) = payload.pointer("/data/items").and_then(Value::as_array) else {
        return HashSet::new();
    };
    let mut chats = HashSet::new();
    for item in items {
        let has_name = item
            .get("sender_name")
            .or_else(|| item.pointer("/sender/name"))
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        if has_name {
            continue;
        }
        if let Some(chat) = item.get("chat_id").and_then(Value::as_str)
            && validate_id(chat, "chat_id").is_ok()
        {
            chats.insert(chat.to_string());
        }
    }
    chats
}

pub(super) fn extract_member_names(parsed: &Value) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some(items) = parsed.pointer("/data/items").and_then(Value::as_array) else {
        return out;
    };
    for item in items {
        let id = item.get("member_id").and_then(Value::as_str);
        let name = item.get("name").and_then(Value::as_str);
        if let (Some(id), Some(name)) = (id, name)
            && !name.trim().is_empty()
        {
            out.insert(id.to_string(), name.to_string());
        }
    }
    out
}

pub fn apply_sender_names(payload: &mut Value, names: &HashMap<String, String>) {
    if names.is_empty() {
        return;
    }
    let Some(items) = payload
        .pointer_mut("/data/items")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for item in items {
        let Some(id) = item
            .pointer("/sender/id")
            .and_then(Value::as_str)
            .map(String::from)
        else {
            continue;
        };
        let Some(name) = names.get(&id) else { continue };
        let already = item
            .get("sender_name")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        if !already && let Some(obj) = item.as_object_mut() {
            obj.insert("sender_name".into(), json!(name));
        }
    }
}

pub(super) fn parse_search_body(
    text: &str,
    chat_id: Option<&str>,
    sender_id: Option<&str>,
    start_time: Option<&str>,
    end_time: Option<&str>,
) -> Result<Value> {
    if text.trim().is_empty() {
        return Err(ChannelError::Protocol("search query required".into()));
    }
    let mut body = json!({"query": text.trim()});
    let map = body.as_object_mut().expect("json object");
    if let Some(v) = chat_id.filter(|s| !s.trim().is_empty()) {
        validate_id(v, "chat_id")?;
        map.insert("chat_ids".into(), json!([v]));
    }
    if let Some(v) = sender_id.filter(|s| !s.trim().is_empty()) {
        validate_id(v, "sender_id")?;
        map.insert("from_ids".into(), json!([v]));
    }
    if let Some(v) = start_time {
        map.insert("start_time".into(), json!(v));
    }
    if let Some(v) = end_time {
        map.insert("end_time".into(), json!(v));
    }
    Ok(body)
}
