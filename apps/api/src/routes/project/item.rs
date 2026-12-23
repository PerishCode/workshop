use super::*;
use crate::routes::agent;

fn null_or<'de, D, T>(d: D) -> std::result::Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Ok(Some(Option::<T>::deserialize(d)?))
}

#[derive(Default, Deserialize)]
pub struct Itemfilter {
    lane: Option<ItemLane>,
    priority: Option<ItemPriority>,
    repo: Option<String>,
    #[serde(flatten)]
    page: PageQuery,
}

fn repo_matches(item: &Item, needle: &str, repos: &[ProjectRepo]) -> bool {
    let Some(root) = item.repo_root.as_deref() else {
        return false;
    };
    let text = root.to_string_lossy();
    if text == needle || text.ends_with(&format!("/{needle}")) {
        return true;
    }
    repos
        .iter()
        .any(|r| r.alias.eq_ignore_ascii_case(needle) && r.repo_root.as_path() == root)
}

pub async fn items(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Query(q): Query<Itemfilter>,
) -> Api {
    let db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    let mut items = db.list_items(id)?;
    if let Some(lane) = q.lane {
        items.retain(|it| it.lane == lane);
    }
    if let Some(priority) = q.priority {
        items.retain(|it| it.priority == priority);
    }
    if let Some(repo) = q.repo.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let repos = db.get_project(id)?.map(|p| p.repos).unwrap_or_default();
        items.retain(|it| repo_matches(it, repo, &repos));
    }
    crate::routes::system::page::items_response(items, &q.page)
}

#[derive(Deserialize)]
pub struct CreateItem {
    title: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    lane: ItemLane,
    #[serde(default)]
    priority: ItemPriority,
    wave: Option<String>,
    external_ref: Option<String>,
    repo_root: Option<PathBuf>,
    base_branch: Option<String>,
    assignee_agent_id: Option<AgentId>,
    #[serde(default)]
    dispatch_id: Option<DispatchId>,
}

pub async fn create_item(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(input): Json<CreateItem>,
) -> Api<(StatusCode, Json<Value>)> {
    let mut db = app.db.lock().await;
    mode.scope_or_parent_leader(&db, id)?;
    crate::routes::group::ensure_active(&db, id)?;
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err(Failure(StatusCode::BAD_REQUEST, "title is required".into()));
    }
    if let Some(aid) = input.assignee_agent_id {
        agent(&db, id, aid)?;
    }
    let project = db.ensure_project(id)?;
    let now = Clock::now_utc();
    let item = db.create_item(Item {
        id: ItemId::new(),
        project_id: project.id,
        group_id: id,
        key: String::new(),
        title,
        summary: input.summary,
        lane: input.lane,
        priority: input.priority,
        wave: clean_opt(input.wave),
        external_ref: clean_opt(input.external_ref),
        repo_root: clean_path(input.repo_root),
        base_branch: clean_opt(input.base_branch),
        checkout_id: None,
        assignee_agent_id: input.assignee_agent_id,
        task_ids: Vec::new(),
        dispatch_id: input.dispatch_id,
        verifications: Vec::new(),
        integration: None,
        created_at: now,
        updated_at: now,
    })?;
    app.emit(&db, Some(id), EventPayload::ItemChanged(item.clone()))?;
    Ok((StatusCode::CREATED, Json(json!({"item": item}))))
}

#[derive(Deserialize)]
pub struct PatchItem {
    title: Option<String>,
    summary: Option<String>,
    lane: Option<ItemLane>,
    priority: Option<ItemPriority>,
    #[serde(default, deserialize_with = "null_or")]
    wave: Option<Option<String>>,
    #[serde(default, deserialize_with = "null_or")]
    external_ref: Option<Option<String>>,
    #[serde(default, deserialize_with = "null_or")]
    repo_root: Option<Option<PathBuf>>,
    #[serde(default, deserialize_with = "null_or")]
    base_branch: Option<Option<String>>,
    #[serde(default, deserialize_with = "null_or")]
    checkout_id: Option<Option<CheckoutId>>,
    #[serde(default, deserialize_with = "null_or")]
    assignee_agent_id: Option<Option<AgentId>>,
    #[serde(default, deserialize_with = "null_or")]
    dispatch_id: Option<Option<DispatchId>>,
    task_ids: Option<Vec<TaskId>>,
}

pub async fn update_item(
    State(app): State<App>,
    mode: Mode,
    Path((id, iid)): Path<(GroupId, ItemId)>,
    Json(input): Json<PatchItem>,
) -> Api {
    let db = app.db.lock().await;
    mode.scope_or_parent_leader(&db, id)?;
    let mut item = get_item(&db, id, iid)?;
    let prev_lane = item.lane;
    if let Some(title) = input.title {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Err(Failure(StatusCode::BAD_REQUEST, "title is required".into()));
        }
        item.title = trimmed.into();
    }
    if let Some(summary) = input.summary {
        item.summary = summary;
    }
    item.lane = input.lane.unwrap_or(item.lane);
    item.priority = input.priority.unwrap_or(item.priority);
    if let Some(wave) = input.wave {
        item.wave = clean_opt(wave);
    }
    if let Some(external_ref) = input.external_ref {
        item.external_ref = clean_opt(external_ref);
    }
    if let Some(repo_root) = input.repo_root {
        item.repo_root = clean_path(repo_root);
    }
    if let Some(base_branch) = input.base_branch {
        item.base_branch = clean_opt(base_branch);
    }
    if let Some(cid) = input.checkout_id {
        if let Some(cid) = cid {
            get_checkout(&db, id, cid)?;
        }
        item.checkout_id = cid;
    }
    if let Some(aid) = input.assignee_agent_id {
        if let Some(aid) = aid {
            agent(&db, id, aid)?;
        }
        item.assignee_agent_id = aid;
    }
    if let Some(dispatch_id) = input.dispatch_id {
        item.dispatch_id = dispatch_id;
    }
    if let Some(task_ids) = input.task_ids {
        for tid in &task_ids {
            db.get_task(*tid)?
                .filter(|t| t.group_id == id)
                .ok_or(StatusCode::BAD_REQUEST)?;
        }
        item.task_ids = task_ids;
    }
    item.updated_at = Clock::now_utc();
    db.update_item(&item)?;
    app.emit(&db, Some(id), EventPayload::ItemChanged(item.clone()))?;
    let transitioned_done = prev_lane != ItemLane::Done && item.lane == ItemLane::Done;
    drop(db);
    if transitioned_done {
        let summary = format!("Item {} done: {}", item.key, item.title);
        crate::routes::group::secretary::notify_completed(
            &app,
            id,
            "item_done",
            &summary,
            None,
            false,
            None,
            item.dispatch_id,
        )
        .await?;
    }
    Ok(Json(json!({"item": item})))
}

pub async fn delete_item(
    State(app): State<App>,
    mode: Mode,
    Path((id, iid)): Path<(GroupId, ItemId)>,
) -> Api {
    let mut db = app.db.lock().await;
    mode.operator_or_leader(&db, id)?;
    get_item(&db, id, iid)?;
    let detached = db.delete_item(id, iid)?;
    for checkout in detached {
        app.emit(&db, Some(id), EventPayload::CheckoutChanged(checkout))?;
    }
    app.emit(
        &db,
        Some(id),
        EventPayload::ItemDeleted {
            group_id: id,
            item_id: iid,
        },
    )?;
    Ok(Json(json!({"deleted": true, "item_id": iid})))
}

#[derive(Deserialize)]
pub struct VerifyItem {
    command: String,
    passed: bool,
    head_sha: Option<String>,
    material_id: Option<MaterialId>,
    actor: Option<String>,
}

pub async fn verify_item(
    State(app): State<App>,
    mode: Mode,
    Path((id, iid)): Path<(GroupId, ItemId)>,
    Json(input): Json<VerifyItem>,
) -> Api {
    let db = app.db.lock().await;
    let caller = mode.scope_or_parent_leader(&db, id)?;
    let mut item = get_item(&db, id, iid)?;
    let command = input.command.trim().to_string();
    if command.is_empty() {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "command is required".into(),
        ));
    }
    if let Some(mid) = input.material_id {
        db.get_material(mid)?
            .filter(|m| m.group_id == id)
            .ok_or(StatusCode::BAD_REQUEST)?;
    }
    let actor = match clean_opt(input.actor) {
        Some(actor) => actor,
        None => match caller {
            Some(lease) => agent(&db, id, lease.agent_id)?.name,
            None => "Operator".into(),
        },
    };
    let head_sha = clean_opt(input.head_sha);
    let now = Clock::now_utc();
    item.verifications.push(Verification {
        command,
        passed: input.passed,
        head_sha: head_sha.clone(),
        material_id: input.material_id,
        actor,
        at: now,
    });
    item.updated_at = now;
    db.update_item(&item)?;
    sync_verify_checkout(&app, &db, id, &item, input.passed, head_sha, now)?;
    app.emit(&db, Some(id), EventPayload::ItemChanged(item.clone()))?;
    Ok(Json(json!({"item": item})))
}

fn sync_verify_checkout(
    app: &App,
    db: &Store,
    id: GroupId,
    item: &Item,
    passed: bool,
    head_sha: Option<String>,
    now: Clock,
) -> Api<()> {
    let Some(cid) = item.checkout_id else {
        return Ok(());
    };
    let Some(mut checkout) = db.get_checkout(cid)? else {
        return Ok(());
    };
    let next_state = match (passed, checkout.state) {
        (true, CheckoutState::Active) => CheckoutState::Verified,
        (false, CheckoutState::Verified) => CheckoutState::Active,
        _ => checkout.state,
    };
    let next_sha = if checkout.state != CheckoutState::Integrated
        && checkout.state != CheckoutState::Retired
    {
        head_sha.or_else(|| checkout.head_sha.clone())
    } else {
        checkout.head_sha.clone()
    };
    if next_state != checkout.state || next_sha != checkout.head_sha {
        checkout.state = next_state;
        checkout.head_sha = next_sha;
        checkout.updated_at = now;
        db.update_checkout(&checkout)?;
        app.emit(db, Some(id), EventPayload::CheckoutChanged(checkout))?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct IntegrateItem {
    target_branch: String,
    merge_sha: String,
    #[serde(default)]
    push: bool,
    #[serde(default)]
    repo_root: Option<PathBuf>,
    #[serde(default)]
    remote: Option<String>,
    #[serde(default)]
    timeout_secs: Option<u64>,
}

fn resolve_push_root(
    db: &Store,
    id: GroupId,
    item: &Item,
    explicit: Option<PathBuf>,
) -> Api<PathBuf> {
    if let Some(root) = explicit.or_else(|| item.repo_root.clone()) {
        return Ok(root);
    }
    if let Some(cid) = item.checkout_id
        && let Some(checkout) = db.get_checkout(cid)?
    {
        return Ok(checkout.repo_root);
    }
    if let Some(project) = db.get_project(id)?
        && project.repos.len() == 1
    {
        return Ok(project.repos[0].repo_root.clone());
    }
    Err(Failure(
        StatusCode::BAD_REQUEST,
        "repo_root is required for --push".into(),
    ))
}

pub async fn integrate_item(
    State(app): State<App>,
    mode: Mode,
    Path((id, iid)): Path<(GroupId, ItemId)>,
    Json(input): Json<IntegrateItem>,
) -> Api {
    mode.operator()?;
    let target_branch = input.target_branch.trim().to_string();
    let merge_sha = input.merge_sha.trim().to_string();
    if target_branch.is_empty() || merge_sha.is_empty() {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "target_branch and merge_sha are required".into(),
        ));
    }
    let push_root = if input.push {
        let db = app.db.lock().await;
        mode.scope_or_parent_leader(&db, id)?;
        let item = get_item(&db, id, iid)?;
        Some(resolve_push_root(&db, id, &item, input.repo_root)?)
    } else {
        None
    };
    let push_report = if let Some(root) = push_root {
        let branch = target_branch.clone();
        let remote = input.remote.clone();
        let timeout = input.timeout_secs;
        Some(
            crate::routes::workspace::run(move || {
                workshop_workspace::push(&root, Some(&branch), remote.as_deref(), timeout)
            })
            .await?,
        )
    } else {
        None
    };
    let db = app.db.lock().await;
    mode.scope_or_parent_leader(&db, id)?;
    let mut item = get_item(&db, id, iid)?;
    let now = Clock::now_utc();
    item.integration = Some(Integration {
        target_branch,
        merge_sha,
        confirmed_by: "Operator".into(),
        at: now,
    });
    item.lane = ItemLane::Done;
    item.updated_at = now;
    db.update_item(&item)?;
    let checkout = if let Some(cid) = item.checkout_id
        && let Some(mut c) = db.get_checkout(cid)?
    {
        c.state = CheckoutState::Integrated;
        c.updated_at = now;
        db.update_checkout(&c)?;
        app.emit(&db, Some(id), EventPayload::CheckoutChanged(c.clone()))?;
        Some(c)
    } else {
        None
    };
    app.emit(&db, Some(id), EventPayload::ItemChanged(item.clone()))?;
    drop(db);
    let summary = format!("Item {} integrated: {}", item.key, item.title);
    let detail = item
        .integration
        .as_ref()
        .map(|i| format!("branch={} merge_sha={}", i.target_branch, i.merge_sha));
    crate::routes::group::secretary::notify_completed(
        &app,
        id,
        "item_integrated",
        &summary,
        detail.as_deref(),
        false,
        None,
        item.dispatch_id,
    )
    .await?;
    if let Some(push) = push_report {
        Ok(Json(
            json!({"item": item, "checkout": checkout, "push": push}),
        ))
    } else {
        Ok(Json(json!({"item": item, "checkout": checkout})))
    }
}
