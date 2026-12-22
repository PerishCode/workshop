use super::*;
use crate::routes::agent;
use workshop_workspace as ws;

pub async fn checkouts(State(app): State<App>, mode: Mode, Path(id): Path<GroupId>) -> Api {
    let db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    Ok(Json(json!({"checkouts": db.list_checkouts(id)?})))
}

#[derive(Deserialize)]
pub struct OpenCheckout {
    item_id: Option<ItemId>,
    repo_root: Option<PathBuf>,
    base_branch: Option<String>,
    branch: Option<String>,
    target: Option<String>,
    owner_agent_id: Option<AgentId>,
    worktrees_root: Option<PathBuf>,
}

pub async fn open_checkout(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(input): Json<OpenCheckout>,
) -> Api<(StatusCode, Json<Value>)> {
    let checkout_id = CheckoutId::new();
    let explicit_branch = clean_opt(input.branch);
    let (item, repo_root, base_branch, owner_agent_id, ws_item, ws_target) = {
        let mut db = app.db.lock().await;
        let caller = mode.scope_or_parent_leader(&db, id)?;
        crate::routes::group::ensure_active(&db, id)?;
        let item = input
            .item_id
            .map(|iid| get_item(&db, id, iid))
            .transpose()?;
        if let Some(aid) = input.owner_agent_id {
            agent(&db, id, aid)?;
        }
        let owner = input.owner_agent_id.or(caller.map(|l| l.agent_id));
        let project = db.ensure_project(id)?;
        let raw_repo = clean_path(input.repo_root)
            .or_else(|| item.as_ref().and_then(|i| i.repo_root.clone()))
            .or_else(|| (project.repos.len() == 1).then(|| project.repos[0].repo_root.clone()))
            .ok_or_else(|| Failure(StatusCode::BAD_REQUEST, "repo_root is required".into()))?;
        let repo_root = raw_repo
            .canonicalize()
            .map_err(|e| Failure(StatusCode::BAD_REQUEST, e.to_string()))?;
        let base_branch = workspace::default_branch(
            &project.repos,
            input.base_branch,
            item.as_ref().and_then(|i| i.base_branch.clone()),
            &repo_root,
        );
        let short_group = &id.to_string()[..8];
        let ws_item = match &item {
            Some(it) => format!("g{short_group}-{}", it.key.to_lowercase()),
            None => format!("g{short_group}"),
        };
        let ws_target = clean_opt(input.target)
            .unwrap_or_else(|| format!("c-{}", &checkout_id.to_string()[..8]));
        (item, repo_root, base_branch, owner, ws_item, ws_target)
    };
    let branch = explicit_branch.unwrap_or_else(|| format!("workshop/{ws_item}/{ws_target}"));
    let opened =
        workspace::open_flat(id, repo_root.clone(), input.worktrees_root, ws_item, branch).await?;
    let now = Clock::now_utc();
    let checkout = workspace::build_checkout(
        checkout_id,
        id,
        item.as_ref().map(|i| i.id),
        repo_root.clone(),
        base_branch.clone(),
        owner_agent_id,
        opened,
    );
    let db = app.db.lock().await;
    db.create_checkout(&checkout)?;
    let updated_item = if let Some(it) = item {
        let mut current = get_item(&db, id, it.id)?;
        current.checkout_id = Some(checkout.id);
        if current.repo_root.is_none() {
            current.repo_root = Some(repo_root);
        }
        if current.base_branch.is_none() {
            current.base_branch = Some(base_branch);
        }
        current.updated_at = now;
        db.update_item(&current)?;
        app.emit(&db, Some(id), EventPayload::ItemChanged(current.clone()))?;
        Some(current)
    } else {
        None
    };
    app.emit(
        &db,
        Some(id),
        EventPayload::CheckoutChanged(checkout.clone()),
    )?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"checkout": checkout, "item": updated_item})),
    ))
}

#[derive(Default, Deserialize)]
pub struct FinishCheckout {
    #[serde(default)]
    dry_run: bool,
    #[serde(default)]
    retain: bool,
}

pub async fn finish_checkout(
    State(app): State<App>,
    mode: Mode,
    Path((id, cid)): Path<(GroupId, CheckoutId)>,
    Json(input): Json<FinishCheckout>,
) -> Api {
    let checkout = {
        let db = app.db.lock().await;
        mode.scope_or_parent_leader(&db, id)?;
        get_checkout(&db, id, cid)?
    };
    let path = checkout.worktree_path.clone();
    let dry_run = input.dry_run;
    let retain = input.retain;
    let report = workspace::run(move || {
        let ticket = ws::check(&path)?.ticket;
        ws::finish(ws::FinishRequest {
            root: path,
            session_id: ticket.session_id,
            item: ticket.item,
            dry_run: dry_run || retain,
        })
    })
    .await?;
    let db = app.db.lock().await;
    let mut current = get_checkout(&db, id, cid)?;
    current.head_sha = Some(report.head_sha.clone());
    if !dry_run {
        if retain {
            current.state = CheckoutState::Retained;
            current.finish_outcome = Some("retained".into());
        } else {
            current.finish_outcome = Some(workspace::outcome_slug(report.outcome).into());
            current.state = match report.outcome {
                ws::FinishOutcome::Removed => CheckoutState::Retired,
                ws::FinishOutcome::Retained
                | ws::FinishOutcome::Partial
                | ws::FinishOutcome::Unverified => CheckoutState::Retained,
                ws::FinishOutcome::Ready => current.state,
            };
        }
        current.updated_at = Clock::now_utc();
        db.update_checkout(&current)?;
        app.emit(
            &db,
            Some(id),
            EventPayload::CheckoutChanged(current.clone()),
        )?;
    }
    Ok(Json(json!({"checkout": current, "report": report})))
}
