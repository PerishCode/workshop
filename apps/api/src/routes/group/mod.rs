use super::{agent as agents, *};
use crate::routes::agent::routing;
use std::path::PathBuf;
fn visible_groups(mode: &Mode, db: &Store, lease: &Lease) -> Api<Vec<Group>> {
    let group = db.get_group(lease.group_id)?.ok_or(StatusCode::NOT_FOUND)?;
    if mode.is_secretary_for_l1(db, &group)? || mode.secretary_member(db).is_ok() {
        return Ok(db
            .list_groups()?
            .into_iter()
            .filter(|g| !g.is_child() || g.parent_group_id == Some(lease.group_id))
            .filter(|g| !g.is_retired())
            .collect());
    }
    let leader = db.get_agent(lease.agent_id)?.is_some_and(|a| a.is_leader());
    if leader && !group.is_child() {
        return Ok(std::iter::once(group)
            .chain(db.list_child_groups(lease.group_id)?)
            .collect());
    }
    Ok(vec![group])
}
mod brief;
pub(crate) mod charter;
pub mod hierarchy;
pub mod hint;
pub mod pulse;
pub(crate) mod retire;
pub mod secretary;
use crate::routes::system::page::stamp as rfc3339;
pub mod signal;
pub mod wakes;
pub use retire::retire;
pub(crate) fn ensure_active(db: &Store, id: GroupId) -> Api<Group> {
    let group = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if group.is_retired() {
        return Err(Failure(StatusCode::CONFLICT, "group is retired".into()));
    }
    Ok(group)
}
pub(crate) fn reset_human_hint(app: &App, db: &Store, id: GroupId) -> Api<()> {
    let Some(mut group) = db.get_group(id)? else {
        return Ok(());
    };
    if group.hint_consecutive == 0 && !group.hint_until_human {
        return Ok(());
    }
    group.hint_consecutive = 0;
    group.hint_until_human = false;
    group.updated_at = Clock::now_utc();
    db.update_group(&group)?;
    app.emit(db, Some(id), EventPayload::GroupChanged(group))?;
    Ok(())
}
#[derive(Default, Deserialize)]
pub struct ListQuery {
    status: Option<String>,
    parent_id: Option<String>,
    label: Option<String>,
    #[serde(flatten)]
    page: PageQuery,
}
pub async fn list(State(app): State<App>, mode: Mode, Query(q): Query<ListQuery>) -> Api {
    let db = app.db.lock().await;
    let lease = mode.lease(&db)?;
    let mut items = match lease.as_ref() {
        None => db.list_groups()?,
        Some(l) => visible_groups(&mode, &db, l)?,
    };
    if let Some(parent) = q.parent_id.as_deref() {
        let p = (parent != "root")
            .then(|| routing::parse_parent(parent))
            .transpose()?;
        items.retain(|g| g.parent_group_id == p);
    }
    if let Some(raw) = q.label.as_deref() {
        let label = normalize_label(raw).map_err(|e| Failure(StatusCode::BAD_REQUEST, e))?;
        items.retain(|g| g.has_label(&label));
    }
    match q.status.as_deref() {
        None | Some("all") => {}
        Some("active") => items.retain(|g| !g.is_retired()),
        Some("retired") => items.retain(Group::is_retired),
        Some(_) => return Err(StatusCode::BAD_REQUEST.into()),
    }
    crate::routes::system::page::groups_response(items, &q.page)
}
#[derive(Deserialize)]
pub struct Create {
    title: String,
    goal: Option<String>,
    scope: Option<String>,
    bylaws: Option<String>,
    leader_name: Option<String>,
    template_id: Option<TemplateId>,
    template: Option<String>,
    provider_id: Option<ProviderId>,
    provider: Option<String>,
    harness: Option<HarnessKind>,
    tier: Option<Tier>,
    model: Option<String>,
    effort: Option<Effort>,
    #[serde(default, alias = "primer")]
    context: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    labels: Vec<String>,
    cwd: Option<PathBuf>,
    repo_root: Option<PathBuf>,
    base_branch: Option<String>,
    #[serde(default)]
    worktree: bool,
    #[serde(alias = "worktree_branch")]
    branch: Option<String>,
    worktree_item: Option<String>,
    worktree_target: Option<String>,
    parent_group_id: Option<GroupId>,
    prompt: Option<String>,
    #[serde(default)]
    fork_from_agent_id: Option<AgentId>,
    #[serde(default)]
    wake: Option<bool>,
}
pub async fn create(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<Create>,
) -> Api<(StatusCode, Json<Value>)> {
    let (caller, secretary) = {
        let db = app.db.lock().await;
        match mode.secretary_leader(&db) {
            Ok(Some(value)) => (Some(value), true),
            _ => (mode.l1_leader(&db)?, false),
        }
    };
    let source = if let Some(source_id) = input.fork_from_agent_id {
        let db = app.db.lock().await;
        let source = db
            .get_agent(source_id)?
            .filter(|a| !a.is_retired())
            .ok_or(StatusCode::NOT_FOUND)?;
        let source_group = db
            .get_group(source.group_id)?
            .filter(|g| !g.is_retired())
            .ok_or(StatusCode::NOT_FOUND)?;
        mode.read_scope(&db, source_group.id)?;
        if caller.is_none() && !matches!(mode, Mode::Operator) {
            return Err(StatusCode::FORBIDDEN.into());
        }
        Some((source, source_group))
    } else {
        None
    };
    let parent_group_id = input.parent_group_id.or_else(|| {
        (!secretary)
            .then(|| caller.as_ref().map(|(_, g)| g.id))
            .flatten()
    });
    if let Some(pid) = parent_group_id {
        if caller.as_ref().is_some_and(|(_, g)| g.id != pid) {
            return Err(StatusCode::FORBIDDEN.into());
        }
        let db = app.db.lock().await;
        let parent = ensure_active(&db, pid)?;
        if parent.is_child() {
            return Err(Failure(
                StatusCode::BAD_REQUEST,
                "parent group is already a child".into(),
            ));
        }
    } else if caller.is_some() && !secretary {
        return Err(StatusCode::FORBIDDEN.into());
    }
    let labels =
        normalize_labels(input.labels.clone()).map_err(|e| Failure(StatusCode::BAD_REQUEST, e))?;
    let now = Clock::now_utc();
    let group_id = GroupId::new();
    let inherited = source.as_ref().map(|(agent, _)| agent);
    let sanitize_fork = crate::routes::agent::routing::sanitize_fork(
        inherited,
        input.template_id.is_none() && input.template.is_none() && input.model.is_none(),
        &labels,
    );
    let source_thread =
        crate::routes::agent::routing::source_thread(&*app.db.lock().await, source.as_ref())?;
    let handoff = if let Some((_, group)) = source.as_ref() {
        let db = app.db.lock().await;
        let turns = db.list_turns_page(group.id, None, None, None, 3)?.items;
        let materials = db.list_materials(group.id)?;
        let mut text = String::from("Warm Context Handoff\nSource scope/title: ");
        text.push_str(group.scope.as_deref().unwrap_or(""));
        text.push_str(" / ");
        text.push_str(&group.title);
        for turn in turns {
            text.push_str("\nTurn: ");
            text.push_str(&turn.output.chars().take(700).collect::<String>());
        }
        text.push_str("\nMaterials: ");
        for material in materials.iter().take(20) {
            text.push_str(&format!(
                "{} ({:?}) {}, ",
                material.name, material.kind, material.id
            ));
        }
        text.chars().take(3900).collect()
    } else {
        String::new()
    };
    let fork_mode = source.as_ref().map(|(agent, _)| match agent.harness {
        HarnessKind::Antigravity => "snapshot",
        _ => "native",
    });
    let boundary = source.as_ref().map(|(agent, group)| format!("<workshop-system event=\"session_forked\" source_group_id=\"{}\" source_agent_id=\"{}\" fork_mode=\"{}\">You have been spun out as the Leader of a brand-new independent Group ({}: {}). Inherited history/context is read-only background reference for code topology and domain context ONLY. NEVER modify, push, cancel, or write back to the parent/source group's in-flight tasks, PRs, board, or worktrees. Follow only this new Group's bylaws and current mission.</workshop-system>", group.id, agent.id, fork_mode.unwrap_or("snapshot"), group_id, input.title));
    let fork_context = boundary.as_ref().map(|text| {
        format!(
            "{text}\n<workshop-fork-thread>{}</workshop-fork-thread>",
            source_thread.as_deref().unwrap_or("")
        )
    });
    let prompt = if source.is_some() && input.wake != Some(false) {
        crate::routes::agent::routing::fork_prompt(
            boundary.as_deref(),
            fork_mode,
            &handoff,
            input.prompt.as_deref(),
        )
    } else {
        input.prompt.clone()
    };
    let inherited_template = input
        .template_id
        .or_else(|| inherited.and_then(|a| a.template_id));
    let inherited_context = match (input.context, fork_context) {
        (Some(context), Some(marker)) => Some(format!("{context}\n{marker}")),
        (Some(context), None) => Some(context),
        (None, Some(marker)) => Some(marker),
        (None, None) => inherited.and_then(|a| a.context.clone()),
    };
    let fork_cwd = if source.is_some() && input.cwd.is_none() && input.repo_root.is_none() {
        let path = app
            .config
            .dir
            .join("groups")
            .join(group_id.to_string())
            .join("workspace");
        std::fs::create_dir_all(&path)?;
        Some(path)
    } else {
        input.cwd.clone()
    };
    let mut leader = {
        let db = app.db.lock().await;
        let (tpl_override, harness_override, model_override) = routing::leader_template(
            &db,
            source.is_some(),
            sanitize_fork,
            input.template_id,
            input.template.as_deref(),
            input.model.as_deref(),
            input.harness,
        )?;
        let use_override = sanitize_fork || tpl_override.is_some() || model_override.is_some();
        let template_id = if use_override {
            tpl_override
        } else {
            inherited_template
        };
        let model = if use_override {
            model_override
        } else {
            input.model.or_else(|| inherited.map(|a| a.model.clone()))
        };
        let harness = input.harness.or(harness_override).or_else(|| {
            (!use_override)
                .then(|| inherited.map(|a| a.harness))
                .flatten()
        });
        let tier = input
            .tier
            .or_else(|| (!use_override).then(|| inherited.map(|a| a.tier)).flatten());
        let effort = input.effort.or_else(|| {
            (!use_override)
                .then(|| inherited.map(|a| a.effort))
                .flatten()
        });
        agents::build(
            &db,
            group_id,
            agents::AgentSpec {
                name: crate::routes::agent::routing::leader_name(input.leader_name),
                system_tag: SYSTEM_LEADER,
                tags: input.tags,
                template_id,
                template: if use_override { None } else { input.template },
                provider_id: routing::provider_id(input.provider_id, inherited),
                provider: input.provider,
                harness,
                tier,
                model,
                effort,
                context: inherited_context,
                cwd: fork_cwd,
                repo_root: input.repo_root,
                base_branch: input.base_branch,
                fallback_default: true,
            },
        )?
    };
    let leader_checkout = agents::worktree::open_for_agent(
        &mut leader,
        &[],
        None,
        None,
        agents::worktree::Request {
            worktree: input.worktree,
            branch: input.branch,
            item: input.worktree_item,
            target: input.worktree_target,
        },
    )
    .await?;
    let scope =
        clean_scope(input.scope.as_deref().unwrap_or("")).map_err(|_| StatusCode::BAD_REQUEST)?;
    let bylaws = clean_bylaws(
        input
            .bylaws
            .as_deref()
            .or(input.goal.as_deref())
            .unwrap_or(""),
    )
    .map_err(|_| StatusCode::BAD_REQUEST)?;
    let bylaws_rev = u64::from(scope.is_some() || bylaws.is_some());
    let g = Group {
        id: group_id,
        title: input.title,
        parent_group_id,
        goal: bylaws,
        scope,
        bylaws_rev,
        labels,
        leader_agent_id: Some(leader.id),
        status: GroupStatus::Active,
        sort_order: None,
        retired_at: None,
        retire_reason: None,
        hint_muted: false,
        hint_until_human: false,
        hint_snoozed_until: None,
        hint_interval_mins: None,
        hint_consecutive: 0,
        last_hint_at: None,
        created_at: now,
        updated_at: now,
    };
    routing::enforce_model_policy(&*app.db.lock().await, &g, &leader.model, &leader.tags)?;
    let _operation = app.operation(leader.id).await?;
    {
        let db = app.db.lock().await;
        db.create_group(&g)?;
        db.create_agent(&leader)?;
    }
    let bound = match agents::bind(&app, leader).await {
        Ok(bound) => bound,
        Err(error) => {
            let _ = app.db.lock().await.delete_group(g.id);
            return Err(error);
        }
    };
    let project = {
        let mut db = app.db.lock().await;
        if let Some(ref checkout) = leader_checkout {
            agents::worktree::persist(&app, &db, g.id, checkout, None)?;
        }
        let project = db.ensure_project(g.id)?;
        app.emit(&db, Some(g.id), EventPayload::GroupChanged(g.clone()))?;
        app.emit(
            &db,
            Some(g.id),
            EventPayload::ProjectChanged(project.clone()),
        )?;
        if let Some((_, parent)) = caller.as_ref() {
            crate::routes::board::system_post(
                &app,
                &mut db,
                parent.id,
                "child_created",
                format!("Child {} ({}) created", g.title, g.id),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            )?;
        }
        project
    };
    drop(_operation);
    if input.wake.unwrap_or(prompt.is_some()) {
        if let Some(prompt) = prompt.filter(|p| !p.trim().is_empty()) {
            let origin = if caller.is_some() {
                TurnOrigin::Board
            } else {
                TurnOrigin::Human
            };
            let source_label = caller
                .as_ref()
                .map(crate::routes::agent::routing::parent_label);
            let delivery = agents::Delivery {
                wire: prompt.clone(),
                display: prompt,
                origin,
                source_label,
                source_ref: None,
                trigger_task_id: None,
                steer: false,
            };
            agents::deliver_prompt(&app, g.id, bound.agent.id, delivery).await?;
        }
    }
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "group": g,
            "project": project,
            "leader": bound.agent,
            "lease": bound.lease,
            "lease_token": bound.token,
            "fork": source.as_ref().map(|(agent, group)| json!({
                "source_group_id": group.id,
                "source_agent_id": agent.id,
                "fork_mode": fork_mode.unwrap_or("snapshot"),
            })),
        })),
    ))
}
#[derive(Default, Deserialize)]
pub struct ShowQuery {
    turns_limit: Option<usize>,
    posts_limit: Option<usize>,
    #[serde(default)]
    brief: bool,
    #[serde(default)]
    slim: bool,
    #[serde(default)]
    include_materials: bool,
    #[serde(default)]
    include_retired: bool,
    full: Option<bool>,
}
pub async fn show(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Query(q): Query<ShowQuery>,
) -> Api {
    let db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    let compact = q.full == Some(false);
    if q.brief || compact {
        return brief::show(
            &db,
            id,
            q.posts_limit,
            q.turns_limit,
            !q.brief,
            compact,
            q.include_retired,
        );
    }
    let turns = db.list_turns_page(id, None, None, None, q.turns_limit.unwrap_or(20).min(100))?;
    let posts = db.list_posts_page(id, None, None, q.posts_limit.unwrap_or(50).min(200))?;
    let leases: Vec<Lease> = db
        .list_leases(id)?
        .into_iter()
        .map(|mut l| {
            l.token_hash.clear();
            l
        })
        .filter(|l| q.full == Some(true) || !q.slim || l.active)
        .collect();
    let all_agents = db.list_agents(id)?;
    let retired_agent_count = all_agents.iter().filter(|a| a.is_retired()).count();
    let agents: Vec<Agent> = all_agents
        .into_iter()
        .filter(|a| q.include_retired || !a.is_retired())
        .collect();
    let materials = brief::materials(&db, id, q.slim, q.full == Some(true), q.include_materials)?;
    let mut group = serde_json::to_value(db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?).unwrap();
    group["last_human_at"] = db
        .group_last_human_at(id)?
        .map(rfc3339)
        .map_or(Value::Null, |value| json!(value));
    Ok(Json(json!({
        "group": group, "children": db.list_child_groups(id)?, "agents": agents,
        "retired_agent_count": retired_agent_count, "leases": leases, "posts": posts.items,
        "cursors": db.list_cursors(id)?, "materials": materials, "tasks": db.list_tasks(id)?,
        "turns": turns.items, "turns_has_older": turns.has_older,
        "turns_oldest_cursor": turns.oldest_cursor, "turns_newest_cursor": turns.newest_cursor,
        "posts_has_older": posts.has_older, "posts_oldest_cursor": posts.oldest_cursor,
        "posts_newest_cursor": posts.newest_cursor,
    })))
}
