use crate::engine::Cancel;
use crate::session::store::{Compaction, Entry, now_rfc3339};
use crate::types::{Config, HarnessError, Message, Role};
use crate::wire::{WireRequest, retry};
use reqwest::Client;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use uuid::Uuid;

pub const DEFAULT_SPILL_BYTES: usize = 16 * 1024;
pub const DEFAULT_SPILL_LINES: usize = 300;
const HEAD_LINES: usize = 60;
const TAIL_LINES: usize = 40;
const KEEP_RECENT: usize = 4;
const COMPACT_SYSTEM: &str = "You are a technical context compactor. Produce a concise, lossless handoff summary enclosed in <CONTEXT_SUMMARY> and </CONTEXT_SUMMARY> tags.";

pub struct SpillResult {
    pub content: String,
    pub path: Option<std::path::PathBuf>,
    pub spilled: bool,
}

pub fn parse_compact_command(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed == "/compact" {
        return Some(String::new());
    }
    let rest = trimmed.strip_prefix("/compact")?;
    let first = rest.chars().next()?;
    if !first.is_whitespace() {
        return None;
    }
    Some(rest.trim().to_string())
}

pub fn spill_output(
    scratch_dir: &Path,
    call_id: &str,
    output: &str,
    max_bytes: usize,
    max_lines: usize,
) -> Result<SpillResult, HarnessError> {
    let lines: Vec<&str> = output.lines().collect();
    if output.len() <= max_bytes && lines.len() <= max_lines {
        return Ok(SpillResult {
            content: output.to_string(),
            path: None,
            spilled: false,
        });
    }
    fs::create_dir_all(scratch_dir)?;
    let safe_id: String = call_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let filename = format!(
        "tool-{}.txt",
        if safe_id.is_empty() { "out" } else { &safe_id }
    );
    let path = scratch_dir.join(filename);
    fs::write(&path, output)?;
    let head = excerpt_head(&lines, HEAD_LINES, max_bytes / 3);
    let tail = excerpt_tail(&lines, TAIL_LINES, max_bytes / 4);
    let omitted = lines.len().saturating_sub(HEAD_LINES + TAIL_LINES);
    let content = format!(
        "[output spilled: {} bytes, {} lines saved to {}]\n--- head ---\n{}\n--- omitted {} lines ---\n--- tail ---\n{}",
        output.len(),
        lines.len(),
        path.display(),
        head,
        omitted,
        tail
    );
    Ok(SpillResult {
        content,
        path: Some(path),
        spilled: true,
    })
}

fn excerpt_head(lines: &[&str], count: usize, byte_cap: usize) -> String {
    let mut out = String::new();
    for line in lines.iter().take(count) {
        if !out.is_empty() && out.len() + line.len() + 1 > byte_cap {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    clip_bytes(out, byte_cap)
}

fn excerpt_tail(lines: &[&str], count: usize, byte_cap: usize) -> String {
    let start = lines.len().saturating_sub(count);
    let mut kept = Vec::new();
    let mut used = 0usize;
    for line in lines[start..].iter().rev() {
        if !kept.is_empty() && used + line.len() + 1 > byte_cap {
            break;
        }
        used += line.len() + 1;
        kept.push(*line);
    }
    kept.reverse();
    clip_bytes(kept.join("\n"), byte_cap)
}

fn clip_bytes(mut text: String, cap: usize) -> String {
    let cap = cap.max(128);
    if text.len() <= cap {
        return text;
    }
    let mut end = cap;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

pub fn should_compact(estimated_tokens: u64, reported_context: u64, threshold: u64) -> bool {
    let effective = estimated_tokens.max(reported_context);
    effective >= threshold && threshold > 0
}

pub fn split_index(entries: &[Entry], keep_recent: usize) -> usize {
    if entries.is_empty() {
        return 0;
    }
    let mut idx = entries.len().saturating_sub(keep_recent);
    loop {
        while idx > 0 && idx < entries.len() && entries[idx].message.role == Role::Tool {
            idx -= 1;
        }
        let Some(owner) = missing_call_owner(entries, idx) else {
            return idx;
        };
        idx = owner;
    }
}

fn missing_call_owner(entries: &[Entry], idx: usize) -> Option<usize> {
    let tail_ids: BTreeSet<&str> = entries[idx..]
        .iter()
        .filter_map(|e| e.message.tool_result.as_ref())
        .map(|r| r.call_id.as_str())
        .collect();
    if tail_ids.is_empty() {
        return None;
    }
    for (pos, entry) in entries[..idx].iter().enumerate() {
        let matches = entry
            .message
            .tool_calls
            .iter()
            .any(|c| tail_ids.contains(c.id.as_str()));
        if matches {
            return Some(pos);
        }
    }
    None
}

pub async fn compact_with_model(
    client: &Client,
    config: &Config,
    entries: &[Entry],
    custom_instructions: &str,
    manual: bool,
    session_id: &str,
    cancel: &Cancel,
) -> Result<Option<(Compaction, Vec<Entry>)>, HarnessError> {
    let keep = if manual { 2 } else { KEEP_RECENT };
    if entries.len() <= keep && !manual {
        return Ok(None);
    }
    if entries.is_empty() {
        return Ok(None);
    }
    let split = split_index(entries, keep);
    let compact_all = split == 0 && manual;
    let (older, tail) = if compact_all {
        (entries, &[][..])
    } else if split == 0 {
        return Ok(None);
    } else {
        (&entries[..split], &entries[split..])
    };
    let pre_tokens: u64 = entries.iter().map(|e| e.message.estimate_tokens()).sum();
    let prompt_text = build_compaction_prompt(older, custom_instructions, config);
    let messages = [Message::user(prompt_text)];
    let req = WireRequest {
        provider: &config.provider,
        model: &config.model,
        system: COMPACT_SYSTEM,
        tools: &[],
        messages: &messages,
        max_tokens: config.max_output_tokens.min(4096).max(512),
        effort: None,
        session_id: Some(session_id),
    };
    let reply = retry::stream_with_retry(
        client,
        &req,
        config.max_retries,
        config.stall_timeout,
        cancel,
        |_| {},
        |_, _| {},
    )
    .await?;
    let summary = wrap_summary(&reply.text);
    let id = Uuid::now_v7().to_string();
    let ts = now_rfc3339();
    let summary_entry = Entry {
        id: id.clone(),
        ts: ts.clone(),
        message: Message::user(summary.clone()),
    };
    let mut next_entries = Vec::with_capacity(tail.len() + 1);
    next_entries.push(summary_entry);
    next_entries.extend(tail.iter().cloned());
    let post_tokens: u64 = next_entries
        .iter()
        .map(|e| e.message.estimate_tokens())
        .sum();
    let kept_from_entry_id = tail.first().map(|e| e.id.clone());
    let checkpoint = Compaction {
        id,
        ts,
        summary,
        kept_from_entry_id,
        pre_tokens,
        post_tokens,
    };
    Ok(Some((checkpoint, next_entries)))
}

pub fn build_compaction_prompt(older: &[Entry], custom: &str, config: &Config) -> String {
    let mut sections = vec![
        "Summarize the conversation transcript below for seamless continuation.".to_string(),
        "Preserve all active goals, open decisions, task states, exact TaskId/MaterialId/InteractionId UUIDs, file paths, worktree root, branch name, commit SHAs, and command verdicts.".to_string(),
    ];
    let trimmed = custom.trim();
    if !trimmed.is_empty() {
        sections.push(format!("Additional instructions:\n{trimmed}"));
    }
    if let Some(wt) = &config.worktree_root {
        sections.push(format!("Worktree: {}", wt.display()));
    } else {
        sections.push(format!("Working directory: {}", config.cwd.display()));
    }
    if let Some(branch) = config.worktree_branch.as_deref().filter(|s| !s.is_empty()) {
        sections.push(format!("Branch: {branch}"));
    }
    sections.push("Transcript:".to_string());
    for entry in older {
        sections.push(format_entry(&entry.message));
    }
    sections.join("\n\n")
}

fn format_entry(msg: &Message) -> String {
    match msg.role {
        Role::User => format!("[user]\n{}", msg.text),
        Role::Assistant => {
            let mut out = format!("[assistant]\n{}", msg.text);
            for call in &msg.tool_calls {
                out.push_str(&format!("\n[tool_call {}] {}", call.name, call.arguments));
            }
            out
        }
        Role::Tool => match &msg.tool_result {
            Some(res) => format!(
                "[tool_result {} err={}]\n{}",
                res.name,
                res.is_error,
                clip_bytes(res.content.clone(), 4000)
            ),
            None => "[tool_result]".to_string(),
        },
    }
}

pub fn wrap_summary(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.contains("<CONTEXT_SUMMARY>") && trimmed.contains("</CONTEXT_SUMMARY>") {
        return trimmed.to_string();
    }
    format!("<CONTEXT_SUMMARY>\n{trimmed}\n</CONTEXT_SUMMARY>")
}
