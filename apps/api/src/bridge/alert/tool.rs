use super::{AlertCandidate, DEFAULT_COOLDOWN_SECS, resolve_by_fingerprint, resolve_by_prefix};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    str::FromStr,
    sync::{Mutex, OnceLock},
};
use time::OffsetDateTime;
use workshop_core::{AgentId, AlertKind, AlertSeverity, GroupId};
use workshop_store::Store;

const SHELLS: &str =
    "run_command exec_command shell bash commandexecution command_execution terminal";
const FILES: &str = "read_file view_file write_file edit_file replace_file_content grep_search find_by_name list_dir read write edit grep glob";
const CMD_KEYS: &[&str] = &["command", "CommandLine", "cmd"];
const PATH_KEYS: &[&str] = &[
    "path",
    "file_path",
    "Path",
    "AbsolutePath",
    "TargetFile",
    "SearchPath",
    "DirectoryPath",
];

#[derive(Default)]
struct AgentToolState {
    streak: Option<(String, u64)>,
    oversized: HashSet<String>,
}

pub(crate) struct ToolMeta {
    pub agent_id: AgentId,
    pub group_id: GroupId,
    pub agent_name: String,
}

fn tracker() -> &'static Mutex<HashMap<AgentId, AgentToolState>> {
    static TRACKER: OnceLock<Mutex<HashMap<AgentId, AgentToolState>>> = OnceLock::new();
    TRACKER.get_or_init(|| Mutex::new(HashMap::new()))
}

fn env_num<T: FromStr + PartialOrd + Default>(key: &str, default: T) -> T {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .filter(|v| *v > T::default())
        .unwrap_or(default)
}

fn find_str<'a>(item: &'a Value, keys: &[&str]) -> Option<&'a str> {
    let srcs = [
        item,
        &item["arguments"],
        &item["args"],
        &item["rawInput"],
        &item["input"],
    ];
    for src in srcs.into_iter().filter(|v| v.is_object()) {
        if let Some(v) = keys
            .iter()
            .filter_map(|k| src[*k].as_str())
            .find(|s| !s.trim().is_empty())
        {
            return Some(v);
        }
    }
    None
}

fn is_env(token: &str) -> bool {
    let Some((key, _)) = token.split_once('=') else {
        return false;
    };
    let mut chars = key.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn shell_prefix(name: &str, cmd: &str) -> Option<String> {
    let mut tokens = cmd.split_whitespace().skip_while(|t| is_env(t));
    let bin = tokens.next()?.rsplit('/').next().unwrap_or_default();
    if bin.is_empty() {
        return None;
    }
    let bad = |t: &&str| {
        t.starts_with('-')
            || matches!(*t, "|" | "&&" | "||" | ";" | ">" | ">>" | "<")
            || t.contains(['/', '\'', '"'])
    };
    match tokens.next().filter(|t| !bad(t)) {
        Some(s) => Some(format!("{name}:{bin} {s}")),
        None => Some(format!("{name}:{bin}")),
    }
}

pub(crate) fn normalize_prefix(name: &str, item: &Value) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    if SHELLS.split(' ').any(|w| w == lower) {
        return find_str(item, CMD_KEYS).and_then(|cmd| shell_prefix(name, cmd));
    }
    if FILES.split(' ').any(|w| w == lower) {
        return find_str(item, PATH_KEYS).map(|t| format!("{name}:{t}"));
    }
    None
}

fn args_payload(item: &Value) -> (usize, String) {
    let val = ["arguments", "args", "rawInput", "input", "command"]
        .into_iter()
        .find_map(|k| item.get(k))
        .unwrap_or(item);
    let raw = val.as_str().map_or_else(
        || serde_json::to_string(val).unwrap_or_default(),
        str::to_string,
    );
    let head = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(160)
        .collect();
    (raw.len(), head)
}

fn severity_for(val: usize, warn: usize, high: usize) -> Option<(AlertSeverity, usize)> {
    if val >= high {
        Some((AlertSeverity::High, high))
    } else if val >= warn {
        Some((AlertSeverity::Warn, warn))
    } else {
        None
    }
}

fn build_alert(
    meta: &ToolMeta,
    kind: AlertKind,
    severity: AlertSeverity,
    subject: String,
    summary: String,
    action: &str,
    evidence_json: Value,
) -> AlertCandidate {
    let fingerprint = format!("{}:{}:{subject}", kind.as_str(), meta.agent_id);
    AlertCandidate {
        kind,
        severity,
        fingerprint,
        cooldown_secs: DEFAULT_COOLDOWN_SECS,
        source_group_id: Some(meta.group_id),
        source_agent_id: Some(meta.agent_id),
        subject_id: Some(subject),
        preferred_agent_id: None,
        summary,
        suggested_action: action.into(),
        evidence_json,
    }
}

pub(crate) fn check_agent_tool(
    db: &Store,
    agent_id: AgentId,
    item: &Value,
    now: OffsetDateTime,
) -> Vec<AlertCandidate> {
    let Some(agent) = db.get_agent(agent_id).ok().flatten() else {
        return Vec::new();
    };
    let meta = ToolMeta {
        agent_id: agent.id,
        group_id: agent.group_id,
        agent_name: agent.name,
    };
    on_tool_call(db, &meta, item, now)
}

pub(crate) fn on_tool_call(
    db: &Store,
    meta: &ToolMeta,
    item: &Value,
    now: OffsetDateTime,
) -> Vec<AlertCandidate> {
    let kind = item["type"].as_str();
    if matches!(
        kind,
        Some("userMessage" | "agentMessage" | "reasoning" | "error" | "warning")
    ) {
        return Vec::new();
    }
    let name = item["name"]
        .as_str()
        .or_else(|| item["tool"].as_str())
        .or(kind)
        .unwrap_or("tool");
    let wb = env_num("WORKSHOP_ALERT_TOOL_ARGS_WARN_BYTES", 16_384usize);
    let hb = env_num("WORKSHOP_ALERT_TOOL_ARGS_HIGH_BYTES", 49_152usize);
    let wp = env_num("WORKSHOP_ALERT_TOOL_PREFIX_WARN", 4usize);
    let hp = env_num("WORKSHOP_ALERT_TOOL_PREFIX_HIGH", 8usize);
    let (bytes, head) = args_payload(item);
    let oversized = severity_for(bytes, wb, hb).map(|(sev, thr)| {
        let ev = json!({"tool_name": name, "args_bytes": bytes, "threshold_bytes": thr, "group_id": meta.group_id, "agent_id": meta.agent_id, "agent_name": meta.agent_name, "preview_head": head});
        let msg = format!("Agent {} called {name} with {bytes}B args (>= {thr}B)", meta.agent_name);
        build_alert(meta, AlertKind::ToolCallOversizedArgs, sev, name.into(), msg, "Inspect agent turn for inline payloads or oversized heredocs.", ev)
    });
    let prefix = normalize_prefix(name, item);
    let (count, broken) = {
        let mut map = tracker().lock().unwrap_or_else(|e| e.into_inner());
        let state = map.entry(meta.agent_id).or_default();
        if oversized.is_some() {
            state.oversized.insert(name.into());
        }
        update_streak(meta.agent_id, state, prefix.as_deref())
    };
    if let Some(fp) = broken {
        resolve_by_fingerprint(db, &fp, now, "streak_broken");
    }
    let mut out: Vec<AlertCandidate> = oversized.into_iter().collect();
    if let (Some(p), Some(n)) = (prefix, count)
        && let Some((sev, _)) = severity_for(n as usize, wp, hp)
    {
        let ev = json!({"tool_name": name, "normalized_prefix": p, "streak_count": n, "group_id": meta.group_id, "agent_id": meta.agent_id, "agent_name": meta.agent_name});
        let msg = format!("Agent {} repeated {p} {n}x consecutively", meta.agent_name);
        out.push(build_alert(
            meta,
            AlertKind::ToolCallRepeatedPrefix,
            sev,
            p,
            msg,
            "Check whether the agent is looping or retrying the same command.",
            ev,
        ));
    }
    out
}

fn update_streak(
    agent_id: AgentId,
    state: &mut AgentToolState,
    prefix: Option<&str>,
) -> (Option<u64>, Option<String>) {
    let fp = |p: &str| format!("tool_call_repeated_prefix:{agent_id}:{p}");
    let Some(next) = prefix else {
        return (None, state.streak.take().map(|(p, _)| fp(&p)));
    };
    if let Some((cur, n)) = state.streak.as_mut()
        && cur == next
    {
        *n = n.saturating_add(1);
        return (Some(*n), None);
    }
    (
        Some(1),
        state.streak.replace((next.into(), 1)).map(|(p, _)| fp(&p)),
    )
}

pub(crate) fn on_turn_end(db: &Store, agent_id: AgentId, now: OffsetDateTime, clean: bool) {
    let state = tracker()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&agent_id);
    if !clean {
        return;
    }
    let seen = state.map(|s| s.oversized).unwrap_or_default();
    let pref = format!("tool_call_oversized_args:{agent_id}:");
    for alert in db.list_firing_alerts_by_prefix(&pref).unwrap_or_default() {
        if !seen.contains(alert.subject_id.as_deref().unwrap_or_default()) {
            resolve_by_fingerprint(db, &alert.fingerprint, now, "clean_turn_end");
        }
    }
    resolve_by_prefix(
        db,
        &format!("tool_call_repeated_prefix:{agent_id}:"),
        now,
        "turn_end",
    );
}

pub(crate) fn on_agent_retire(agent_id: AgentId) {
    tracker()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&agent_id);
}
