use super::*;
use std::{fs, path::PathBuf};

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
            Some(TaskKind::Investigate | TaskKind::Verify) => ["pi-light", "agy-light"],
            Some(TaskKind::Implement | TaskKind::Repair) => ["codex-light", "agy-light"],
            _ => ["agy-light", "agy-light"],
        }
    } else {
        let remaining = |id: &str| quota_remaining(quota, id);
        if remaining("antigravity") >= remaining("codex") {
            ["agy-standard", "codex-standard"]
        } else {
            ["codex-standard", "agy-standard"]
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
