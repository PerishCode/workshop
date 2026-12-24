use super::*;
pub(crate) use guidance::record_tool;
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

pub(crate) fn enforce_leaf_template(
    db: &Store,
    template_id: Option<TemplateId>,
    tags: &[String],
) -> Api<()> {
    if tags
        .iter()
        .any(|t| t == SYSTEM_LEADER || t.starts_with("secretary:"))
    {
        return Ok(());
    }
    let Some(tid) = template_id else {
        return Ok(());
    };
    let Some(tpl) = db.get_template(tid)? else {
        return Ok(());
    };
    if tpl.name == "agy-neon-standard" {
        return Err(bad_request(
            "agy-neon-standard is reserved for Group Leaders and Secretary Deputies; use --template agy-standard, --template codex-sol-standard, or --template codex-standard (with --tier-reason) for leaf workers",
        ));
    }
    Ok(())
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

#[cfg(test)]
pub(super) fn resolve_template(
    db: &Store,
    _group: &Group,
    input: &Spawn,
    quota: &QuotaSnapshot,
) -> Option<String> {
    if input.template_id.is_some() || input.model.is_some() || input.harness.is_some() {
        return None;
    }
    let preferred = if input.tier == Some(Tier::Micro) {
        ["pi-light", "pi-light", "pi-light"]
    } else if matches!(
        input.task_kind,
        Some(TaskKind::Investigate | TaskKind::Verify)
    ) {
        ["pi-check", "pi-light", "agy-light"]
    } else if input.tier == Some(Tier::Light) {
        guidance::light_pool(quota)
    } else {
        guidance::standard_pool(quota)
    };
    preferred
        .into_iter()
        .find(|name| db.find_template(name).ok().flatten().is_some())
        .map(str::to_string)
}

pub(crate) fn spawn_contract(quota: &QuotaSnapshot) -> String {
    let weekly = |id: &str| {
        guidance::weekly_remaining_opt(quota, id)
            .map(|value| format!("{value:.0}"))
            .unwrap_or_else(|| "?".into())
    };
    let next = guidance::light_pool(quota)[0];
    let next_std = guidance::standard_pool(quota)[0];
    let hint = guidance::routing_hint(quota, 0, 0);
    format!(
        "micro: pi-light (1x, blind grep/watch) | pi-check (1x, read-only check/verify/synthesis) | light: codex-light (gpt-6.2-sol, ~3x) ⇄ agy-light (gemini-helium-medium, ~3x) [bounded edits/verify/reasoning investigate; live 7d remaining: Codex {}% vs AGY {}%; next light: {next}] | standard: agy-standard (gemini-helium-high, ~8x) ⇄ codex-sol-standard (gpt-6.2-sol, high, ~8x) [multi-module; next standard: {next_std}] | heavy: codex-standard (gpt-6.3-astra, ~25x, heavy surgery — requires --tier-reason) | {hint}",
        weekly("codex"),
        weekly("antigravity")
    )
}

fn resolve_input_template(db: &Store, input: &Spawn) -> Option<Template> {
    if let Some(tid) = input.template_id {
        return db.get_template(tid).ok().flatten();
    }
    let key = input.template.as_deref()?;
    if let Ok(tid) = key.parse::<TemplateId>() {
        return db.get_template(tid).ok().flatten();
    }
    db.find_template(key).ok().flatten()
}

fn is_read_only_spawn(input: &Spawn) -> bool {
    !input.worktree
        && input.branch.is_none()
        && input.worktree_item.is_none()
        && input.worktree_target.is_none()
        && input.checkout_id.is_none()
}

pub(crate) fn validate_spawn_contract(db: &Store, input: &Spawn, quota: &QuotaSnapshot) -> Api<()> {
    let exempt = input
        .tags
        .iter()
        .any(|tag| tag == SYSTEM_LEADER || tag.starts_with("secretary:") || tag == "scout");
    if exempt {
        return Ok(());
    }
    let contract = spawn_contract(quota);
    let has_template = input.template_id.is_some()
        || input
            .template
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
        || input
            .model
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty());
    if !has_template {
        return Err(bad_request(&format!(
            "ordinary leaf spawns require explicit --template or --model and --task-kind. Selection contract: {contract}"
        )));
    }
    if input.task_kind.is_none() {
        return Err(bad_request(&format!(
            "ordinary leaf spawns require explicit --task-kind. Selection contract: {contract}"
        )));
    }
    let reason_ok = input
        .tier_reason
        .as_deref()
        .is_some_and(|value| value.trim().chars().count() >= 12);
    let resolved = resolve_input_template(db, input);
    let tpl_name = resolved
        .as_ref()
        .map(|tpl| tpl.name.as_str())
        .or(input.template.as_deref());
    let resolved_tier = resolved.as_ref().map(|tpl| tpl.tier);
    let codex_standard =
        tpl_name == Some("codex-standard") || input.model.as_deref() == Some("gpt-6.3-astra");
    if codex_standard && !reason_ok {
        return Err(bad_request(
            "codex-standard requires --tier-reason with at least 12 trimmed characters explaining why 3x sol / 8x helium or codex-sol-standard cannot handle it",
        ));
    }
    let is_pi_check = tpl_name == Some("pi-check");
    let micro = matches!(tpl_name, Some("pi-light" | "pi-check"))
        || input.model.as_deref() == Some("deepseek-flash")
        || input.tier == Some(Tier::Micro)
        || resolved_tier == Some(Tier::Micro);
    let light_model_only = input.template_id.is_none()
        && input.template.is_none()
        && matches!(
            input.model.as_deref(),
            Some("gpt-6.2-sol" | "gemini-helium-medium")
        );
    let light = input.tier == Some(Tier::Light)
        || matches!(tpl_name, Some("codex-light" | "agy-light"))
        || light_model_only
        || resolved_tier == Some(Tier::Light);
    let pi_check_verify =
        is_pi_check && input.task_kind == Some(TaskKind::Verify) && is_read_only_spawn(input);
    if micro
        && !pi_check_verify
        && matches!(
            input.task_kind,
            Some(TaskKind::Implement | TaskKind::Repair | TaskKind::Verify)
        )
        && !reason_ok
    {
        return Err(bad_request(
            "micro pi-light is limited to blind grep/watch and status polling (pi-check also allows read-only verify). Use ~3x codex-light (gpt-6.2-sol) or agy-light (gemini-helium-medium), or provide --tier-reason with at least 12 trimmed characters",
        ));
    }
    if input.task_kind == Some(TaskKind::Investigate) && !micro && !light && !reason_ok {
        return Err(bad_request(
            "standard or heavy investigate requires --tier-reason with at least 12 trimmed characters. Prefer workshop scout (1x pi-light), pi-check (1x read-only check/synthesis), or a light worker",
        ));
    }
    Ok(())
}

pub(crate) fn provider_id(
    input: Option<ProviderId>,
    inherited: Option<&Agent>,
) -> Option<ProviderId> {
    input.or_else(|| inherited.and_then(|agent| agent.provider_id))
}

pub(crate) fn leader_template(
    db: &Store,
    source: bool,
    sanitize_fork: bool,
    template_id: Option<TemplateId>,
    template: Option<&str>,
    model: Option<&str>,
    harness: Option<HarnessKind>,
) -> Api<(Option<TemplateId>, Option<HarnessKind>, Option<String>)> {
    let implicit_new = !source
        && template_id.is_none()
        && template.is_none()
        && model.is_none()
        && harness.is_none();
    if !sanitize_fork && !implicit_new {
        return Ok((None, None, None));
    }
    if let Some(item) = db
        .find_template("agy-neon-standard")?
        .or(db.find_template("agy-standard")?)
    {
        return Ok((Some(item.id), None, None));
    }
    if sanitize_fork {
        return Ok((
            None,
            Some(HarnessKind::Antigravity),
            Some("gemini-4-neon-high".into()),
        ));
    }
    Ok((None, None, None))
}

#[cfg(test)]
pub(super) mod tests;
