use super::{duration_ms, normalized_usage, ratio};
use std::collections::HashMap;
use time::OffsetDateTime;
use workshop_core::*;

pub(super) fn fleet(
    groups: &[Group],
    agents: &[Agent],
    agent_map: &HashMap<AgentId, &Agent>,
    turns: &[Turn],
    summaries: &[TurnOpsSummary],
    inbox_timeouts: u64,
    now: OffsetDateTime,
) -> FleetMetrics {
    let active_groups = groups
        .iter()
        .filter(|g| g.status == GroupStatus::Active)
        .count();
    let active: Vec<&Agent> = agents.iter().filter(|a| a.retired_at.is_none()).collect();
    let live_leases = active.iter().filter(|a| a.active_lease.is_some()).count();
    let streaming_agents = active
        .iter()
        .filter(|a| {
            matches!(
                a.turn_state,
                TurnState::Accepted | TurnState::Started | TurnState::Streaming
            )
        })
        .count();
    let error_agents = active
        .iter()
        .filter(|a| {
            matches!(
                a.turn_state,
                TurnState::Failed | TurnState::Limited | TurnState::Auth
            )
        })
        .count();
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
            let role = if agent.is_some_and(|a| a.is_leader()) {
                "leader"
            } else {
                "worker"
            };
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
