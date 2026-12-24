use super::rfc3339;
use crate::store::{Result, many};
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};
use time::{Duration, OffsetDateTime};
use workshop_core::*;

const LIVE_DELIVERED_WINDOW_HOURS: i64 = 2;

pub(super) struct DispatchStats<'a> {
    pub queued: u64,
    pub live_delivered: u64,
    pub latest_queued: Option<&'a Dispatch>,
    pub latest_live_delivered: Option<&'a Dispatch>,
    pub latest_activity: Option<OffsetDateTime>,
}

pub(super) struct FocusSelection {
    pub text: Option<String>,
    pub kind: Option<String>,
}

pub(super) fn load_non_cancelled_dispatches(
    db: &Connection,
    group_id: Option<GroupId>,
) -> Result<Vec<Dispatch>> {
    let sql = "SELECT data FROM dispatches WHERE status!='cancelled' AND (?1 IS NULL OR target_group_id=?1) ORDER BY rowid DESC";
    many(db, sql, [group_id.map(|g| g.to_string())])
}

pub(super) fn load_active_timers(db: &Connection, group_id: Option<GroupId>) -> Result<Vec<Timer>> {
    let sql = "SELECT data FROM timers WHERE status='active' AND (?1 IS NULL OR group_id=?1) ORDER BY next_fire_at ASC";
    many(db, sql, [group_id.map(|g| g.to_string())])
}

pub(super) fn load_pending_wakes(
    db: &Connection,
    group_id: Option<GroupId>,
) -> Result<Vec<WakeAlarm>> {
    let sql = "SELECT data FROM wake_alarms WHERE status='pending' AND (?1 IS NULL OR group_id=?1) ORDER BY rowid ASC";
    many(db, sql, [group_id.map(|g| g.to_string())])
}

pub(super) fn status_rank(status: &str) -> u8 {
    match status {
        "decision" => 5,
        "alert" => 4,
        "working" => 3,
        "review" => 2,
        "queued" => 1,
        _ => 0,
    }
}

pub(super) fn canonical_status(
    blocked_interactions: u64,
    firing_alerts: u64,
    working_agents: u64,
    awaiting_review_tasks: u64,
    queued_dispatches: u64,
    active_open_tasks: u64,
) -> &'static str {
    if blocked_interactions > 0 {
        "decision"
    } else if firing_alerts > 0 {
        "alert"
    } else if working_agents > 0 {
        "working"
    } else if awaiting_review_tasks > 0 {
        "review"
    } else if queued_dispatches > 0 || active_open_tasks > 0 {
        "queued"
    } else {
        "idle"
    }
}

pub(super) fn is_newer(
    a_updated: OffsetDateTime,
    a_created: OffsetDateTime,
    b_updated: OffsetDateTime,
    b_created: OffsetDateTime,
) -> bool {
    (a_updated, a_created) > (b_updated, b_created)
}

pub(super) fn classify_dispatches<'a>(
    dispatches: &'a [Dispatch],
    gid: GroupId,
    open_task_ids: &HashSet<TaskId>,
    has_active_work: bool,
    now: OffsetDateTime,
) -> DispatchStats<'a> {
    let cutoff = now - Duration::hours(LIVE_DELIVERED_WINDOW_HOURS);
    let mut queued = 0u64;
    let mut live_delivered = 0u64;
    let mut latest_queued: Option<&Dispatch> = None;
    let mut latest_live_delivered: Option<&Dispatch> = None;
    let mut latest_activity: Option<OffsetDateTime> = None;
    for d in dispatches.iter().filter(|d| d.target_group_id == gid) {
        if d.status == DispatchStatus::Queued {
            queued += 1;
            latest_activity =
                Some(latest_activity.map_or(d.updated_at, |cur| cur.max(d.updated_at)));
            let newer = latest_queued.is_none_or(|cur| {
                is_newer(d.updated_at, d.created_at, cur.updated_at, cur.created_at)
            });
            if newer {
                latest_queued = Some(d);
            }
            continue;
        }
        if d.status != DispatchStatus::Delivered || d.completed_at.is_some() {
            continue;
        }
        let delivered_ref = d.delivered_at.unwrap_or(d.updated_at);
        let linked_open = d
            .direct_task_id
            .is_some_and(|tid| open_task_ids.contains(&tid));
        if linked_open || (has_active_work && delivered_ref >= cutoff) {
            live_delivered += 1;
            let newer = latest_live_delivered.is_none_or(|cur| {
                is_newer(d.updated_at, d.created_at, cur.updated_at, cur.created_at)
            });
            if newer {
                latest_live_delivered = Some(d);
            }
        }
    }
    DispatchStats {
        queued,
        live_delivered,
        latest_queued,
        latest_live_delivered,
        latest_activity,
    }
}

pub(super) fn pick_focus(
    gid: GroupId,
    interactions: &[Interaction],
    tasks: &[Task],
    latest_dispatch: Option<&Dispatch>,
) -> FocusSelection {
    let interaction = interactions
        .iter()
        .filter(|i| i.source_group_id == gid || i.holder_group_id == Some(gid))
        .max_by(|a, b| (a.updated_at, a.created_at).cmp(&(b.updated_at, b.created_at)));
    if let Some(inter) = interaction {
        return FocusSelection {
            text: Some(inter.title.clone()),
            kind: Some("decision".to_string()),
        };
    }
    let open_task = tasks
        .iter()
        .filter(|t| t.group_id == gid && t.status == TaskStatus::Open)
        .max_by(|a, b| {
            (a.kind == TaskKind::Repair, a.updated_at, a.created_at).cmp(&(
                b.kind == TaskKind::Repair,
                b.updated_at,
                b.created_at,
            ))
        });
    if let Some(task) = open_task {
        return FocusSelection {
            text: Some(task.title.clone()),
            kind: Some("task".to_string()),
        };
    }
    let review_task = tasks
        .iter()
        .filter(|t| t.group_id == gid && t.status == TaskStatus::Submitted)
        .max_by(|a, b| (a.updated_at, a.created_at).cmp(&(b.updated_at, b.created_at)));
    if let Some(task) = review_task {
        return FocusSelection {
            text: Some(task.title.clone()),
            kind: Some("review".to_string()),
        };
    }
    if let Some(dispatch) = latest_dispatch {
        return FocusSelection {
            text: Some(dispatch.summary.clone()),
            kind: Some("dispatch".to_string()),
        };
    }
    FocusSelection {
        text: None,
        kind: None,
    }
}

fn find_label_value<'a>(labels: &'a [String], prefixes: &[&str]) -> Option<&'a str> {
    labels.iter().find_map(|label| {
        let trimmed = label.trim();
        prefixes
            .iter()
            .find_map(|prefix| trimmed.strip_prefix(prefix))
            .map(str::trim)
            .filter(|value| !value.is_empty())
    })
}

fn format_handle(raw: &str) -> String {
    if raw.starts_with('@') {
        raw.to_string()
    } else {
        format!("@{raw}")
    }
}

fn latest_secretary_dispatch<'a>(
    dispatches: &'a [Dispatch],
    target_group_id: GroupId,
    secretary_group_id: Option<GroupId>,
) -> Option<&'a Dispatch> {
    let sec_id = secretary_group_id?;
    dispatches
        .iter()
        .filter(|d| {
            d.target_group_id == target_group_id
                && d.issuer_group_id == Some(sec_id)
                && d.issuer_agent_id.is_some()
        })
        .max_by(|a, b| (a.updated_at, a.created_at).cmp(&(b.updated_at, b.created_at)))
}

pub(super) fn resolve_attribution(
    group: &Group,
    dispatches: &[Dispatch],
    agent_map: &HashMap<AgentId, &Agent>,
    secretary_group_id: Option<GroupId>,
) -> (Option<String>, Option<String>) {
    let sec_dispatch = latest_secretary_dispatch(dispatches, group.id, secretary_group_id);
    let deputy_label = sec_dispatch
        .and_then(|d| d.issuer_agent_id)
        .and_then(|aid| agent_map.get(&aid))
        .map(|a| format_handle(&a.name))
        .or_else(|| find_label_value(&group.labels, &["deputy:", "owner:"]).map(format_handle));
    let domain_label = find_label_value(&group.labels, &["domain:"])
        .map(str::to_string)
        .or_else(|| deputy_label.clone())
        .or_else(|| Some("Unassigned".to_string()));
    (deputy_label, domain_label)
}

pub(super) fn timer_summary_by_group(
    timers: &[Timer],
    wakes: &[WakeAlarm],
) -> (HashMap<GroupId, u64>, HashMap<GroupId, String>) {
    let mut counts: HashMap<GroupId, u64> = HashMap::new();
    let mut earliest: HashMap<GroupId, OffsetDateTime> = HashMap::new();
    for timer in timers {
        *counts.entry(timer.group_id).or_default() += 1;
        let slot = earliest.entry(timer.group_id).or_insert(timer.next_fire_at);
        *slot = (*slot).min(timer.next_fire_at);
    }
    for wake in wakes {
        *counts.entry(wake.group_id).or_default() += 1;
        let slot = earliest.entry(wake.group_id).or_insert(wake.wake_at);
        *slot = (*slot).min(wake.wake_at);
    }
    let formatted = earliest
        .into_iter()
        .map(|(gid, at)| (gid, rfc3339(at)))
        .collect();
    (counts, formatted)
}
