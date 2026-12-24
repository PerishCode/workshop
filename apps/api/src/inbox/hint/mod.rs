use crate::{inbox::format, routes::agent::Delivery, *};
use std::time::Duration;

pub fn tick_interval() -> Duration {
    std::env::var("WORKSHOP_HINT_TICK_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(|ms| Duration::from_millis(ms.max(10)))
        .unwrap_or_else(|| Duration::from_secs(30))
}

fn interval_override_ms() -> Option<u64> {
    std::env::var("WORKSHOP_HINT_INTERVAL_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(|ms| ms.max(1))
}

fn effective_interval(cfg: &HintConfig, group: &Group, override_ms: Option<u64>) -> time::Duration {
    if let Some(ms) = override_ms {
        return time::Duration::milliseconds(ms.min(i64::MAX as u64) as i64);
    }
    let mins = group
        .effective_cadence(cfg.interval_mins)
        .minutes()
        .unwrap_or_else(|| {
            HintCadence::snap_minutes(group.hint_interval_mins.unwrap_or(cfg.interval_mins))
                .minutes()
                .unwrap_or(30)
        });
    time::Duration::minutes(i64::from(mins))
}

fn hint_message(cfg: &HintConfig, group: &Group) -> String {
    let tier = group.effective_cadence(cfg.interval_mins);
    format!(
        "{}\n[cadence: {}; adjust with `workshop group hint cadence <15m|30m|1h|2h|6h|24h|off|until-human>`]",
        cfg.message, tier
    )
}

fn is_watcher_tag(tags: &[String]) -> bool {
    tags.iter()
        .any(|t| matches!(t.as_str(), "watch-pr" | "watch-ci" | "scout"))
}

fn is_active_dispatch(dispatch: &Dispatch) -> bool {
    dispatch.status == DispatchStatus::Queued
        || (dispatch.status == DispatchStatus::Delivered && dispatch.completed_at.is_none())
}

fn is_actionable_local_task(task: &Task) -> bool {
    matches!(
        task.status,
        TaskStatus::Open | TaskStatus::Repairing | TaskStatus::Rejected
    ) && task.phase != TaskPhase::Blocked
        && task.kind != TaskKind::Decide
}

fn is_actionable_local_item(item: &Item) -> bool {
    matches!(item.lane, ItemLane::Ready | ItemLane::InProgress)
}

fn has_pending_interaction(db: &Store, group_id: GroupId) -> bool {
    db.list_interactions(Some(InteractionStatus::Pending), None, Some(group_id), 10)
        .map(|items| !items.is_empty())
        .unwrap_or(false)
}

fn suppression_reason(db: &Store, group_id: GroupId) -> Option<&'static str> {
    if db.count_active_timers(group_id).unwrap_or(0) > 0 {
        return Some("active_timer");
    }
    let has_dispatch = db
        .list_dispatches(None, None, 200)
        .unwrap_or_default()
        .into_iter()
        .any(|d| {
            is_active_dispatch(&d)
                && (d.issuer_group_id == Some(group_id) || d.target_group_id == group_id)
        });
    if has_dispatch {
        return Some("waiting_on_dispatch");
    }
    let has_watcher = db
        .list_agents(group_id)
        .unwrap_or_default()
        .into_iter()
        .any(|a| !a.is_retired() && is_watcher_tag(&a.tags));
    if has_watcher {
        return Some("active_watcher");
    }
    let tasks = db.list_tasks(group_id).unwrap_or_default();
    let has_local_task = tasks.iter().any(is_actionable_local_task);
    let items = db.list_items(group_id).unwrap_or_default();
    let has_local_item = items.iter().any(is_actionable_local_item);
    if has_local_task || has_local_item {
        return None;
    }
    if has_pending_interaction(db, group_id) {
        return Some("pending_interaction");
    }
    let has_review_backlog = tasks
        .iter()
        .any(|t| matches!(t.status, TaskStatus::Submitted | TaskStatus::Verified))
        || items.iter().any(|i| i.lane == ItemLane::InReview);
    if has_review_backlog {
        return Some("review_backlog_only");
    }
    Some("no_unblocked_local_work")
}

fn group_eligible(
    cfg: &HintConfig,
    group: &Group,
    leader: &Agent,
    has_open_work: bool,
    baseline: time::OffsetDateTime,
    now: time::OffsetDateTime,
    override_ms: Option<u64>,
) -> bool {
    if !cfg.enabled || group.is_retired() || group.hint_muted || group.hint_until_human {
        return false;
    }
    if group.hint_snoozed_until.is_some_and(|until| until > now) {
        return false;
    }
    if group.hint_consecutive >= cfg.max_consecutive {
        return false;
    }
    if leader.group_id != group.id
        || leader.is_retired()
        || leader.active_lease.is_none()
        || !super::idle(leader.turn_state)
    {
        return false;
    }
    if cfg.condition == HintCondition::OpenWork && !has_open_work {
        return false;
    }
    let baseline = group.last_hint_at.map_or(baseline, |h| baseline.max(h));
    now - baseline >= effective_interval(cfg, group, override_ms)
}

fn collect_due(
    app: &App,
    db: &Store,
    now: time::OffsetDateTime,
) -> Vec<(GroupId, AgentId, String)> {
    let Ok(cfg) = db.get_hint_config() else {
        return Vec::new();
    };
    if !cfg.enabled {
        return Vec::new();
    }
    let Ok(groups) = db.list_groups() else {
        return Vec::new();
    };
    let override_ms = interval_override_ms();
    let mut due = Vec::new();
    for group in groups {
        if let Some((gid, aid)) = check_group(app, db, &cfg, &group, now, override_ms) {
            due.push((gid, aid, hint_message(&cfg, &group)));
        }
    }
    due
}

fn check_group(
    app: &App,
    db: &Store,
    cfg: &HintConfig,
    group: &Group,
    now: time::OffsetDateTime,
    override_ms: Option<u64>,
) -> Option<(GroupId, AgentId)> {
    let leader_id = group.leader_agent_id?;
    if app.inbox.has_items(leader_id) {
        return None;
    }
    let leader = db.get_agent(leader_id).ok().flatten()?;
    let has_open_work = match cfg.condition {
        HintCondition::OpenWork => db.group_has_open_work(group.id).unwrap_or(false),
        HintCondition::Always => true,
    };
    let baseline = db.group_last_activity(group).unwrap_or(group.created_at);
    if !group_eligible(
        cfg,
        group,
        &leader,
        has_open_work,
        baseline,
        now,
        override_ms,
    ) {
        return None;
    }
    if let Some(reason) = suppression_reason(db, group.id) {
        tracing::debug!(
            group_id = %group.id,
            agent_id = %leader_id,
            reason,
            "idle_hint suppressed"
        );
        return None;
    }
    Some((group.id, leader_id))
}

async fn deliver_hint(app: &App, group_id: GroupId, agent_id: AgentId, message: String) {
    let wire = format::format_system_xml("idle_hint", &message);
    let delivery = Delivery {
        wire,
        display: message,
        origin: TurnOrigin::System,
        source_label: Some("idle_hint".into()),
        source_ref: None,
        trigger_task_id: None,
        steer: false,
    };
    if routes::agent::deliver_prompt(app, group_id, agent_id, delivery)
        .await
        .is_err()
    {
        return;
    }
    let db = app.db.lock().await;
    let Ok(Some(mut latest)) = db.get_group(group_id) else {
        return;
    };
    if latest.is_retired() {
        return;
    }
    let now = Clock::now_utc();
    latest.hint_consecutive += 1;
    latest.last_hint_at = Some(now);
    latest.updated_at = now;
    if db.update_group(&latest).is_ok() {
        let _ = app.emit(&db, Some(group_id), EventPayload::GroupChanged(latest));
    }
}

pub async fn tick(app: &App) {
    if app.upgrade.draining().await {
        return;
    }
    let due = {
        let db = app.db.lock().await;
        collect_due(app, &db, Clock::now_utc())
    };
    for (group_id, agent_id, message) in due {
        deliver_hint(app, group_id, agent_id, message).await;
    }
    super::secretary::tick_wakes_and_dispatches(app).await;
    super::stall::tick(app).await;
}

#[cfg(test)]
mod tests;
