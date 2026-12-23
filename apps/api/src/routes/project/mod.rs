use super::*;
use std::{collections::HashSet, path::PathBuf};

mod checkout;
mod item;
pub mod people;

pub use checkout::{checkouts, finish_checkout, open_checkout};
pub use item::{create_item, delete_item, integrate_item, items, update_item, verify_item};

pub(super) fn clean_opt(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(super) fn clean_path(value: Option<PathBuf>) -> Option<PathBuf> {
    value.filter(|p| !p.as_os_str().is_empty())
}

pub(super) fn get_item(db: &Store, id: GroupId, iid: ItemId) -> Api<Item> {
    Ok(db
        .get_item(iid)?
        .filter(|i| i.group_id == id)
        .ok_or(StatusCode::NOT_FOUND)?)
}

pub(super) fn get_checkout(db: &Store, id: GroupId, cid: CheckoutId) -> Api<Checkout> {
    Ok(db
        .get_checkout(cid)?
        .filter(|c| c.group_id == id)
        .ok_or(StatusCode::NOT_FOUND)?)
}

pub async fn show(State(app): State<App>, mode: Mode, Path(id): Path<GroupId>) -> Api {
    let mut db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    let project = db.ensure_project(id)?;
    Ok(Json(json!({
        "project": project,
        "items": db.list_items(id)?,
        "checkouts": db.list_checkouts(id)?,
    })))
}

#[derive(Deserialize)]
pub struct PatchProject {
    title: Option<String>,
    summary: Option<String>,
    repos: Option<Vec<ProjectRepo>>,
}

fn validate_repos(repos: Vec<ProjectRepo>) -> Api<Vec<ProjectRepo>> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(repos.len());
    for mut repo in repos {
        repo.alias = repo.alias.trim().to_string();
        if repo.alias.is_empty() || repo.repo_root.as_os_str().is_empty() {
            return Err(Failure(
                StatusCode::BAD_REQUEST,
                "repo alias and repo_root are required".into(),
            ));
        }
        if !seen.insert(repo.alias.to_ascii_lowercase()) {
            return Err(Failure(
                StatusCode::BAD_REQUEST,
                format!("duplicate repo alias: {}", repo.alias),
            ));
        }
        let branch = repo.default_branch.trim();
        repo.default_branch = if branch.is_empty() {
            "main".into()
        } else {
            branch.into()
        };
        out.push(repo);
    }
    Ok(out)
}

pub async fn patch(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(input): Json<PatchProject>,
) -> Api {
    let mut db = app.db.lock().await;
    mode.operator_or_leader(&db, id)?;
    let mut project = db.ensure_project(id)?;
    if let Some(title) = input.title {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(Failure(StatusCode::BAD_REQUEST, "title is required".into()));
        }
        project.title = trimmed.into();
    }
    if let Some(summary) = input.summary {
        project.summary = summary;
    }
    if let Some(repos) = input.repos {
        project.repos = validate_repos(repos)?;
    }
    project.updated_at = Clock::now_utc();
    db.update_project(&project)?;
    app.emit(&db, Some(id), EventPayload::ProjectChanged(project.clone()))?;
    Ok(Json(json!({"project": project})))
}

pub(in crate::routes) fn inherit_spawn(
    db: &Store,
    id: GroupId,
    agent: &mut Agent,
    item_id: Option<ItemId>,
    checkout_id: Option<CheckoutId>,
) -> Api<(Option<ItemId>, Option<CheckoutId>)> {
    let item = item_id.map(|iid| get_item(db, id, iid)).transpose()?;
    let resolved_cid = match (checkout_id, &item) {
        (Some(cid), Some(it)) => {
            let c = get_checkout(db, id, cid)?;
            if c.item_id.is_some_and(|linked| linked != it.id) {
                return Err(Failure(StatusCode::BAD_REQUEST, "checkout mismatch".into()));
            }
            Some(c.id)
        }
        (Some(cid), None) => Some(cid),
        (None, Some(it)) => it.checkout_id,
        (None, None) => None,
    };
    if let Some(cid) = resolved_cid {
        let checkout = get_checkout(db, id, cid)?;
        if checkout.state == CheckoutState::Retired {
            return Err(Failure(StatusCode::CONFLICT, "checkout is retired".into()));
        }
        agent.repo_root.get_or_insert(checkout.repo_root);
        agent.base_branch.get_or_insert(checkout.base_branch);
        agent
            .worktree_path
            .get_or_insert(checkout.worktree_path.clone());
        agent.branch.get_or_insert(checkout.branch);
        agent.cwd.get_or_insert(checkout.worktree_path);
        return Ok((item.map(|i| i.id), Some(cid)));
    }
    if let Some(it) = item {
        if agent.repo_root.is_none() {
            agent.repo_root = it.repo_root;
        }
        if agent.base_branch.is_none() {
            agent.base_branch = it.base_branch;
        }
        return Ok((Some(it.id), None));
    }
    Ok((None, None))
}

pub(in crate::routes) fn link_spawn(
    app: &App,
    db: &Store,
    id: GroupId,
    agent_id: AgentId,
    item_id: Option<ItemId>,
    checkout_id: Option<CheckoutId>,
) -> Api<()> {
    let now = Clock::now_utc();
    if let Some(cid) = checkout_id
        && let Some(mut checkout) = db.get_checkout(cid)?
    {
        checkout.owner_agent_id = Some(agent_id);
        checkout.updated_at = now;
        db.update_checkout(&checkout)?;
        app.emit(db, Some(id), EventPayload::CheckoutChanged(checkout))?;
    }
    if let Some(iid) = item_id
        && let Some(mut item) = db.get_item(iid)?
        && item.assignee_agent_id.is_none()
    {
        item.assignee_agent_id = Some(agent_id);
        item.updated_at = now;
        db.update_item(&item)?;
        app.emit(db, Some(id), EventPayload::ItemChanged(item))?;
    }
    Ok(())
}
