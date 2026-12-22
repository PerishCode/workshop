use super::*;
use std::path::PathBuf;
use workshop_workspace as ws;
pub async fn run<T: Send + 'static>(
    job: impl FnOnce() -> ws::Result<T> + Send + 'static,
) -> Api<T> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e.to_string()))
}
#[derive(Deserialize)]
pub struct Repo {
    repo_root: PathBuf,
}
#[derive(Deserialize)]
pub struct Push {
    repo_root: PathBuf,
    #[serde(default)]
    branch: Option<String>,
    #[serde(default)]
    remote: Option<String>,
    #[serde(default)]
    timeout_secs: Option<u64>,
}
#[derive(Deserialize)]
pub struct Tree {
    worktree_root: PathBuf,
    #[serde(default)]
    dry_run: bool,
}
#[derive(Deserialize)]
pub struct Root {
    root: PathBuf,
}
#[derive(Deserialize)]
pub struct Plan {
    root: PathBuf,
    targets: Vec<PathBuf>,
    #[serde(default)]
    retained: Vec<PathBuf>,
    reason: String,
}
#[derive(Deserialize)]
pub struct Id {
    plan_id: uuid::Uuid,
}
pub async fn doctor(mode: Mode, Json(r): Json<Repo>) -> Api {
    mode.operator()?;
    Ok(Json(
        json!({"doctor":run(move||ws::doctor(&r.repo_root)).await?}),
    ))
}
pub async fn check(mode: Mode, Json(r): Json<Tree>) -> Api {
    mode.operator()?;
    Ok(Json(
        json!({"checkout":run(move||ws::check(&r.worktree_root)).await?}),
    ))
}
pub async fn finish(mode: Mode, Json(r): Json<Tree>) -> Api {
    mode.operator()?;
    let result = run(move || {
        let ticket = ws::check(&r.worktree_root)?.ticket;
        ws::finish(ws::FinishRequest {
            root: r.worktree_root,
            session_id: ticket.session_id,
            item: ticket.item,
            dry_run: r.dry_run,
        })
    })
    .await?;
    Ok(Json(json!({"result":result})))
}
pub async fn push(State(app): State<App>, mode: Mode, Json(r): Json<Push>) -> Api {
    {
        let db = app.db.lock().await;
        if let Some(lease) = mode.lease(&db)? {
            mode.operator_or_leader(&db, lease.group_id)?;
        }
    }
    let result = run(move || {
        ws::push(
            &r.repo_root,
            r.branch.as_deref(),
            r.remote.as_deref(),
            r.timeout_secs,
        )
    })
    .await?;
    Ok(Json(json!({"push": result})))
}
pub async fn scan(mode: Mode, Json(r): Json<Root>) -> Api {
    mode.operator()?;
    Ok(Json(
        json!({"entries":run(move||ws::scan(&r.root,Default::default())).await?}),
    ))
}
pub async fn plan(mode: Mode, Json(r): Json<Plan>) -> Api {
    mode.operator()?;
    let plan = run(move || {
        ws::plan(ws::PlanRequest {
            root: r.root,
            targets: r.targets,
            retained: r.retained,
            reason: r.reason,
        })
    })
    .await?;
    Ok(Json(json!({"plan":plan})))
}
pub async fn apply(mode: Mode, Json(r): Json<Id>) -> Api {
    mode.operator()?;
    Ok(Json(
        json!({"report":run(move||ws::apply(r.plan_id)).await?}),
    ))
}
pub async fn retire(mode: Mode, Json(r): Json<Id>) -> Api {
    mode.operator()?;
    run(move || ws::retire(r.plan_id)).await?;
    Ok(Json(json!({"retired":true})))
}
pub(super) fn clean_opt(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
pub(super) fn clean_path(value: Option<PathBuf>) -> Option<PathBuf> {
    value.filter(|p| !p.as_os_str().is_empty())
}
pub(super) fn slug(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.') {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !out.is_empty() && !dash {
            out.push('-');
            dash = true;
        }
    }
    let trimmed = out.trim_matches(|c| c == '-' || c == '.');
    if trimmed.is_empty() {
        fallback.into()
    } else {
        trimmed.into()
    }
}
pub(super) fn resolve_worktrees_root(group_id: GroupId, explicit: Option<PathBuf>) -> Api<PathBuf> {
    if let Some(path) = clean_path(explicit) {
        return Ok(path);
    }
    if let Ok(env_root) = std::env::var("WORKSHOP_WORKTREES_ROOT")
        && !env_root.trim().is_empty()
    {
        return Ok(PathBuf::from(env_root.trim()));
    }
    ws::group_worktrees_root(&group_id.to_string())
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e.to_string()))
}
pub(super) fn default_branch(
    repos: &[ProjectRepo],
    explicit: Option<String>,
    item_branch: Option<String>,
    repo_root: &std::path::Path,
) -> String {
    if let Some(branch) = clean_opt(explicit) {
        return branch;
    }
    if let Some(branch) = clean_opt(item_branch) {
        return branch;
    }
    repos
        .iter()
        .find(|r| {
            r.repo_root == repo_root
                || r.repo_root.canonicalize().ok().as_deref() == Some(repo_root)
        })
        .map(|r| r.default_branch.clone())
        .unwrap_or_else(|| "main".into())
}
pub(super) async fn open_flat(
    group_id: GroupId,
    repo_root: PathBuf,
    worktrees_root: Option<PathBuf>,
    item: String,
    branch: String,
) -> Api<ws::Checkout> {
    let root = resolve_worktrees_root(group_id, worktrees_root)?;
    let target = ws::branch_hash(&branch);
    let req = ws::OpenRequest {
        repo_root,
        worktrees_root: Some(root),
        item,
        target,
        branch,
        flat: true,
        ..Default::default()
    };
    run(move || ws::open(req)).await
}
pub(super) fn build_checkout(
    id: CheckoutId,
    group_id: GroupId,
    item_id: Option<ItemId>,
    repo_root: PathBuf,
    base_branch: String,
    owner_agent_id: Option<AgentId>,
    opened: ws::Checkout,
) -> Checkout {
    let now = Clock::now_utc();
    Checkout {
        id,
        group_id,
        item_id,
        repo_root,
        base_branch,
        item: opened.ticket.item,
        target: opened.ticket.target,
        branch: opened.ticket.branch,
        worktree_path: opened.ticket.root,
        base_sha: Some(opened.ticket.base),
        head_sha: Some(opened.head_sha),
        owner_agent_id,
        state: CheckoutState::Active,
        finish_outcome: None,
        created_at: now,
        updated_at: now,
    }
}
pub(super) fn outcome_slug(outcome: ws::FinishOutcome) -> &'static str {
    match outcome {
        ws::FinishOutcome::Ready => "ready",
        ws::FinishOutcome::Removed => "removed",
        ws::FinishOutcome::Retained => "retained",
        ws::FinishOutcome::Partial => "partial",
        ws::FinishOutcome::Unverified => "unverified",
    }
}
