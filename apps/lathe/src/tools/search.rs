use super::regex::Pattern;
use super::resolve_inside;
use crate::types::ToolSpec;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const IGNORED: &[&str] = &[".git", "node_modules", "target", ".build"];
const DEFAULT_LIMIT: usize = 200;

pub fn search_spec() -> ToolSpec {
    ToolSpec {
        name: "search_code".into(),
        description: "Search files for a literal or regex pattern within the workspace.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "query": { "type": "string" },
                "path": { "type": "string" },
                "regex": { "type": "boolean" },
                "ignore_case": { "type": "boolean" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 500 }
            },
            "required": ["query"]
        }),
    }
}

pub fn list_spec() -> ToolSpec {
    ToolSpec {
        name: "list_files".into(),
        description: "List files under a workspace directory excluding build/vcs caches.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 1000 }
            }
        }),
    }
}

pub fn execute_search(root: &Path, args: &Value) -> (String, bool) {
    let Some(query) = args["query"].as_str().filter(|s| !s.is_empty()) else {
        return ("search_code requires non-empty 'query'".into(), true);
    };
    let base_raw = args["path"].as_str().unwrap_or(".");
    let base = match resolve_inside(root, base_raw) {
        Ok(p) => p,
        Err(msg) => return (msg, true),
    };
    let is_regex = args["regex"].as_bool().unwrap_or(false);
    let ignore_case = args["ignore_case"].as_bool().unwrap_or(false);
    let limit = args["limit"].as_u64().unwrap_or(DEFAULT_LIMIT as u64) as usize;
    let pattern = match Pattern::compile(query, is_regex, ignore_case) {
        Ok(p) => p,
        Err(msg) => return (format!("invalid pattern: {msg}"), true),
    };
    let canon_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut hits = Vec::new();
    walk_search(&canon_root, &base, &pattern, limit.min(500), &mut hits);
    if hits.is_empty() {
        return ("no matches found".into(), false);
    }
    (hits.join("\n"), false)
}

pub fn execute_list(root: &Path, args: &Value) -> (String, bool) {
    let base_raw = args["path"].as_str().unwrap_or(".");
    let base = match resolve_inside(root, base_raw) {
        Ok(p) => p,
        Err(msg) => return (msg, true),
    };
    let limit = args["limit"].as_u64().unwrap_or(300) as usize;
    let canon_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut items = Vec::new();
    walk_list(&canon_root, &base, limit.min(1000), &mut items);
    if items.is_empty() {
        return ("(no files)".into(), false);
    }
    (items.join("\n"), false)
}

fn is_ignored(name: &str) -> bool {
    IGNORED.contains(&name)
}

fn walk_list(root: &Path, dir: &Path, limit: usize, out: &mut Vec<String>) {
    if out.len() >= limit {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        if is_ignored(&name.to_string_lossy()) {
            continue;
        }
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        if out.len() >= limit {
            break;
        }
        if path.is_dir() {
            walk_list(root, &path, limit, out);
        } else {
            let rel = path.strip_prefix(root).unwrap_or(&path);
            out.push(rel.to_string_lossy().into_owned());
        }
    }
}

fn walk_search(root: &Path, dir: &Path, pattern: &Pattern, limit: usize, out: &mut Vec<String>) {
    if out.len() >= limit {
        return;
    }
    if dir.is_file() {
        search_file(root, dir, pattern, limit, out);
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        if is_ignored(&name.to_string_lossy()) {
            continue;
        }
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        if out.len() >= limit {
            break;
        }
        if path.is_dir() {
            walk_search(root, &path, pattern, limit, out);
        } else {
            search_file(root, &path, pattern, limit, out);
        }
    }
}

fn search_file(root: &Path, file: &Path, pattern: &Pattern, limit: usize, out: &mut Vec<String>) {
    let Ok(meta) = fs::metadata(file) else {
        return;
    };
    if meta.len() > 2 * 1024 * 1024 {
        return;
    }
    let Ok(bytes) = fs::read(file) else {
        return;
    };
    if bytes.contains(&0) {
        return;
    }
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return;
    };
    let rel = file.strip_prefix(root).unwrap_or(file).to_string_lossy();
    for (idx, line) in text.lines().enumerate() {
        if out.len() >= limit {
            break;
        }
        if pattern.is_match(line) {
            out.push(format!("{rel}:{}: {line}", idx + 1));
        }
    }
}
