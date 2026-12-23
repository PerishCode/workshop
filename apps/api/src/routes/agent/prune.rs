use super::*;
use serde::Deserialize;

pub(crate) fn is_ephemeral_leaf(agent: &Agent) -> bool {
    !agent.is_retired()
        && !agent.is_leader()
        && agent.is_worker()
        && !agent
            .tags
            .iter()
            .any(|tag| tag.starts_with("secretary:") || tag == "persistent" || tag == "standing")
}

pub(crate) fn is_finished_leaf(
    db: &Store,
    inbox: &inbox::Inbox,
    agent: &Agent,
    min_idle_secs: i64,
) -> Api<bool> {
    if !is_ephemeral_leaf(agent)
        || matches!(agent.turn_state, TurnState::Started | TurnState::Streaming)
        || inbox.has_items(agent.id)
    {
        return Ok(false);
    }
    let tasks: Vec<_> = db
        .list_tasks(agent.group_id)?
        .into_iter()
        .filter(|task| task.assignee_agent_id == agent.id)
        .collect();
    let now = Clock::now_utc();
    Ok(!tasks.is_empty()
        && tasks
            .iter()
            .all(|task| matches!(task.status, TaskStatus::Settled | TaskStatus::Cancelled))
        && tasks
            .iter()
            .map(|task| now - task.updated_at)
            .min()
            .is_some_and(|age| age >= time::Duration::seconds(min_idle_secs)))
}

fn prune_checkout(
    path: std::path::PathBuf,
    base: String,
    integrated: bool,
) -> super::super::group::retire::PruneOutcome {
    super::super::group::retire::try_prune(path, base, integrated)
}

async fn run_prune(
    path: std::path::PathBuf,
    base: String,
    integrated: bool,
) -> Api<super::super::group::retire::PruneOutcome> {
    crate::routes::workspace::run(move || Ok(prune_checkout(path, base, integrated))).await
}

async fn mark_checkout(
    app: &App,
    id: GroupId,
    mut checkout: Checkout,
    head: String,
    outcome: workshop_workspace::FinishOutcome,
) -> Api<()> {
    checkout.state = CheckoutState::Retired;
    checkout.head_sha = Some(head);
    checkout.finish_outcome = Some(crate::routes::workspace::outcome_slug(outcome).into());
    checkout.updated_at = Clock::now_utc();
    let db = app.db.lock().await;
    db.update_checkout(&checkout)?;
    app.emit(&db, Some(id), EventPayload::CheckoutChanged(checkout))
}

async fn fallback_prune(path: std::path::PathBuf) -> Api<String> {
    match run_prune(path, String::new(), false).await? {
        super::super::group::retire::PruneOutcome::Retired { .. } => Ok("removed".into()),
        super::super::group::retire::PruneOutcome::Retain(reason) => {
            Ok(format!("retained: {reason}"))
        }
    }
}

async fn finish_checkout(
    app: &App,
    id: GroupId,
    checkout: Checkout,
    outcome: super::super::group::retire::PruneOutcome,
) -> Api<String> {
    match outcome {
        super::super::group::retire::PruneOutcome::Retired { head_sha, outcome } => {
            mark_checkout(app, id, checkout, head_sha, outcome).await?;
            Ok("removed".into())
        }
        super::super::group::retire::PruneOutcome::Retain(reason) => {
            Ok(format!("retained: {reason}"))
        }
    }
}

pub(crate) async fn retire_finished(
    app: &App,
    id: GroupId,
    aid: AgentId,
    reason: &str,
    prune_worktree: bool,
) -> Api<(Agent, String)> {
    let target = {
        let db = app.db.lock().await;
        let target = agent(&db, id, aid)?;
        if !is_ephemeral_leaf(&target) || !is_finished_leaf(&db, &app.inbox, &target, 0)? {
            return Err(Failure(
                StatusCode::CONFLICT,
                "agent is not a finished leaf".into(),
            ));
        }
        target
    };
    let _operation = app.operation(aid).await?;
    app.bridge.stop_agent(&target).await?;
    let mut action = "none".to_string();
    if prune_worktree {
        let checkouts = app
            .db
            .lock()
            .await
            .list_checkouts(id)?
            .into_iter()
            .filter(|c| c.owner_agent_id == Some(aid) && c.state != CheckoutState::Retired)
            .collect::<Vec<_>>();
        for checkout in checkouts {
            let path = checkout.worktree_path.clone();
            let base = checkout.base_branch.clone();
            let integrated = checkout.state == CheckoutState::Integrated;
            let outcome = run_prune(path, base, integrated).await?;
            action = finish_checkout(app, id, checkout, outcome).await?;
        }
        if action == "none"
            && target
                .worktree_path
                .as_ref()
                .is_some_and(|path| path.exists())
        {
            action = fallback_prune(target.worktree_path.clone().unwrap()).await?;
        }
    } else if target.worktree_path.is_some() {
        action = "skipped".into();
    }
    let mut db = app.db.lock().await;
    app.inbox.clear(aid);
    let mut current = agent(&db, id, aid)?;
    if let Some(lease) = current.active_lease {
        pump::retire(app, &mut db, lease, false)?;
        current.active_lease = None;
    }
    current.retired_at = Some(Clock::now_utc());
    current.retire_reason = Some(reason.to_string());
    db.update_agent(&current)?;
    app.emit(&db, Some(id), EventPayload::AgentChanged(current.clone()))?;
    Ok((current, action))
}

#[derive(Default, Deserialize)]
pub struct Input {
    #[serde(default)]
    dry_run: bool,
    idle_mins: Option<u64>,
    #[serde(default = "default_true")]
    prune_worktrees: bool,
}
fn default_true() -> bool {
    true
}

pub async fn endpoint(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(input): Json<Input>,
) -> Api {
    let agents = {
        let db = app.db.lock().await;
        mode.operator_or_leader(&db, id)?;
        db.list_agents(id)?
    };
    let mut pruned = Vec::new();
    let mut skipped = 0usize;
    for item in agents {
        let eligible = {
            let db = app.db.lock().await;
            is_finished_leaf(
                &db,
                &app.inbox,
                &item,
                input.idle_mins.unwrap_or(0).saturating_mul(60) as i64,
            )?
        };
        if !eligible {
            skipped += 1;
            continue;
        }
        if input.dry_run {
            pruned
                .push(json!({"id": item.id, "name": item.name, "worktree_action": "would_retire"}));
            continue;
        }
        match retire_finished(
            &app,
            id,
            item.id,
            "manual finished leaf prune",
            input.prune_worktrees,
        )
        .await
        {
            Ok((updated, action)) => pruned
                .push(json!({"id": updated.id, "name": updated.name, "worktree_action": action})),
            Err(_) => skipped += 1,
        }
    }
    Ok(Json(
        json!({"pruned": pruned, "skipped_count": skipped, "dry_run": input.dry_run}),
    ))
}

async fn reap(app: &App, group: GroupId, item: &Agent) -> bool {
    retire_finished(
        app,
        group,
        item.id,
        "idle leaf reclaimed (no open work)",
        true,
    )
    .await
    .is_ok()
}

async fn post_reaped(app: &App, group: GroupId, names: &[String]) {
    let mut db = app.db.lock().await;
    let body = format!(
        "Reaped {} finished leaf session(s): {}",
        names.len(),
        names.join(", ")
    );
    let _ = board::system_post(
        app,
        &mut db,
        group,
        "session_reaped",
        body,
        vec![],
        vec![],
        vec![],
    );
}

pub(crate) async fn tick(app: &App) {
    let raw = std::env::var("WORKSHOP_LEAF_REAP_GRACE_SECS").unwrap_or_else(|_| "600".into());
    if raw == "off" {
        return;
    }
    let grace = raw.parse::<i64>().unwrap_or(600).max(0);
    let groups = match app.db.lock().await.list_groups() {
        Ok(groups) => groups,
        Err(_) => return,
    };
    for group in groups
        .into_iter()
        .filter(|group| group.retired_at.is_none())
    {
        let agents = match app.db.lock().await.list_agents(group.id) {
            Ok(items) => items,
            Err(_) => continue,
        };
        let mut names = Vec::new();
        for item in agents {
            let eligible = match app.db.lock().await {
                db => is_finished_leaf(&db, &app.inbox, &item, grace).unwrap_or(false),
            };
            if eligible && reap(app, group.id, &item).await {
                names.push(item.name);
            }
        }
        if !names.is_empty() {
            post_reaped(app, group.id, &names).await;
        }
    }
}
