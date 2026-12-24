use super::initiatives::{
    canonical_status, classify_dispatches, load_active_timers, load_non_cancelled_dispatches,
    load_pending_wakes, pick_focus, resolve_attribution, status_rank, timer_summary_by_group,
};
use super::rfc3339;
use crate::dashboard::fleet::is_working;
use crate::store::{Result, many};
use rusqlite::Connection;
use std::collections::{BTreeMap, HashMap, HashSet};
use time::{Duration, OffsetDateTime};
use workshop_core::*;

const RECENT_FIRING_LIMIT: usize = 8;

pub(crate) struct CommandTelemetry {
    pub command: DashboardCommandSummary,
    pub repeated_prefix_alerts_24h: u64,
    pub firing_prefix_alerts: u64,
}

#[derive(Default)]
struct AlertRollup {
    summary: DashboardAlertSummary,
    repeated_prefix_24h: u64,
    firing_prefix: u64,
    firing_by_group: HashMap<GroupId, u64>,
    last_alert_by_group: HashMap<GroupId, OffsetDateTime>,
}

fn load_alerts(db: &Connection, group_id: Option<GroupId>) -> Result<Vec<InternalAlert>> {
    let sql = "SELECT data FROM internal_alerts WHERE (?1 IS NULL OR source_group_id=?1) ORDER BY last_fired_at DESC, id DESC";
    many(db, sql, [group_id.map(|g| g.to_string())])
}

fn load_pending_interactions(
    db: &Connection,
    group_id: Option<GroupId>,
) -> Result<Vec<Interaction>> {
    let sql = "SELECT data FROM interactions WHERE status='pending' AND (?1 IS NULL OR source_group_id=?1 OR json_extract(data,'$.holder_group_id')=?1) ORDER BY rowid DESC";
    many(db, sql, [group_id.map(|g| g.to_string())])
}

fn record_deputy(
    deputies: &mut BTreeMap<AgentId, DeputyAlertLoad>,
    alert: &InternalAlert,
    agents: &HashMap<AgentId, &Agent>,
    is_firing: bool,
    is_resolved: bool,
) {
    let Some(rid) = alert.routed_agent_id else {
        return;
    };
    let entry = deputies.entry(rid).or_insert_with(|| DeputyAlertLoad {
        routed_agent_id: rid.to_string(),
        agent_name: agents
            .get(&rid)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| rid.to_string()),
        ..Default::default()
    });
    if is_firing {
        entry.firing_count += 1;
        entry.high_count += u64::from(alert.severity == AlertSeverity::High);
    }
    entry.resolved_window += u64::from(is_resolved);
}

fn record_firing<'a>(
    out: &mut AlertRollup,
    firing: &mut Vec<&'a InternalAlert>,
    alert: &'a InternalAlert,
) {
    out.summary.firing_total += 1;
    if alert.severity == AlertSeverity::High {
        out.summary.firing_high += 1;
    } else {
        out.summary.firing_warn += 1;
    }
    if let Some(gid) = alert.source_group_id {
        *out.firing_by_group.entry(gid).or_default() += 1;
        let slot = out
            .last_alert_by_group
            .entry(gid)
            .or_insert(alert.last_fired_at);
        *slot = (*slot).max(alert.last_fired_at);
    }
    firing.push(alert);
}

fn to_alert_item(
    a: &InternalAlert,
    groups: &HashMap<GroupId, &Group>,
    agents: &HashMap<AgentId, &Agent>,
) -> DashboardAlertItem {
    DashboardAlertItem {
        id: a.id.to_string(),
        kind: a.kind.as_str().to_string(),
        severity: a.severity.as_str().to_string(),
        state: a.state.as_str().to_string(),
        occurrences: a.occurrences,
        summary: a.summary.clone(),
        source_group_id: a.source_group_id.map(|g| g.to_string()),
        source_group_title: a
            .source_group_id
            .and_then(|g| groups.get(&g).map(|row| row.title.clone())),
        routed_agent_id: a.routed_agent_id.map(|id| id.to_string()),
        routed_agent_name: a
            .routed_agent_id
            .and_then(|id| agents.get(&id).map(|row| row.name.clone())),
        last_fired_at: rfc3339(a.last_fired_at),
    }
}

fn rollup_alerts(
    alerts: &[InternalAlert],
    groups: &HashMap<GroupId, &Group>,
    agents: &HashMap<AgentId, &Agent>,
    cutoff: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> AlertRollup {
    let cutoff_24h = now - Duration::hours(24);
    let mut out = AlertRollup::default();
    let mut deputies: BTreeMap<AgentId, DeputyAlertLoad> = BTreeMap::new();
    let mut firing: Vec<&InternalAlert> = Vec::new();
    for alert in alerts {
        let is_firing = alert.state == AlertState::Firing;
        let is_resolved = alert.state == AlertState::Resolved
            && alert
                .resolved_at
                .is_some_and(|at| cutoff.is_none_or(|c| at >= c));
        let in_window = is_firing
            || is_resolved
            || cutoff.is_none_or(|c| alert.last_fired_at >= c || alert.first_fired_at >= c);
        if alert.kind == AlertKind::ToolCallRepeatedPrefix {
            let recent = alert.last_fired_at >= cutoff_24h || alert.first_fired_at >= cutoff_24h;
            out.repeated_prefix_24h += u64::from(recent);
            out.firing_prefix += u64::from(is_firing);
        }
        if is_firing {
            record_firing(&mut out, &mut firing, alert);
        }
        out.summary.resolved_window += u64::from(is_resolved);
        if in_window {
            let suppressed = alert.occurrences.saturating_sub(1);
            out.summary.suppressed_occurrences_window = out
                .summary
                .suppressed_occurrences_window
                .saturating_add(suppressed);
        }
        if is_firing || is_resolved {
            record_deputy(&mut deputies, alert, agents, is_firing, is_resolved);
        }
    }
    let mut by_deputy: Vec<DeputyAlertLoad> = deputies.into_values().collect();
    by_deputy.sort_by(|a, b| {
        (b.firing_count, b.high_count, b.resolved_window)
            .cmp(&(a.firing_count, a.high_count, a.resolved_window))
            .then_with(|| a.agent_name.cmp(&b.agent_name))
            .then_with(|| a.routed_agent_id.cmp(&b.routed_agent_id))
    });
    firing.sort_by(|a, b| {
        (b.severity, b.last_fired_at, b.id).cmp(&(a.severity, a.last_fired_at, a.id))
    });
    firing.truncate(RECENT_FIRING_LIMIT);
    out.summary.by_deputy = by_deputy;
    out.summary.recent_firing = firing
        .into_iter()
        .map(|a| to_alert_item(a, groups, agents))
        .collect();
    out
}

#[allow(clippy::too_many_arguments)]
fn group_initiative(
    group: &Group,
    agents: &[Agent],
    agent_map: &HashMap<AgentId, &Agent>,
    tasks: &[Task],
    turns: &[Turn],
    dispatches: &[Dispatch],
    interactions: &[Interaction],
    alerts: &AlertRollup,
    next_timers: &HashMap<GroupId, String>,
    secretary_group_id: Option<GroupId>,
    now: OffsetDateTime,
) -> (OffsetDateTime, ActiveInitiativeGroup) {
    let gid = group.id;
    let mut last = group
        .last_hint_at
        .map_or(group.updated_at, |h| h.max(group.updated_at));
    let mut active_open_tasks = 0u64;
    let mut awaiting_review_tasks = 0u64;
    let mut open_task_ids: HashSet<TaskId> = HashSet::new();
    for task in tasks.iter().filter(|t| t.group_id == gid) {
        last = last.max(task.updated_at);
        if matches!(task.status, TaskStatus::Open | TaskStatus::Repairing) {
            open_task_ids.insert(task.id);
        }
        active_open_tasks += u64::from(task.status == TaskStatus::Open);
        awaiting_review_tasks += u64::from(task.status == TaskStatus::Submitted);
    }
    let working_agents = agents
        .iter()
        .filter(|a| a.group_id == gid && a.retired_at.is_none() && is_working(a))
        .count() as u64;
    for turn in turns.iter().filter(|t| t.group_id == gid) {
        last = last.max(
            turn.ended_at
                .unwrap_or(turn.started_at)
                .max(turn.started_at),
        );
    }
    let has_active_work = active_open_tasks > 0 || working_agents > 0;
    let dispatch_stats = classify_dispatches(dispatches, gid, &open_task_ids, has_active_work, now);
    if let Some(at) = dispatch_stats.latest_activity {
        last = last.max(at);
    }
    let latest_dispatch = dispatch_stats
        .latest_queued
        .or(dispatch_stats.latest_live_delivered);
    let mut blocked_interactions = 0u64;
    for i in interactions.iter().filter(|i| i.source_group_id == gid) {
        blocked_interactions += 1;
        last = last.max(i.updated_at);
    }
    let firing_alerts = alerts.firing_by_group.get(&gid).copied().unwrap_or(0);
    if let Some(alert_at) = alerts.last_alert_by_group.get(&gid) {
        last = last.max(*alert_at);
    }
    let status = canonical_status(
        blocked_interactions,
        firing_alerts,
        working_agents,
        awaiting_review_tasks,
        dispatch_stats.queued,
        active_open_tasks,
    );
    let (current_focus, current_focus_kind) = if status == "idle" {
        (None, None)
    } else {
        let focus = pick_focus(gid, interactions, tasks, latest_dispatch);
        (focus.text, focus.kind)
    };
    let (deputy_label, domain_label) =
        resolve_attribution(group, dispatches, agent_map, secretary_group_id);
    let active_dispatches = dispatch_stats.queued + dispatch_stats.live_delivered;
    (
        last,
        ActiveInitiativeGroup {
            group_id: gid.to_string(),
            title: group.title.clone(),
            is_secretary: secretary_group_id == Some(gid),
            status: status.to_string(),
            current_focus,
            current_focus_kind,
            deputy_label,
            domain_label,
            active_open_tasks,
            awaiting_review_tasks,
            active_dispatches,
            queued_dispatches: dispatch_stats.queued,
            working_agents,
            blocked_interactions,
            pending_decisions: blocked_interactions,
            firing_alerts,
            latest_dispatch_summary: latest_dispatch.map(|d| d.summary.clone()),
            next_timer_at: next_timers.get(&gid).cloned(),
            last_activity_at: Some(rfc3339(last)),
        },
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn aggregate(
    db: &Connection,
    group_id: Option<GroupId>,
    groups: &[Group],
    agents: &[Agent],
    agent_map: &HashMap<AgentId, &Agent>,
    tasks: &[Task],
    turns: &[Turn],
    secretary_group_id: Option<GroupId>,
    cutoff: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> Result<CommandTelemetry> {
    let alerts = load_alerts(db, group_id)?;
    let dispatches = load_non_cancelled_dispatches(db, group_id)?;
    let interactions = load_pending_interactions(db, group_id)?;
    let timers = load_active_timers(db, group_id)?;
    let wakes = load_pending_wakes(db, group_id)?;
    let (timer_counts, next_timers) = timer_summary_by_group(&timers, &wakes);
    let group_map: HashMap<GroupId, &Group> = groups.iter().map(|g| (g.id, g)).collect();
    let alert_rollup = rollup_alerts(&alerts, &group_map, agent_map, cutoff, now);
    let mut active_rows = Vec::new();
    let mut idle_rows = Vec::new();
    let mut active_dispatches_total = 0u64;
    let mut queued_dispatches_total = 0u64;
    let mut active_timers_total = 0u64;
    for g in groups.iter().filter(|g| g.status != GroupStatus::Archived) {
        let (last, item) = group_initiative(
            g,
            agents,
            agent_map,
            tasks,
            turns,
            &dispatches,
            &interactions,
            &alert_rollup,
            &next_timers,
            secretary_group_id,
            now,
        );
        active_dispatches_total += item.active_dispatches;
        queued_dispatches_total += item.queued_dispatches;
        active_timers_total += timer_counts.get(&g.id).copied().unwrap_or(0);
        if item.status == "idle" {
            idle_rows.push((last, item));
        } else {
            active_rows.push((last, item));
        }
    }
    active_rows.sort_by(|(at_a, a), (at_b, b)| {
        (status_rank(&b.status), at_b)
            .cmp(&(status_rank(&a.status), at_a))
            .then_with(|| a.group_id.cmp(&b.group_id))
    });
    idle_rows
        .sort_by(|(at_a, a), (at_b, b)| at_b.cmp(at_a).then_with(|| a.group_id.cmp(&b.group_id)));
    let idle_groups_count = idle_rows.len() as u64;
    let initiatives = DashboardInitiativesSummary {
        pending_interactions: interactions.len() as u64,
        active_dispatches: active_dispatches_total,
        queued_dispatches: queued_dispatches_total,
        active_timers: active_timers_total,
        idle_groups_count,
        active_groups: active_rows.into_iter().map(|(_, item)| item).collect(),
        idle_groups: idle_rows.into_iter().map(|(_, item)| item).collect(),
    };
    Ok(CommandTelemetry {
        repeated_prefix_alerts_24h: alert_rollup.repeated_prefix_24h,
        firing_prefix_alerts: alert_rollup.firing_prefix,
        command: DashboardCommandSummary {
            alerts: alert_rollup.summary,
            initiatives,
        },
    })
}
