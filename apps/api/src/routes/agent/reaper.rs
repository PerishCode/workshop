use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use tokio::sync::watch;

pub(crate) const REAPER_INTERVAL: Duration = Duration::from_secs(60);
pub(crate) const DISK_INTERVAL: Duration = Duration::from_secs(24 * 3600);
const ORPHAN_IDLE: time::Duration = time::Duration::minutes(5);
const SUBMITTED_IDLE: time::Duration = time::Duration::minutes(20);
const DISK_RETENTION: time::Duration = time::Duration::days(7);
const LARGE_LOG_BYTES: u64 = 1024 * 1024;
const RUNTIME_HARNESSES: [&str; 3] = ["agy", "codex", "pi"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Settled,
    Orphan,
    Verified,
    Submitted,
    SettleFallback,
}

impl Action {
    fn reason(self) -> &'static str {
        match self {
            Self::Settled => "auto-retired settled leaf",
            Self::Orphan => "auto-retired orphan leaf",
            Self::Verified => "auto-settled verified task and retired leaf",
            Self::Submitted => "auto-retired stale submitted lease",
            Self::SettleFallback => "auto-retired on task settlement",
        }
    }

    fn prune_worktree(self) -> bool {
        !matches!(self, Self::Submitted)
    }

    fn settle_verified(self) -> bool {
        matches!(self, Self::Verified)
    }
}

pub(crate) fn is_busy(agent: &Agent, inbox: &inbox::Inbox) -> bool {
    matches!(
        agent.turn_state,
        TurnState::Accepted | TurnState::Started | TurnState::Streaming | TurnState::Queued
    ) || inbox.has_items(agent.id)
}

pub(crate) fn worktree_is_clean(path: &Path) -> bool {
    if !path.exists() {
        return true;
    }
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(["status", "--porcelain"])
        .output();
    match output {
        Ok(out) => out.status.success() && out.stdout.is_empty(),
        Err(_) => false,
    }
}

async fn all_worktrees_clean(paths: Vec<PathBuf>) -> bool {
    if paths.is_empty() {
        return true;
    }
    tokio::task::spawn_blocking(move || paths.iter().all(|p| worktree_is_clean(p)))
        .await
        .unwrap_or(false)
}

pub(crate) fn classify_agent(
    agent: &Agent,
    inbox: &inbox::Inbox,
    tasks: &[Task],
    last_turn_at: Option<Clock>,
    now: Clock,
) -> Option<Action> {
    if !prune::is_ephemeral_leaf(agent) || is_busy(agent, inbox) {
        return None;
    }
    if tasks.is_empty() {
        return (now - agent.created_at >= ORPHAN_IDLE).then_some(Action::Orphan);
    }
    let all_done = tasks.iter().all(|t| {
        matches!(
            t.status,
            TaskStatus::Settled | TaskStatus::Cancelled | TaskStatus::Rejected
        )
    });
    if all_done {
        return Some(Action::Settled);
    }
    let has_active = tasks
        .iter()
        .any(|t| matches!(t.status, TaskStatus::Open | TaskStatus::Repairing));
    let has_submitted = tasks.iter().any(|t| t.status == TaskStatus::Submitted);
    let has_verified = tasks.iter().any(|t| t.status == TaskStatus::Verified);
    let last_update = last_turn_at
        .into_iter()
        .chain(tasks.iter().map(|t| t.updated_at))
        .max()
        .unwrap_or(agent.created_at);
    let idle = now - last_update;
    if has_verified && !has_active && !has_submitted && idle >= ORPHAN_IDLE {
        return Some(Action::Verified);
    }
    if has_submitted && !has_active && idle >= SUBMITTED_IDLE {
        return Some(Action::Submitted);
    }
    None
}

fn is_non_terminal(status: TaskStatus) -> bool {
    matches!(
        status,
        TaskStatus::Open | TaskStatus::Repairing | TaskStatus::Submitted | TaskStatus::Verified
    )
}

fn is_settle_eligible(agent: &Agent, inbox: &inbox::Inbox, tasks: &[Task]) -> bool {
    prune::is_ephemeral_leaf(agent)
        && !is_busy(agent, inbox)
        && tasks.iter().all(|t| !is_non_terminal(t.status))
}

fn collect_worktrees(db: &Store, group_id: GroupId, agent: &Agent) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(ref p) = agent.worktree_path {
        paths.push(p.clone());
    }
    if let Ok(checkouts) = db.list_checkouts(group_id) {
        for c in checkouts {
            if c.owner_agent_id == Some(agent.id) && c.state != CheckoutState::Retired {
                paths.push(c.worktree_path);
            }
        }
    }
    paths
}

fn action_still_valid(
    agent: &Agent,
    inbox: &inbox::Inbox,
    tasks: &[Task],
    last_turn_at: Option<Clock>,
    action: Action,
    now: Clock,
) -> bool {
    if action == Action::SettleFallback {
        return is_settle_eligible(agent, inbox, tasks);
    }
    classify_agent(agent, inbox, tasks, last_turn_at, now) == Some(action)
}

async fn prune_agent_worktrees(app: &App, id: GroupId, aid: AgentId, target: &Agent) -> Api<()> {
    let checkouts = app
        .db
        .lock()
        .await
        .list_checkouts(id)?
        .into_iter()
        .filter(|c| c.owner_agent_id == Some(aid) && c.state != CheckoutState::Retired)
        .collect::<Vec<_>>();
    let mut action = "none".to_string();
    for checkout in checkouts {
        let path = checkout.worktree_path.clone();
        let base = checkout.base_branch.clone();
        let integrated = checkout.state == CheckoutState::Integrated;
        let outcome = prune::run_prune(path, base, integrated).await?;
        action = prune::finish_checkout(app, id, checkout, outcome).await?;
    }
    if action == "none"
        && let Some(ref path) = target.worktree_path
        && path.exists()
    {
        let _ = prune::fallback_prune(path.clone()).await?;
    }
    Ok(())
}

fn settle_verified_tasks(
    app: &App,
    db: &mut Store,
    id: GroupId,
    aid: AgentId,
    lease: Option<(LeaseId, u64)>,
    now: Clock,
) -> Api<()> {
    let verified: Vec<TaskId> = db
        .list_tasks(id)?
        .into_iter()
        .filter(|t| t.assignee_agent_id == aid && t.status == TaskStatus::Verified)
        .map(|t| t.id)
        .collect();
    for tid in verified {
        let updated = match lease {
            Some((lid, generation)) => {
                db.transition_task(tid, TaskStatus::Settled, lid, generation)?
            }
            None => db.settle_verified_task(tid, now)?,
        };
        app.emit(db, Some(id), EventPayload::TaskChanged(updated))?;
    }
    Ok(())
}

async fn retire_with_guard(
    app: &App,
    id: GroupId,
    aid: AgentId,
    action: Action,
    now: Clock,
) -> Api<bool> {
    let (target, paths) = {
        let db = app.db.lock().await;
        let target = agent(&db, id, aid)?;
        let tasks: Vec<_> = db
            .list_tasks(id)?
            .into_iter()
            .filter(|t| t.assignee_agent_id == aid)
            .collect();
        let last_turn = db.last_turn_times(id)?.get(&aid).copied();
        if !action_still_valid(&target, &app.inbox, &tasks, last_turn, action, now) {
            return Ok(false);
        }
        let paths = collect_worktrees(&db, id, &target);
        (target, paths)
    };
    if !all_worktrees_clean(paths.clone()).await {
        return Ok(false);
    }
    let _operation = app.operation(aid).await?;
    app.bridge.stop_agent(&target).await?;
    if action.prune_worktree() {
        prune_agent_worktrees(app, id, aid, &target).await?;
    }
    let mut db = app.db.lock().await;
    let mut current = agent(&db, id, aid)?;
    if current.is_retired() || is_busy(&current, &app.inbox) {
        return Ok(false);
    }
    if action.settle_verified() {
        let active_lease = current
            .active_lease
            .and_then(|lid| db.get_lease(lid).ok().flatten())
            .filter(|l| l.active)
            .map(|l| (l.id, l.generation));
        settle_verified_tasks(app, &mut db, id, aid, active_lease, now)?;
    }
    app.inbox.clear(aid);
    if let Some(lid) = current.active_lease {
        pump::retire(app, &mut db, lid, false)?;
        current.active_lease = None;
    }
    current.retired_at = Some(now);
    current.retire_reason = Some(action.reason().to_string());
    db.update_agent(&current)?;
    let _ = db.expire_timers_for_agent(aid, now);
    app.emit(&db, Some(id), EventPayload::AgentChanged(current))?;
    Ok(true)
}

pub(crate) async fn try_retire_on_settle(app: &App, id: GroupId, aid: AgentId, now: Clock) -> bool {
    retire_with_guard(app, id, aid, Action::SettleFallback, now)
        .await
        .unwrap_or(false)
}

fn group_candidates(
    db: &Store,
    inbox: &inbox::Inbox,
    group_id: GroupId,
    now: Clock,
) -> Vec<(AgentId, Action)> {
    let Ok(agents) = db.list_agents(group_id) else {
        return Vec::new();
    };
    let Ok(tasks) = db.list_tasks(group_id) else {
        return Vec::new();
    };
    let turns = db.last_turn_times(group_id).unwrap_or_default();
    let mut found = Vec::new();
    for item in agents {
        let assigned: Vec<_> = tasks
            .iter()
            .filter(|t| t.assignee_agent_id == item.id)
            .cloned()
            .collect();
        let last_turn = turns.get(&item.id).copied();
        if let Some(action) = classify_agent(&item, inbox, &assigned, last_turn, now) {
            found.push((item.id, action));
        }
    }
    found
}

pub(crate) async fn tick_at(app: &App, now: Clock) -> usize {
    let groups = match app.db.lock().await.list_groups() {
        Ok(items) => items,
        Err(_) => return 0,
    };
    let mut retired = 0usize;
    for group in groups.into_iter().filter(|g| g.retired_at.is_none()) {
        let candidates = group_candidates(&*app.db.lock().await, &app.inbox, group.id, now);
        for (aid, action) in candidates {
            if retire_with_guard(app, group.id, aid, action, now)
                .await
                .unwrap_or(false)
            {
                retired += 1;
            }
        }
    }
    retired
}

fn removable_file(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("tmp" | "part") => true,
        Some("log" | "jsonl") => fs::metadata(path).is_ok_and(|m| m.len() > LARGE_LOG_BYTES),
        _ => false,
    }
}

pub(super) fn clean_runtime_dir(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            removed += clean_runtime_dir(&path);
        } else if path.is_file() && removable_file(&path) && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    let is_empty = fs::read_dir(dir).is_ok_and(|mut it| it.next().is_none());
    if is_empty && fs::remove_dir(dir).is_ok() {
        removed += 1;
    }
    removed
}

fn clean_stale_ids(state_dir: PathBuf, stale_ids: Vec<AgentId>) -> usize {
    let mut count = 0usize;
    for aid in stale_ids {
        let id_str = aid.to_string();
        for harness in RUNTIME_HARNESSES {
            let dir = state_dir.join("runtime").join(harness).join(&id_str);
            if dir.is_dir() {
                count += clean_runtime_dir(&dir);
            }
        }
    }
    count
}

pub(crate) async fn cleanup_stale_disk_at(app: &App, now: Clock) -> usize {
    let cutoff = now - DISK_RETENTION;
    let stale_ids: Vec<AgentId> = {
        let db = app.db.lock().await;
        let Ok(agents) = db.all_agents() else {
            return 0;
        };
        agents
            .into_iter()
            .filter(|a| {
                a.retired_at.is_some_and(|at| at < cutoff) && !prune::is_exempt_from_reap(a)
            })
            .map(|a| a.id)
            .collect()
    };
    if stale_ids.is_empty() {
        return 0;
    }
    let state_dir = app.config.dir.clone();
    let removed = tokio::task::spawn_blocking(move || clean_stale_ids(state_dir, stale_ids))
        .await
        .unwrap_or(0);
    if removed > 0 {
        bridge::log::log_line(
            "reaper",
            &format!("cleaned {removed} stale runtime item(s)"),
        );
    }
    removed
}

pub(crate) fn list_agents(db: &Store, id: GroupId, q: ListQuery) -> Api {
    let all = db.list_agents(id)?;
    let retired_count = all.iter().filter(|a| a.is_retired()).count();
    let mut items = all;
    match q.status.as_deref() {
        Some("active") => items.retain(|a| !a.is_retired()),
        Some("retired") => items.retain(Agent::is_retired),
        Some("all") => {}
        Some(_) => return Err(StatusCode::BAD_REQUEST.into()),
        None if q.include_retired.unwrap_or(false) => {}
        None => items.retain(|a| !a.is_retired()),
    }
    let tasks = db.list_tasks(id)?;
    let last_turns = db.last_turn_times(id)?;
    crate::routes::system::page::agents_response(items, &tasks, &last_turns, retired_count, &q.page)
}

async fn run_disk_pass(app: &App) {
    if !app.upgrade.draining().await {
        let now = Clock::now_utc();
        cleanup_stale_disk_at(app, now).await;
        let pruned = {
            let mut db = app.db.lock().await;
            db.prune_expired_channel_history(now, workshop_core::channel_retention_days())
                .map(|stats| stats.total())
                .unwrap_or(0)
        };
        if pruned > 0 {
            bridge::log::log_line("reaper", &format!("pruned {pruned} expired channel row(s)"));
        }
    }
}

async fn run_reap_pass(app: &App) {
    let disabled = std::env::var("WORKSHOP_LEAF_REAP_GRACE_SECS").is_ok_and(|v| v == "off");
    if !disabled && !app.upgrade.draining().await {
        tick_at(app, Clock::now_utc()).await;
    }
}

pub(crate) async fn watch(app: App, mut stop: watch::Receiver<bool>) {
    let now = tokio::time::Instant::now();
    let mut reaper_timer = tokio::time::interval_at(now + REAPER_INTERVAL, REAPER_INTERVAL);
    let mut disk_timer = tokio::time::interval(DISK_INTERVAL);
    reaper_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    disk_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = stop.changed() => return,
            _ = disk_timer.tick() => run_disk_pass(&app).await,
            _ = reaper_timer.tick() => run_reap_pass(&app).await,
        }
    }
}
