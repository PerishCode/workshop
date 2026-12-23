use super::*;
use std::path::PathBuf;
pub(crate) mod deputy;
pub(crate) mod guidance;
mod manage;
pub(crate) mod prune;
pub(crate) mod rename;
pub(crate) mod routing;
pub(in crate::routes) mod worktree;
pub use manage::{Delivery, cancel, deliver_prompt, prompt, rebind, retire, stop, tags};
pub(crate) struct Bound {
    pub agent: Agent,
    pub lease: Lease,
    pub token: String,
}
pub(super) struct AgentSpec {
    pub name: String,
    pub system_tag: &'static str,
    pub tags: Vec<String>,
    pub template_id: Option<TemplateId>,
    pub template: Option<String>,
    pub provider_id: Option<ProviderId>,
    pub provider: Option<String>,
    pub harness: Option<HarnessKind>,
    pub tier: Option<Tier>,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    pub context: Option<String>,
    pub cwd: Option<PathBuf>,
    pub repo_root: Option<PathBuf>,
    pub base_branch: Option<String>,
    pub fallback_default: bool,
}
pub(super) fn find_template(
    db: &Store,
    id: Option<TemplateId>,
    key: Option<&str>,
) -> Api<Option<Template>> {
    if let Some(tid) = id {
        return Ok(Some(db.get_template(tid)?.ok_or(StatusCode::NOT_FOUND)?));
    }
    let Some(name) = key else {
        return Ok(None);
    };
    if let Ok(tid) = name.parse::<TemplateId>() {
        return Ok(Some(db.get_template(tid)?.ok_or(StatusCode::NOT_FOUND)?));
    }
    Ok(Some(db.find_template(name)?.ok_or(StatusCode::NOT_FOUND)?))
}
fn bound_turn_state(has_items: bool) -> TurnState {
    if has_items {
        TurnState::Queued
    } else {
        TurnState::Completed
    }
}
pub(super) fn build(db: &Store, group_id: GroupId, spec: AgentSpec) -> Api<Agent> {
    let tags = merge_tags(&[spec.system_tag], spec.tags)
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e.to_string()))?;
    let mut tpl = find_template(db, spec.template_id, spec.template.as_deref())?;
    if tpl.is_none() && spec.fallback_default && spec.harness.is_none() && spec.model.is_none() {
        tpl = db.list_templates()?.into_iter().next();
    }
    let harness = spec
        .harness
        .or_else(|| tpl.as_ref().map(|t| t.harness))
        .ok_or_else(|| Failure(StatusCode::BAD_REQUEST, "missing harness".into()))?;
    let model = spec
        .model
        .or_else(|| tpl.as_ref().map(|t| t.model.clone()))
        .ok_or_else(|| Failure(StatusCode::BAD_REQUEST, "missing model".into()))?;
    harness
        .validate_model(&model)
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e.into()))?;
    let tier = spec
        .tier
        .or_else(|| tpl.as_ref().map(|t| t.tier))
        .unwrap_or(Tier::Standard);
    let effort = spec
        .effort
        .or_else(|| tpl.as_ref().map(|t| t.effort))
        .unwrap_or(Effort::Medium);
    let context = spec.context.or_else(|| {
        tpl.as_ref()
            .map(|t| t.context.clone())
            .filter(|s| !s.is_empty())
    });
    let explicit_provider =
        template::provider::resolve(db, spec.provider_id, spec.provider.as_deref(), harness)?;
    let inherited_provider = match tpl.as_ref().and_then(|t| t.provider_id) {
        Some(pid) => template::provider::resolve(db, Some(pid), None, harness)?,
        None => None,
    };
    let provider_id = explicit_provider.or(inherited_provider);
    Ok(Agent {
        id: AgentId::new(),
        group_id,
        template_id: tpl.as_ref().map(|t| t.id),
        provider_id,
        name: spec.name,
        tags,
        harness,
        tier,
        model,
        effort,
        context,
        cwd: spec.cwd,
        repo_root: spec.repo_root,
        base_branch: spec.base_branch,
        worktree_path: None,
        branch: None,
        active_lease: None,
        turn_state: TurnState::Completed,
        created_at: Clock::now_utc(),
        retired_at: None,
        retire_reason: None,
    })
}
#[derive(Default, Deserialize)]
pub struct ListQuery {
    status: Option<String>,
    include_retired: Option<bool>,
    #[serde(flatten)]
    page: PageQuery,
}
pub async fn list(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Query(q): Query<ListQuery>,
) -> Api {
    let db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    let mut items = db.list_agents(id)?;
    match q.status.as_deref() {
        Some("active") => items.retain(|a| !a.is_retired()),
        Some("retired") => items.retain(Agent::is_retired),
        Some("all") => {}
        Some(_) => return Err(StatusCode::BAD_REQUEST.into()),
        None if !q.include_retired.unwrap_or(false) => items.retain(|a| !a.is_retired()),
        None => {}
    }
    crate::routes::system::page::agents_response(items, &q.page)
}
#[derive(Clone, Deserialize)]
pub struct Spawn {
    template_id: Option<TemplateId>,
    template: Option<String>,
    provider_id: Option<ProviderId>,
    provider: Option<String>,
    name: String,
    #[serde(default)]
    tags: Vec<String>,
    harness: Option<HarnessKind>,
    tier: Option<Tier>,
    model: Option<String>,
    effort: Option<Effort>,
    #[serde(default, alias = "primer")]
    context: Option<String>,
    cwd: Option<PathBuf>,
    repo_root: Option<PathBuf>,
    base_branch: Option<String>,
    #[serde(default)]
    worktree: bool,
    #[serde(alias = "worktree_branch")]
    branch: Option<String>,
    worktree_item: Option<String>,
    worktree_target: Option<String>,
    item_id: Option<ItemId>,
    checkout_id: Option<CheckoutId>,
    task_kind: Option<TaskKind>,
    #[serde(default)]
    tier_reason: Option<String>,
}
fn routing_warning(input: &Spawn, group: &Group, tier: Tier) -> Option<String> {
    if !group.has_label("routing:light-canary") || group.has_label("core-business") {
        return None;
    }
    if matches!(tier, Tier::Standard | Tier::Heavy)
        || (input.model.is_some() && input.template_id.is_none() && input.template.is_none())
    {
        return Some(
            input
                .tier_reason
                .clone()
                .unwrap_or_else(|| "explicit high-tier or bare model in light canary".into()),
        );
    }
    None
}

pub async fn spawn(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(mut input): Json<Spawn>,
) -> Api<(StatusCode, Json<Value>)> {
    let quota = app.quota.snapshot().await;
    let (mut a, linked_item, linked_checkout, repos, item_key, warn, hint) = {
        let mut db = app.db.lock().await;
        let scout = input.task_kind == Some(TaskKind::Investigate)
            && input.template.as_deref() == Some("pi-light")
            && !input.worktree
            && input.tags.iter().any(|tag| tag == "scout")
            && input.tags.iter().any(|tag| tag == "read-only")
            && matches!(
                mode.secretary_member(&db),
                Ok(Some((_, group))) if group.id == id
            );
        if !scout {
            if let Some(deputy) = deputy::caller_deputy(&mode, &db, id)? {
                deputy::allow_spawn(&db, &mut input, &deputy)?;
            } else {
                mode.operator_or_leader(&db, id)?;
            }
        }
        crate::routes::group::ensure_active(&db, id)?;
        let group = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
        if input.name.trim().is_empty() || is_reserved_agent_name(&input.name) {
            return Err(StatusCode::BAD_REQUEST.into());
        }
        routing::validate_spawn_contract(&db, &input, &quota)?;
        if db
            .list_agents(id)?
            .iter()
            .any(|a| !a.is_retired() && a.name == input.name)
        {
            return Err(StatusCode::CONFLICT.into());
        }
        let template = input.template.clone();
        let warning_input = input.clone();
        let mut a = build(
            &db,
            id,
            AgentSpec {
                name: input.name,
                system_tag: SYSTEM_WORKER,
                tags: input.tags,
                template_id: input.template_id,
                template,
                provider_id: input.provider_id,
                provider: input.provider,
                harness: input.harness,
                tier: input.tier,
                model: input.model,
                effort: input.effort,
                context: input.context,
                cwd: input.cwd,
                repo_root: input.repo_root,
                base_branch: input.base_branch,
                fallback_default: false,
            },
        )?;
        routing::enforce_leaf_template(&db, a.template_id, &a.tags)?;
        routing::enforce_model_policy(&db, &group, &a.model, &a.tags)?;
        let routing_warning = routing_warning(&warning_input, &group, a.tier);
        let (li, lc) = project::inherit_spawn(&db, id, &mut a, input.item_id, input.checkout_id)?;
        let repos = db.ensure_project(id)?.repos;
        let item_key = li
            .and_then(|iid| db.get_item(iid).ok().flatten())
            .map(|it| it.key);
        let hint = guidance::group_routing_hint(&db, id, &quota);
        (a, li, lc, repos, item_key, routing_warning, hint)
    };
    let wt_req = worktree::Request {
        worktree: input.worktree,
        branch: input.branch,
        item: input.worktree_item,
        target: input.worktree_target,
    };
    if a.worktree_path.is_some() && wt_req.requested() {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "cannot combine checkout inheritance with worktree request".into(),
        ));
    }
    let created_checkout =
        worktree::open_for_agent(&mut a, &repos, item_key.as_deref(), linked_item, wt_req).await?;
    let _operation = app.operation(a.id).await?;
    {
        let db = app.db.lock().await;
        db.create_agent(&a)?;
        routing::baseline(&db, id, a.id)?;
    }
    let bound = bind(&app, a).await?;
    let checkout = if let Some(ref checkout) = created_checkout {
        let db = app.db.lock().await;
        worktree::persist(&app, &db, id, checkout, linked_item)?;
        if linked_item.is_some() {
            project::link_spawn(&app, &db, id, bound.agent.id, linked_item, None)?;
        }
        Some(checkout.clone())
    } else if let Some(cid) = linked_checkout {
        let db = app.db.lock().await;
        project::link_spawn(&app, &db, id, bound.agent.id, linked_item, Some(cid))?;
        db.get_checkout(cid)?
    } else {
        if linked_item.is_some() {
            let db = app.db.lock().await;
            project::link_spawn(&app, &db, id, bound.agent.id, linked_item, None)?;
        }
        None
    };
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "agent": bound.agent,
            "lease": bound.lease,
            "lease_token": bound.token,
            "checkout": checkout,
            "routing_warning": warn,
            "routing_hint": hint,
        })),
    ))
}

fn l2_hint(parent: Group, parent_id: GroupId) -> crate::bridge::HierarchyHint {
    crate::bridge::HierarchyHint::L2Leader {
        parent_title: parent.title,
        parent_id,
    }
}

pub(super) async fn bind(app: &App, a: Agent) -> Api<Bound> {
    bind_resume(app, a, None).await
}

pub(super) fn load_codex_provider(
    app: &App,
    db: &Store,
    agent: &Agent,
) -> Api<Option<workshop_runtime::CodexProvider>> {
    let Some(pid) = agent.provider_id else {
        return Ok(None);
    };
    let provider = db.get_provider(pid)?.ok_or_else(|| {
        Failure(
            StatusCode::BAD_REQUEST,
            "provider credentials missing".into(),
        )
    })?;
    if provider.harness != agent.harness {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "provider harness mismatch".into(),
        ));
    }
    let api_key = template::secret::get(&app.config.dir, pid)?
        .filter(|key| !key.trim().is_empty())
        .ok_or_else(|| {
            Failure(
                StatusCode::BAD_REQUEST,
                "provider credentials missing".into(),
            )
        })?;
    Ok(Some(workshop_runtime::CodexProvider {
        base_url: provider.base_url,
        wire_api: provider.wire_api,
        api_key,
        home_dir: app.config.dir.join("runtime/codex").join(pid.to_string()),
    }))
}

pub(crate) async fn bind_resume(app: &App, mut a: Agent, thread_ref: Option<String>) -> Api<Bound> {
    let root = routing::resolve_cwd(app, &a)?;
    a.turn_state = bound_turn_state(app.inbox.has_items(a.id));
    let mut db = app.db.lock().await;
    let provider = load_codex_provider(app, &db, &a)?;
    let feedback_enabled = db
        .get_feedback_config()?
        .group_id
        .is_some_and(|gid| gid != a.group_id);
    let group = db.get_group(a.group_id)?.ok_or(StatusCode::NOT_FOUND)?;
    let is_secretary = !group.is_child() && db.get_secretary_config()?.group_id == Some(group.id);
    let hierarchy = if group.is_child() {
        let parent_id = group.parent_group_id.ok_or(StatusCode::NOT_FOUND)?;
        let parent = db.get_group(parent_id)?.ok_or(StatusCode::NOT_FOUND)?;
        if a.is_leader() {
            l2_hint(parent, parent_id)
        } else {
            crate::bridge::HierarchyHint::None
        }
    } else if a.is_leader() {
        if is_secretary {
            crate::bridge::HierarchyHint::Secretary
        } else {
            crate::bridge::HierarchyHint::L1Leader
        }
    } else {
        crate::bridge::HierarchyHint::None
    };
    let leader_name = group
        .leader_agent_id
        .and_then(|id| db.get_agent(id).ok().flatten())
        .filter(|agent| !agent.is_retired())
        .map(|agent| agent.name);
    let charter = db.get_charter()?;
    let notes = crate::bridge::role_notes(feedback_enabled, &hierarchy);
    let note_refs: Vec<&str> = notes.iter().map(String::as_str).collect();
    let system_prompt = workshop_core::compose_system_prompt(&workshop_core::PromptInput {
        harness: a.harness,
        group_id: a.group_id,
        agent_id: a.id,
        agent_name: &a.name,
        tags: &a.tags,
        is_secretary,
        charter: &charter,
        group: Some(workshop_core::PromptGroup {
            title: &group.title,
            scope: group.scope.as_deref(),
            bylaws: group.goal.as_deref(),
            rev: group.bylaws_rev,
            leader_name: leader_name.as_deref(),
        }),
        role_notes: &note_refs,
        seat_context: a.context.as_deref(),
    });
    let id = LeaseId::new();
    let token = format!("{id}.{}", auth::random());
    let mut lease = db.issue_lease(Lease {
        id,
        agent_id: a.id,
        group_id: a.group_id,
        generation: 0,
        harness: a.harness,
        model: a.model.clone(),
        token_hash: auth::hash(&token),
        thread_ref,
        charter_rev: charter.rev,
        bylaws_rev: group.bylaws_rev,
        active: true,
        started_at: Clock::now_utc(),
        ended_at: None,
    })?;
    a.active_lease = Some(id);
    db.update_agent(&a)?;
    drop(db);
    let result = app
        .bridge
        .spawn_agent(
            &a,
            &lease,
            &token,
            &root,
            provider,
            feedback_enabled,
            hierarchy,
            system_prompt,
        )
        .await;
    let mut db = app.db.lock().await;
    match result {
        Ok(thread) => lease.thread_ref = Some(thread),
        Err(error) => {
            pump::retire(app, &mut db, id, true)?;
            return Err(error);
        }
    }
    if db.get_lease(lease.id)?.is_none_or(|l| !l.active) {
        return Err(Failure(
            StatusCode::BAD_GATEWAY,
            "agent exited during startup".into(),
        ));
    }
    match db.update_lease(&lease) {
        Ok(()) => {}
        Err(workshop_store::Error::Domain(CoreError::Stale)) => {
            return Err(Failure(
                StatusCode::BAD_GATEWAY,
                "agent exited during startup".into(),
            ));
        }
        Err(err) => return Err(err.into()),
    }
    lease.token_hash.clear();
    a = agent(&db, a.group_id, a.id)?;
    app.emit(&db, Some(a.group_id), EventPayload::AgentChanged(a.clone()))?;
    app.emit(
        &db,
        Some(a.group_id),
        EventPayload::LeaseChanged(lease.clone()),
    )?;
    Ok(Bound {
        agent: a,
        lease,
        token,
    })
}

#[cfg(test)]
mod tests {
    use super::bound_turn_state;
    use workshop_core::TurnState;

    #[test]
    fn bound_turn_state_matches_inbox() {
        assert_eq!(bound_turn_state(false), TurnState::Completed);
        assert_eq!(bound_turn_state(true), TurnState::Queued);
    }
}
