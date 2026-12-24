use super::{duration_ms, normalized_usage, ratio};
use crate::store::*;
use std::collections::HashMap;
use time::OffsetDateTime;
use workshop_core::*;

const DEFAULT_STALL_THRESHOLD_MINS: u64 = 60;
const BLOCKER_TERMS: &[&str] = &["阻塞", "未通过", "卡住", "无法继续"];
const EXCERPT_MAX_CHARS: usize = 140;

impl Store {
    pub fn stall_threshold_mins() -> u64 {
        std::env::var("WORKSHOP_STALL_THRESHOLD_MINS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|m| *m > 0)
            .unwrap_or(DEFAULT_STALL_THRESHOLD_MINS)
    }

    pub fn detect_stalled_groups(
        &self,
        now: OffsetDateTime,
        threshold_mins: u64,
    ) -> Result<Vec<StalledGroup>> {
        let secretary_group_id = self.get_secretary_config()?.group_id;
        let groups = self.list_groups()?;
        let agents = self.all_agents()?;
        detect_stalled_groups(
            self,
            &groups,
            &agents,
            secretary_group_id,
            now,
            threshold_mins,
        )
    }
}

pub(super) fn detect_stalled_groups(
    db: &Store,
    groups: &[Group],
    agents: &[Agent],
    secretary_group_id: Option<GroupId>,
    now: OffsetDateTime,
    threshold_mins: u64,
) -> Result<Vec<StalledGroup>> {
    let agent_map: HashMap<AgentId, &Agent> = agents.iter().map(|a| (a.id, a)).collect();
    let threshold_secs = threshold_mins.saturating_mul(60);
    let mut out = Vec::new();
    for group in groups {
        if let Some(item) = check_group_stall(
            db,
            group,
            agents,
            &agent_map,
            secretary_group_id,
            now,
            threshold_secs,
        )? {
            out.push(item);
        }
    }
    out.sort_by(|a, b| {
        b.idle_mins
            .cmp(&a.idle_mins)
            .then_with(|| a.group_id.cmp(&b.group_id))
    });
    Ok(out)
}

fn check_group_stall(
    db: &Store,
    group: &Group,
    agents: &[Agent],
    agent_map: &HashMap<AgentId, &Agent>,
    secretary_group_id: Option<GroupId>,
    now: OffsetDateTime,
    threshold_secs: u64,
) -> Result<Option<StalledGroup>> {
    if !is_ephemeral_active(group, secretary_group_id) {
        return Ok(None);
    }
    let pending =
        db.list_interactions(Some(InteractionStatus::Pending), None, Some(group.id), 1)?;
    if !pending.is_empty() {
        return Ok(None);
    }
    let last_active = db.group_last_activity(group)?;
    let idle_secs = (now - last_active).whole_seconds().max(0) as u64;
    let idle_mins = idle_secs / 60;
    let posts = db.list_posts(group.id, 0)?;
    let latest_leader = posts
        .iter()
        .rev()
        .find(|p| is_leader_post(p, group, agent_map));
    let last_leader_seq = latest_leader.map(|p| p.seq);
    if let Some(post) = latest_leader.filter(|p| has_blocker_signal(&p.body)) {
        let seq = post.seq;
        let reason = "unescalated_blocker".to_string();
        let fingerprint = format!("{}:{reason}:{seq}", group.id);
        return Ok(Some(StalledGroup {
            group_id: group.id,
            group_title: group.title.clone(),
            reason,
            idle_mins,
            last_leader_seq: Some(seq),
            excerpt: Some(sanitize_excerpt(&post.body)),
            fingerprint,
        }));
    }
    if idle_secs < threshold_secs || has_active_turn(db, group.id, agents)? {
        return Ok(None);
    }
    if db.group_has_open_work(group.id)? {
        return Ok(None);
    }
    let reason = "silent_stall".to_string();
    let seq_key = last_leader_seq.unwrap_or(0);
    let fingerprint = format!("{}:{reason}:{seq_key}", group.id);
    Ok(Some(StalledGroup {
        group_id: group.id,
        group_title: group.title.clone(),
        reason,
        idle_mins,
        last_leader_seq,
        excerpt: None,
        fingerprint,
    }))
}

fn is_ephemeral_active(group: &Group, secretary_group_id: Option<GroupId>) -> bool {
    group.status == GroupStatus::Active
        && group.retired_at.is_none()
        && secretary_group_id != Some(group.id)
        && !group
            .labels
            .iter()
            .any(|l| l.eq_ignore_ascii_case("resident"))
}

fn has_active_turn(db: &Store, group_id: GroupId, agents: &[Agent]) -> Result<bool> {
    let busy_agent = agents.iter().any(|a| {
        a.group_id == group_id
            && a.retired_at.is_none()
            && matches!(
                a.turn_state,
                TurnState::Accepted | TurnState::Started | TurnState::Streaming
            )
    });
    if busy_agent {
        return Ok(true);
    }
    Ok(db.list_turns(Some(group_id))?.iter().any(|t| {
        t.ended_at.is_none()
            && matches!(
                t.state,
                TurnState::Accepted | TurnState::Started | TurnState::Streaming
            )
    }))
}

fn is_leader_post(post: &Post, group: &Group, agent_map: &HashMap<AgentId, &Agent>) -> bool {
    if post.origin != PostOrigin::Agent {
        return false;
    }
    let Some(author_id) = post.author_agent_id else {
        return false;
    };
    group.leader_agent_id == Some(author_id)
        || agent_map.get(&author_id).is_some_and(|a| a.is_leader())
}

fn contains_blocked(lower: &str) -> bool {
    let needle = "blocked";
    let bytes = lower.as_bytes();
    let mut start = 0;
    while let Some(pos) = lower[start..].find(needle) {
        let abs = start + pos;
        let before_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let after = abs + needle.len();
        let after_ok = after == bytes.len() || !bytes[after].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn has_blocker_signal(body: &str) -> bool {
    let lower = body.to_lowercase();
    contains_blocked(&lower) || BLOCKER_TERMS.iter().any(|term| lower.contains(term))
}

fn sanitize_excerpt(body: &str) -> String {
    let collapsed = body
        .chars()
        .filter(|c| !c.is_control() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let chars: Vec<char> = collapsed.chars().collect();
    if chars.len() <= EXCERPT_MAX_CHARS {
        collapsed
    } else {
        let mut out: String = chars[..EXCERPT_MAX_CHARS - 1].iter().collect();
        out.push('…');
        out
    }
}

pub(super) fn is_working(agent: &Agent) -> bool {
    matches!(
        agent.turn_state,
        TurnState::Accepted | TurnState::Started | TurnState::Streaming
    )
}

fn is_error(agent: &Agent) -> bool {
    matches!(
        agent.turn_state,
        TurnState::Failed | TurnState::Limited | TurnState::Auth
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fleet(
    groups: &[Group],
    agents: &[Agent],
    group_map: &HashMap<GroupId, &Group>,
    agent_map: &HashMap<AgentId, &Agent>,
    turns: &[Turn],
    summaries: &[TurnOpsSummary],
    inbox_timeouts: u64,
    secretary_group_id: Option<GroupId>,
    now: OffsetDateTime,
) -> FleetMetrics {
    let active_groups = groups
        .iter()
        .filter(|g| g.status == GroupStatus::Active)
        .count();
    let active: Vec<&Agent> = agents.iter().filter(|a| a.retired_at.is_none()).collect();
    let live_leases = active.iter().filter(|a| a.active_lease.is_some()).count();
    let streaming_agents = active.iter().filter(|a| is_working(a)).count();
    let error_agents = active.iter().filter(|a| is_error(a)).count();
    let working_agents = streaming_agents as u64;
    let idle_agents = active
        .iter()
        .filter(|a| a.active_lease.is_some() && !is_working(a) && !is_error(a))
        .count() as u64;
    let mut stalled_turns: Vec<StalledTurn> = turns
        .iter()
        .zip(summaries.iter())
        .filter(|(t, _)| t.ended_at.is_none())
        .filter_map(|(t, summary)| {
            let elapsed_ms = duration_ms(t.started_at, now);
            if elapsed_ms < 480_000 {
                return None;
            }
            let agent = agent_map.get(&t.agent_id);
            let agent_name = agent
                .map(|a| a.name.clone())
                .unwrap_or_else(|| t.agent_id.to_string());
            let group = group_map.get(&t.group_id).copied();
            let role = super::role_of(agent.copied(), group, secretary_group_id).0;
            Some(StalledTurn {
                turn_id: t.id,
                group_id: t.group_id,
                agent_id: t.agent_id,
                agent_name,
                role: role.to_string(),
                elapsed_ms,
                tool_count: summary.total_ops,
            })
        })
        .collect();
    stalled_turns.sort_by(|a, b| {
        b.elapsed_ms
            .cmp(&a.elapsed_ms)
            .then_with(|| a.turn_id.cmp(&b.turn_id))
    });
    FleetMetrics {
        total_groups: groups.len(),
        active_groups,
        total_agents: agents.len(),
        streaming_agents,
        error_agents,
        live_leases,
        active_agents: active.len(),
        retired_agents: agents.len() - active.len(),
        working_agents,
        idle_agents,
        inbox_timeouts,
        stalled_turns,
    }
}

pub(super) fn quality(
    tasks: &[Task],
    turns: &[Turn],
    total_active_ms: u64,
    now: OffsetDateTime,
) -> QualityMetrics {
    let settled: Vec<&Task> = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Settled)
        .collect();
    let open_tasks = tasks.iter().filter(|t| t.status.is_open_work()).count();
    let active_open_tasks = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Open)
        .count() as u64;
    let awaiting_review_tasks = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Submitted)
        .count() as u64;
    let verified_tasks = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Verified)
        .count() as u64;
    let rejected_tasks = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Rejected)
        .count() as u64;
    let cancelled_tasks = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Cancelled)
        .count() as u64;
    let terminal_den = settled.len() as u64 + rejected_tasks + cancelled_tasks;
    let first_pass = settled.iter().filter(|t| t.repair_count == 0).count() as u64;
    let total_repairs: u64 = tasks.iter().map(|t| t.repair_count as u64).sum();
    let mut failed_turns: u64 = 0;
    let mut limited_turns: u64 = 0;
    let mut cancelled_turns: u64 = 0;
    let mut unknown_turns: u64 = 0;
    let mut completed_turns: u64 = 0;
    let mut wasted_ms: u64 = 0;
    let mut wasted_tokens: u64 = 0;
    for turn in turns {
        match turn.state {
            TurnState::Completed => completed_turns += 1,
            TurnState::Failed | TurnState::Auth => failed_turns += 1,
            TurnState::Limited => limited_turns += 1,
            TurnState::Cancelled => cancelled_turns += 1,
            TurnState::Unknown => unknown_turns += 1,
            _ => {}
        }
        if matches!(
            turn.state,
            TurnState::Failed
                | TurnState::Auth
                | TurnState::Unknown
                | TurnState::Cancelled
                | TurnState::Limited
        ) {
            wasted_ms = wasted_ms
                .saturating_add(duration_ms(turn.started_at, turn.ended_at.unwrap_or(now)));
            wasted_tokens = wasted_tokens.saturating_add(normalized_usage(turn).total);
        }
    }
    QualityMetrics {
        total_tasks: tasks.len(),
        open_tasks,
        settled_tasks: settled.len(),
        active_open_tasks,
        awaiting_review_tasks,
        verified_tasks,
        rejected_tasks,
        cancelled_tasks,
        terminal_settlement_rate: ratio(settled.len() as u64, terminal_den),
        first_pass_rate: ratio(first_pass, settled.len() as u64),
        total_repairs,
        failed_turns,
        limited_turns,
        cancelled_turns,
        unknown_turns,
        completed_turns,
        wasted_ms,
        wasted_time_ratio: ratio(wasted_ms, total_active_ms),
        wasted_tokens,
    }
}
