use super::resolve_inside;
use crate::types::ToolSpec;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;
use tokio::task::JoinSet;

pub fn spec() -> ToolSpec {
    let item = json!({
        "type": "object",
        "properties": {
            "path": { "type": "string" },
            "start_line": { "type": "integer", "minimum": 1 },
            "end_line": { "type": "integer", "minimum": 1 }
        },
        "required": ["path"]
    });
    let parameters = json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "Single file path relative to workspace" },
            "start_line": { "type": "integer", "minimum": 1 },
            "end_line": { "type": "integer", "minimum": 1 },
            "files": {
                "type": "array",
                "description": "Batch of files to read concurrently",
                "items": item
            }
        }
    });
    ToolSpec {
        name: "read_files".into(),
        description: "Read a single file or multiple files concurrently with line numbers.".into(),
        parameters,
    }
}

#[derive(Deserialize)]
struct Entry {
    path: String,
    start_line: Option<usize>,
    end_line: Option<usize>,
}

pub async fn execute(root: &Path, args: &Value) -> (String, bool) {
    let entries = parse_entries(args);
    if entries.is_empty() {
        return (
            "read_files requires 'path' or non-empty 'files'".into(),
            true,
        );
    }
    if entries.len() == 1 {
        let entry = &entries[0];
        return read_one(root, &entry.path, entry.start_line, entry.end_line).await;
    }
    let mut set = JoinSet::new();
    for (idx, entry) in entries.into_iter().enumerate() {
        let root = root.to_path_buf();
        set.spawn(async move {
            let (text, err) = read_one(&root, &entry.path, entry.start_line, entry.end_line).await;
            (idx, entry.path, text, err)
        });
    }
    let mut results = Vec::new();
    while let Some(joined) = set.join_next().await {
        if let Ok(item) = joined {
            results.push(item);
        }
    }
    results.sort_by_key(|(idx, _, _, _)| *idx);
    let mut any_err = false;
    let mut blocks = Vec::new();
    for (_, path, text, err) in results {
        any_err |= err;
        let tag = if err { "ERROR" } else { "OK" };
        blocks.push(format!("=== {path} [{tag}] ===\n{text}"));
    }
    (blocks.join("\n\n"), any_err)
}

fn parse_entries(args: &Value) -> Vec<Entry> {
    if let Some(raw) = args.get("files")
        && let Ok(list) = serde_json::from_value::<Vec<Entry>>(raw.clone())
        && !list.is_empty()
    {
        return list;
    }
    if let Some(path) = args["path"].as_str() {
        return vec![Entry {
            path: path.to_string(),
            start_line: args["start_line"].as_u64().map(|n| n as usize),
            end_line: args["end_line"].as_u64().map(|n| n as usize),
        }];
    }
    Vec::new()
}

async fn read_one(
    root: &Path,
    raw_path: &str,
    start_line: Option<usize>,
    end_line: Option<usize>,
) -> (String, bool) {
    let target = match resolve_inside(root, raw_path) {
        Ok(path) => path,
        Err(msg) => return (msg, true),
    };
    let text = match tokio::fs::read_to_string(&target).await {
        Ok(content) => content,
        Err(err) => return (format!("failed to read {raw_path}: {err}"), true),
    };
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    let start = start_line.unwrap_or(1).max(1);
    let end = end_line.unwrap_or(total).min(total);
    if start > total && total > 0 {
        return (
            format!("start_line {start} exceeds file length ({total} lines)"),
            true,
        );
    }
    let header = format!("file: {raw_path} (lines {start}-{end} of {total})");
    if total == 0 {
        return (format!("{header}\n(empty file)"), false);
    }
    let mut out = String::from(header);
    for (offset, line) in lines[(start - 1)..end].iter().enumerate() {
        out.push('\n');
        out.push_str(&format!("{}: {line}", start + offset));
    }
    (out, false)
}
