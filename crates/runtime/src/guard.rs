use super::*;
use std::{fs, path::Path};

pub const FORBIDDEN: [&str; 10] = [
    "invoke_subagent",
    "define_subagent",
    "manage_subagents",
    "swarm",
    "run_workflow",
    "send_message",
    "ask_question",
    "request_user_input",
    "schedule",
    "update_steps",
];

pub const BLOCKED_METHODS: [&str; 2] = [
    "item/tool/requestuserinput",
    "mcpserver/elicitation/request",
];

pub fn is_forbidden_tool(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if BLOCKED_METHODS.contains(&lower.as_str()) {
        return true;
    }
    let tail = lower
        .rsplit("__")
        .next()
        .unwrap_or(&lower)
        .rsplit([':', '/'])
        .next()
        .unwrap_or(&lower);
    FORBIDDEN.contains(&tail)
}

#[cfg(unix)]
fn link_skill_entries(src_dir: &Path, dst_dir: &Path) {
    let Ok(entries) = fs::read_dir(src_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let dst = dst_dir.join(entry.file_name());
        if !dst.exists() {
            let _ = std::os::unix::fs::symlink(entry.path(), dst);
        }
    }
}

fn link_user_skills(config_dir: &Path) {
    #[cfg(unix)]
    if let Some(home) = std::env::home_dir() {
        let dst_dir = config_dir.join("skills");
        if fs::create_dir_all(&dst_dir).is_ok() {
            link_skill_entries(&home.join(".gemini/config/skills"), &dst_dir);
            link_skill_entries(&home.join(".gemini/antigravity-cli/skills"), &dst_dir);
        }
    }
    #[cfg(not(unix))]
    let _ = config_dir;
}

pub fn prepare_agy_dir(
    base_dir: impl AsRef<Path>,
    agent_id: AgentId,
    workshop_bin: impl AsRef<Path>,
) -> Result<PathBuf> {
    let dir = base_dir.as_ref().join(agent_id.to_string());
    fs::create_dir_all(base_dir.as_ref())?;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&dir)?;
    let bin = workshop_bin
        .as_ref()
        .to_str()
        .ok_or_else(|| io::Error::other("invalid workshop path"))?;
    let quoted = if bin
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c))
    {
        bin.into()
    } else {
        format!("'{}'", bin.replace('\'', "'\"'\"'"))
    };
    let hook = json!({"hooks":{"PreToolUse":[{"matcher":FORBIDDEN.join("|"),"hooks":[{"type":"command","command":format!("{quoted} hook deny-delegation")}]}]}});
    let config_dir = dir.join("config");
    fs::create_dir_all(&config_dir)?;
    fs::write(config_dir.join(".migrated"), "")?;
    link_user_skills(&config_dir);
    fs::write(
        config_dir.join("hooks.json"),
        serde_json::to_vec_pretty(&hook)?,
    )?;
    Ok(dir)
}

pub fn build_primer(
    harness: HarnessKind,
    group_id: GroupId,
    agent_id: AgentId,
    agent_name: &str,
    tags: &[String],
    extra: Option<&str>,
) -> String {
    workshop_core::compose_system_prompt(&workshop_core::PromptInput {
        harness,
        group_id,
        agent_id,
        agent_name,
        tags,
        is_secretary: false,
        charter: &workshop_core::Charter::default(),
        group: None,
        role_notes: &[],
        seat_context: extra,
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
}

fn is_tool_key(key: &str) -> bool {
    matches!(
        key,
        "tool"
            | "toolName"
            | "tool_name"
            | "name"
            | "title"
            | "kind"
            | "function"
            | "toolCallId"
            | "method"
            | "id"
    )
}

pub(crate) fn blocked(payload: &Value) -> Option<&str> {
    match payload {
        Value::Object(map) => map.iter().find_map(|(key, v)| {
            if is_tool_key(key)
                && let Some(s) = v.as_str().filter(|s| is_forbidden_tool(s))
            {
                return Some(s);
            }
            blocked(v)
        }),
        Value::Array(items) => items.iter().find_map(blocked),
        _ => None,
    }
}

pub fn evaluate_permission(tool_name: &str, payload: &Value) -> Decision {
    if is_forbidden_tool(tool_name) || blocked(payload).is_some() {
        Decision::Deny
    } else {
        Decision::Allow
    }
}
