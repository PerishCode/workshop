use super::*;

pub(crate) const SPAWNED_BY_PREFIX: &str = "spawned_by:";

pub(super) fn caller_deputy(mode: &Mode, db: &Store, group_id: GroupId) -> Api<Option<Agent>> {
    let Ok(Some((lease, agent))) = mode.secretary_executive(db) else {
        return Ok(None);
    };
    if lease.group_id != group_id
        || agent.is_leader()
        || !agent.tags.iter().any(|tag| tag == "secretary:deputy")
    {
        return Ok(None);
    }
    Ok(Some(agent))
}

pub(super) fn is_owned_leaf(caller: &Agent, target: &Agent) -> bool {
    if target.is_leader() || target.tags.iter().any(|tag| tag.starts_with("secretary:")) {
        return false;
    }
    let owner = format!("{SPAWNED_BY_PREFIX}{}", caller.id);
    target.tags.iter().any(|tag| tag == &owner)
}

pub(super) fn can_manage_leaf(mode: &Mode, db: &Store, id: GroupId, target: &Agent) -> bool {
    matches!(caller_deputy(mode, db, id), Ok(Some(caller)) if is_owned_leaf(&caller, target))
}

fn light_model(model: &str) -> bool {
    matches!(
        model,
        "gpt-6.2-sol" | "gemini-helium-medium" | "deepseek-flash"
    )
}

fn light_template_name(name: &str) -> bool {
    matches!(name, "codex-light" | "agy-light" | "pi-light" | "pi-check")
}

pub(super) fn allow_spawn(db: &Store, input: &mut Spawn, deputy: &Agent) -> Api<()> {
    if input.tags.iter().any(|tag| tag.starts_with("secretary:")) {
        return Err(Failure(
            StatusCode::FORBIDDEN,
            "secretary deputy may not spawn secretary role seats".into(),
        ));
    }
    if input.task_kind != Some(TaskKind::Investigate) {
        return Err(Failure(
            StatusCode::FORBIDDEN,
            "secretary deputy may only spawn investigate read-only leaves".into(),
        ));
    }
    if input.worktree
        || input.branch.is_some()
        || input.worktree_item.is_some()
        || input.worktree_target.is_some()
        || input.checkout_id.is_some()
    {
        return Err(Failure(
            StatusCode::FORBIDDEN,
            "secretary deputy may only spawn leaves without a worktree or checkout".into(),
        ));
    }
    if let Some(name) = input.template.as_deref()
        && !light_template_name(name)
        && name.parse::<TemplateId>().is_err()
    {
        return Err(Failure(
            StatusCode::FORBIDDEN,
            "secretary deputy may only spawn light or micro templates".into(),
        ));
    }
    let tpl = find_template(db, input.template_id, input.template.as_deref())?;
    if let Some(ref t) = tpl
        && (t.name == "agy-neon-standard" || !matches!(t.tier, Tier::Light | Tier::Micro))
    {
        return Err(Failure(
            StatusCode::FORBIDDEN,
            "secretary deputy may only spawn light or micro templates".into(),
        ));
    }
    if let Some(tier) = input.tier
        && !matches!(tier, Tier::Light | Tier::Micro)
    {
        return Err(Failure(
            StatusCode::FORBIDDEN,
            "secretary deputy may only spawn light or micro tier leaves".into(),
        ));
    }
    if tpl.is_none()
        && !input.template.as_deref().is_some_and(light_template_name)
        && !input.model.as_deref().is_some_and(light_model)
    {
        return Err(Failure(
            StatusCode::FORBIDDEN,
            "secretary deputy must specify a light or micro template or model".into(),
        ));
    }
    if let Some(model) = input.model.as_deref()
        && !light_model(model)
    {
        return Err(Failure(
            StatusCode::FORBIDDEN,
            "secretary deputy may only spawn light or micro models".into(),
        ));
    }
    if input.tags.iter().any(|tag| tag == "scout")
        && !input.tags.iter().any(|tag| tag == "read-only")
    {
        return Err(Failure(
            StatusCode::FORBIDDEN,
            "scout spawns must include the read-only tag".into(),
        ));
    }
    input.tags.retain(|tag| !tag.starts_with(SPAWNED_BY_PREFIX));
    if !input.tags.iter().any(|tag| tag == "read-only") {
        input.tags.push("read-only".into());
    }
    input.tags.push(format!("{SPAWNED_BY_PREFIX}{}", deputy.id));
    Ok(())
}
