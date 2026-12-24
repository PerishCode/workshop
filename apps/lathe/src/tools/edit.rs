use super::resolve_inside;
use crate::types::ToolSpec;
use serde_json::{Value, json};
use std::path::Path;

pub fn edit_spec() -> ToolSpec {
    ToolSpec {
        name: "edit_file".into(),
        description:
            "Replace a unique target snippet in a file with exact or normalized fallback matching."
                .into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "target": { "type": "string" },
                "replacement": { "type": "string" }
            },
            "required": ["path", "target", "replacement"]
        }),
    }
}

pub fn write_spec() -> ToolSpec {
    ToolSpec {
        name: "write_file".into(),
        description: "Create or overwrite a file within the assigned worktree.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "content": { "type": "string" }
            },
            "required": ["path", "content"]
        }),
    }
}

pub async fn execute_write(write_root: &Path, args: &Value) -> (String, bool) {
    let Some(raw_path) = args["path"].as_str() else {
        return ("write_file requires 'path'".into(), true);
    };
    let Some(content) = args["content"].as_str() else {
        return ("write_file requires 'content'".into(), true);
    };
    let target = match resolve_inside(write_root, raw_path) {
        Ok(path) => path,
        Err(msg) => return (format!("write rejected: {msg}"), true),
    };
    if let Some(parent) = target.parent()
        && let Err(err) = tokio::fs::create_dir_all(parent).await
    {
        return (format!("failed to create parent directory: {err}"), true);
    }
    match tokio::fs::write(&target, content).await {
        Ok(()) => (
            format!("wrote {} bytes to {}", content.len(), target.display()),
            false,
        ),
        Err(err) => (format!("failed to write {raw_path}: {err}"), true),
    }
}

pub async fn execute_edit(write_root: &Path, args: &Value) -> (String, bool) {
    let Some(raw_path) = args["path"].as_str() else {
        return ("edit_file requires 'path'".into(), true);
    };
    let Some(needle) = args["target"].as_str() else {
        return ("edit_file requires 'target'".into(), true);
    };
    let Some(replacement) = args["replacement"].as_str() else {
        return ("edit_file requires 'replacement'".into(), true);
    };
    if needle.is_empty() {
        return ("edit_file 'target' must not be empty".into(), true);
    }
    let path = match resolve_inside(write_root, raw_path) {
        Ok(p) => p,
        Err(msg) => return (format!("edit rejected: {msg}"), true),
    };
    let original = match tokio::fs::read_to_string(&path).await {
        Ok(text) => text,
        Err(err) => return (format!("failed to read {raw_path}: {err}"), true),
    };
    match apply_edit(&original, needle, replacement) {
        Ok((updated, mode)) => match tokio::fs::write(&path, &updated).await {
            Ok(()) => (format!("edited {} ({mode} match)", path.display()), false),
            Err(err) => (format!("failed to write {raw_path}: {err}"), true),
        },
        Err(diag) => (diag, true),
    }
}

pub fn apply_edit(
    original: &str,
    needle: &str,
    replacement: &str,
) -> Result<(String, &'static str), String> {
    let exact_hits: Vec<usize> = original.match_indices(needle).map(|(i, _)| i).collect();
    if exact_hits.len() == 1 {
        let idx = exact_hits[0];
        let mut out = String::with_capacity(original.len());
        out.push_str(&original[..idx]);
        out.push_str(replacement);
        out.push_str(&original[idx + needle.len()..]);
        return Ok((out, "exact"));
    }
    if exact_hits.len() > 1 {
        return Err(ambiguous_diagnostic(original, &exact_hits, needle.len()));
    }
    let spans = normalized_matches(original, needle);
    if spans.len() == 1 {
        let (start, end, base_indent) = &spans[0];
        let reindented = reindent(replacement, base_indent);
        let mut out = String::with_capacity(original.len());
        out.push_str(&original[..*start]);
        out.push_str(&reindented);
        out.push_str(&original[*end..]);
        return Ok((out, "normalized"));
    }
    if spans.len() > 1 {
        let starts: Vec<usize> = spans.iter().map(|(s, _, _)| *s).collect();
        return Err(ambiguous_diagnostic(original, &starts, needle.len()));
    }
    Err(miss_diagnostic(original, needle))
}

fn line_offsets(text: &str) -> Vec<(usize, usize, &str)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    for segment in text.split_inclusive('\n') {
        let trimmed = segment.trim_end_matches('\n').trim_end_matches('\r');
        out.push((pos, pos + segment.len(), trimmed));
        pos += segment.len();
    }
    if pos < text.len() {
        let trimmed = text[pos..].trim_end_matches('\r');
        out.push((pos, text.len(), trimmed));
    }
    out
}

fn leading_ws(line: &str) -> &str {
    let len = line
        .bytes()
        .take_while(|b| *b == b' ' || *b == b'\t')
        .count();
    &line[..len]
}

fn normalize_lines(lines: &[&str]) -> Vec<String> {
    let min_indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| leading_ws(l).len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| {
            let trimmed = l.trim_end();
            if trimmed.is_empty() {
                String::new()
            } else {
                trimmed[min_indent.min(trimmed.len())..].to_string()
            }
        })
        .collect()
}

fn normalized_matches(original: &str, needle: &str) -> Vec<(usize, usize, String)> {
    let file_lines = line_offsets(original);
    let owned_needle = needle.replace("\r\n", "\n");
    let mut needle_slice: Vec<&str> = owned_needle.split('\n').collect();
    if needle_slice.last() == Some(&"") && needle_slice.len() > 1 {
        needle_slice.pop();
    }
    let norm_needle = normalize_lines(&needle_slice);
    let len = norm_needle.len();
    if len == 0 || file_lines.len() < len {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for start_idx in 0..=(file_lines.len() - len) {
        let slice: Vec<&str> = file_lines[start_idx..start_idx + len]
            .iter()
            .map(|(_, _, text)| *text)
            .collect();
        if normalize_lines(&slice) == norm_needle {
            hits.push(match_span(original, &file_lines, start_idx, len, needle));
        }
    }
    hits
}

fn match_span(
    original: &str,
    file_lines: &[(usize, usize, &str)],
    start_idx: usize,
    len: usize,
    needle: &str,
) -> (usize, usize, String) {
    let start = file_lines[start_idx].0;
    let raw_end = file_lines[start_idx + len - 1].1;
    let end = if original[..raw_end].ends_with('\n') && !needle.ends_with('\n') {
        original[..raw_end]
            .trim_end_matches('\n')
            .trim_end_matches('\r')
            .len()
    } else {
        raw_end
    };
    let indent = file_lines[start_idx..start_idx + len]
        .iter()
        .map(|(_, _, text)| *text)
        .find(|l| !l.trim().is_empty())
        .map(|l| leading_ws(l).to_string())
        .unwrap_or_default();
    (start, end, indent)
}

fn reindent(replacement: &str, base_indent: &str) -> String {
    let lines: Vec<&str> = replacement.split('\n').collect();
    let min_indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| leading_ws(l).len())
        .min()
        .unwrap_or(0);
    if base_indent.is_empty() || min_indent == base_indent.len() {
        return replacement.to_string();
    }
    lines
        .iter()
        .map(|l| {
            if l.trim().is_empty() {
                String::new()
            } else {
                let tail = &l[min_indent.min(l.len())..];
                format!("{base_indent}{tail}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn ambiguous_diagnostic(original: &str, offsets: &[usize], _len: usize) -> String {
    let lines: Vec<usize> = offsets
        .iter()
        .map(|pos| original[..*pos].bytes().filter(|b| *b == b'\n').count() + 1)
        .collect();
    format!(
        "target matched {} locations (lines {:?}); include more context to make it unique",
        offsets.len(),
        lines
    )
}

fn miss_diagnostic(original: &str, needle: &str) -> String {
    let file_lines: Vec<&str> = original.lines().collect();
    let needle_lines: Vec<&str> = needle
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if file_lines.is_empty() || needle_lines.is_empty() {
        return "target not found in file".into();
    }
    let window = needle_lines.len().min(file_lines.len());
    let mut best_score = 0.0f64;
    let mut best_start = 0usize;
    for start in 0..=(file_lines.len() - window) {
        let score = similarity(&file_lines[start..start + window], &needle_lines);
        if score > best_score {
            best_score = score;
            best_start = start;
        }
    }
    let ctx_start = best_start.saturating_sub(2);
    let ctx_end = (best_start + window + 2).min(file_lines.len());
    let snippet = file_lines[ctx_start..ctx_end]
        .iter()
        .enumerate()
        .map(|(i, l)| format!("{}: {l}", ctx_start + i + 1))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "target not found; closest candidate at lines {}-{} (score {:.2}):\n{snippet}",
        best_start + 1,
        best_start + window,
        best_score
    )
}

fn similarity(candidate: &[&str], needle: &[&str]) -> f64 {
    let mut total = 0.0f64;
    for n in needle {
        let best = candidate
            .iter()
            .map(|c| line_overlap(c.trim(), n))
            .fold(0.0f64, f64::max);
        total += best;
    }
    total / needle.len() as f64
}

fn line_overlap(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let wa: Vec<&str> = a.split_whitespace().collect();
    let wb: Vec<&str> = b.split_whitespace().collect();
    let hits = wb.iter().filter(|tok| wa.contains(tok)).count();
    hits as f64 / wb.len().max(wa.len()).max(1) as f64
}
