use super::*;
use std::{fs, path::PathBuf};

fn bad_request(msg: &str) -> Failure {
    Failure(StatusCode::BAD_REQUEST, msg.into())
}

pub(super) fn resumable_thread(
    db: &Store,
    group_id: GroupId,
    agent_id: AgentId,
    harness: HarnessKind,
) -> Api<String> {
    let latest =
        db.list_leases(group_id)?.into_iter().rev().find(|l| {
            l.agent_id == agent_id && l.thread_ref.as_deref().is_some_and(|s| !s.is_empty())
        });
    let Some(lease) = latest else {
        return Err(bad_request("no resumable thread for agent"));
    };
    if lease.harness != harness {
        return Err(bad_request("cannot resume thread across different harness"));
    }
    Ok(lease.thread_ref.unwrap())
}

pub(crate) fn enforce_model_policy(
    db: &Store,
    group: &Group,
    model: &str,
    tags: &[String],
) -> Api<()> {
    if !model.to_ascii_lowercase().contains("carbon-high") {
        return Ok(());
    }
    let secretary = db.get_secretary_config()?.group_id == Some(group.id)
        && tags.iter().any(|tag| tag == "system:leader");
    if secretary
        || group.has_label("research:frontier")
        || tags.iter().any(|tag| tag == "research:frontier")
    {
        return Ok(());
    }
    Err(bad_request(
        "carbon-high is restricted, use agy-neon-standard (gemini-4-neon-high) or add research:frontier",
    ))
}

pub(crate) fn leader_name(value: Option<String>) -> String {
    value
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Leader".into())
}

pub(crate) fn source_thread(db: &Store, source: Option<&(Agent, Group)>) -> Api<Option<String>> {
    Ok(source
        .and_then(|(agent, _)| agent.active_lease)
        .and_then(|id| db.get_lease(id).ok().flatten())
        .and_then(|lease| lease.thread_ref))
}

pub(crate) fn sanitize_fork(agent: Option<&Agent>, implicit: bool, labels: &[String]) -> bool {
    agent.is_some_and(|value| value.model.to_ascii_lowercase().contains("carbon-high"))
        && implicit
        && !labels.iter().any(|label| label == "research:frontier")
}

pub(crate) fn parse_parent(value: &str) -> Api<GroupId> {
    value
        .parse::<GroupId>()
        .map_err(|_| StatusCode::BAD_REQUEST.into())
}

pub(crate) fn parent_label((_, group): &(Agent, Group)) -> String {
    format!("Parent · {}", group.title)
}
pub(crate) fn fork_prompt(
    boundary: Option<&str>,
    mode: Option<&str>,
    handoff: &str,
    mission: Option<&str>,
) -> Option<String> {
    let prefix = boundary?;
    Some(match (mode, mission) {
        (Some("snapshot"), Some(mission)) => format!("{prefix}\n{handoff}\n\n{mission}"),
        (_, Some(mission)) => format!("{prefix}\n\n{mission}"),
        (Some("snapshot"), None) => format!("{prefix}\n{handoff}"),
        (_, None) => prefix.to_string(),
    })
}

pub(super) fn baseline(db: &Store, group: GroupId, agent: AgentId) -> Api<()> {
    if let Some(post) = db.list_posts(group, 0)?.last() {
        db.upsert_cursor(&Cursor {
            agent_id: agent,
            last_seq: post.seq,
            updated_at: Clock::now_utc(),
        })?;
    }
    Ok(())
}

pub(super) fn resolve_cwd(app: &App, agent: &Agent) -> Api<PathBuf> {
    if let Some(dir) = agent.effective_dir() {
        return Ok(dir.to_path_buf());
    }
    let dir = app
        .config
        .dir
        .join("groups")
        .join(agent.group_id.to_string());
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub(super) fn resolve_template(
    db: &Store,
    group: &Group,
    input: &Spawn,
    quota: &QuotaSnapshot,
) -> Option<String> {
    if input.template_id.is_some() || input.model.is_some() {
        return None;
    }
    let preferred = if group.has_label("routing:light-canary") && !group.has_label("core-business")
    {
        match input.task_kind {
            Some(TaskKind::Investigate | TaskKind::Verify) => {
                ["pi-light", "agy-light", "agy-light"]
            }
            Some(TaskKind::Implement | TaskKind::Repair) => {
                ["codex-light", "agy-light", "agy-light"]
            }
            _ => ["agy-light", "agy-light", "agy-light"],
        }
    } else {
        let remaining = |id: &str| quota_remaining(quota, id);
        if remaining("antigravity") >= remaining("codex") {
            ["agy-neon-standard", "agy-standard", "codex-standard"]
        } else {
            ["codex-standard", "agy-neon-standard", "agy-standard"]
        }
    };
    preferred
        .into_iter()
        .find(|name| db.find_template(name).ok().flatten().is_some())
        .map(str::to_string)
}

fn quota_remaining(quota: &QuotaSnapshot, id: &str) -> f64 {
    quota
        .providers
        .iter()
        .find(|provider| provider.id == id)
        .map(|provider| {
            provider
                .buckets
                .iter()
                .map(|bucket| bucket.remaining_pct)
                .fold(100.0, f64::min)
        })
        .unwrap_or(0.0)
}
