pub(super) mod command;
#[cfg(test)]
mod commandtests;
mod initiatives;
#[cfg(test)]
mod tests;

use crate::dashboard::{duration_ms, ops, ratio};
use crate::store::Result;
use rusqlite::{Connection, params};
use std::collections::HashMap;
use time::{Duration, OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};
use workshop_core::*;

const COMPACT_MIN_PREV_CONTEXT: u64 = 20_000;
const RECENT_LIMIT: usize = 10;

pub(super) struct ControlTelemetry {
    pub human_turn_latency: HumanTurnLatency,
    pub leader_tool_streak_alerts: LeaderToolStreakAlerts,
    pub compact_recovery_overhead: CompactRecoveryOverhead,
}

#[derive(Clone, Copy)]
struct CompactEvent {
    at: OffsetDateTime,
    seq: i64,
}

fn rfc3339(at: OffsetDateTime) -> String {
    at.to_offset(UtcOffset::UTC)
        .format(&Rfc3339)
        .unwrap_or_default()
}

fn parse_at(raw: &str) -> Option<OffsetDateTime> {
    let parsed: std::result::Result<String, _> = serde_json::from_str(raw);
    let text = match parsed {
        Ok(ref inner) => inner.as_str(),
        Err(_) => raw,
    };
    OffsetDateTime::parse(text, &Rfc3339).ok()
}

pub(super) fn sorted_percentile(sorted: &[u64], pct: usize) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let rank = (pct * sorted.len()).div_ceil(100);
    sorted[rank.saturating_sub(1)]
}

fn turn_tool_counts(turn: &Turn, summary: &TurnOpsSummary) -> (u64, u64) {
    if summary.total_ops > 0 || !summary.streaks.is_empty() {
        let reads = summary
            .streaks
            .iter()
            .filter(|s| s.category == "read")
            .map(|s| s.ops)
            .sum();
        return (summary.total_ops, reads);
    }
    if turn.ops_summary.is_some() || turn.tools.is_empty() {
        return (0, 0);
    }
    let mut total = 0u64;
    let mut reads = 0u64;
    for item in &turn.tools {
        if let Some(cat) = ops::classify(&item.tool, &item.detail) {
            total += 1;
            if cat == "read" {
                reads += 1;
            }
        }
    }
    (total, reads)
}

fn is_compact_tool(tool: &str, detail: &str) -> bool {
    let t = tool.trim().to_ascii_lowercase();
    if matches!(
        t.as_str(),
        "compact"
            | "compaction"
            | "auto_compact"
            | "autocompact"
            | "context_compact"
            | "context_compaction"
            | "contextcompaction"
            | "compact_context"
    ) {
        return true;
    }
    if t.contains("compact")
        && !matches!(
            t.as_str(),
            "read_file"
                | "view_file"
                | "edit_file"
                | "write_file"
                | "run_command"
                | "shell"
                | "bash"
                | "exec"
        )
    {
        return true;
    }
    matches!(t.as_str(), "warning" | "system" | "inbox")
        && detail.trim().to_ascii_lowercase().contains("compact")
}

fn is_compact_prompt(prompt: &str) -> bool {
    let trimmed = prompt.trim_start().to_ascii_lowercase();
    trimmed == "/compact" || trimmed.starts_with("/compact ") || trimmed.starts_with("/compact\n")
}

fn human_latency(
    turns: &[Turn],
    summaries: &[TurnOpsSummary],
    agents: &HashMap<AgentId, &Agent>,
) -> HumanTurnLatency {
    let mut durations = Vec::new();
    let mut slow_count = 0u64;
    let mut slow: Vec<(OffsetDateTime, SlowHumanTurn)> = Vec::new();
    for (turn, summary) in turns.iter().zip(summaries.iter()) {
        if turn.origin != TurnOrigin::Human || turn.state != TurnState::Completed {
            continue;
        }
        let Some(end) = turn.ended_at else {
            continue;
        };
        let dur = duration_ms(turn.started_at, end);
        durations.push(dur);
        if dur <= SLOW_HUMAN_TURN_MS {
            continue;
        }
        slow_count += 1;
        let agent_name = agents
            .get(&turn.agent_id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| turn.agent_id.to_string());
        let (tool_calls, _) = turn_tool_counts(turn, summary);
        slow.push((
            turn.started_at,
            SlowHumanTurn {
                turn_id: turn.id,
                group_id: turn.group_id,
                agent_id: turn.agent_id,
                agent_name,
                duration_ms: dur,
                tool_calls,
                started_at: rfc3339(turn.started_at),
            },
        ));
    }
    durations.sort_unstable();
    slow.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.turn_id.cmp(&b.1.turn_id)));
    slow.truncate(RECENT_LIMIT);
    HumanTurnLatency {
        sample_count: durations.len() as u64,
        p50_ms: sorted_percentile(&durations, 50),
        p90_ms: sorted_percentile(&durations, 90),
        max_ms: durations.last().copied().unwrap_or(0),
        threshold_ms: SLOW_HUMAN_TURN_MS,
        slow_count,
        slow_turns: slow.into_iter().map(|(_, item)| item).collect(),
    }
}

fn leader_alerts(
    turns: &[Turn],
    summaries: &[TurnOpsSummary],
    agents: &HashMap<AgentId, &Agent>,
    now: OffsetDateTime,
) -> LeaderToolStreakAlerts {
    let mut over_budget_turns = 0u64;
    let mut read_heavy_turns = 0u64;
    let mut recent: Vec<(OffsetDateTime, LeaderStreakAlert)> = Vec::new();
    for (turn, summary) in turns.iter().zip(summaries.iter()) {
        if !agents
            .get(&turn.agent_id)
            .is_some_and(|a| super::is_non_leaf(a))
        {
            continue;
        }
        let (tool_calls, read_calls) = turn_tool_counts(turn, summary);
        let over = tool_calls > LEADER_TOOL_BUDGET;
        let heavy = read_calls >= LEADER_READ_HEAVY_OPS;
        if over {
            over_budget_turns += 1;
        }
        if heavy {
            read_heavy_turns += 1;
        }
        if !over && !heavy {
            continue;
        }
        let dur = duration_ms(turn.started_at, turn.ended_at.unwrap_or(now));
        recent.push((
            turn.started_at,
            LeaderStreakAlert {
                turn_id: turn.id,
                group_id: turn.group_id,
                agent_id: turn.agent_id,
                tool_calls,
                read_calls,
                duration_ms: dur,
                started_at: rfc3339(turn.started_at),
            },
        ));
    }
    recent.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.turn_id.cmp(&b.1.turn_id)));
    recent.truncate(RECENT_LIMIT);
    LeaderToolStreakAlerts {
        tool_budget: LEADER_TOOL_BUDGET,
        over_budget_turns,
        read_heavy_turns,
        recent: recent.into_iter().map(|(_, item)| item).collect(),
    }
}

fn query_compact_events(
    db: &Connection,
    group_id: Option<GroupId>,
    min_start: OffsetDateTime,
) -> Result<HashMap<LeaseId, Vec<CompactEvent>>> {
    let cutoff = rfc3339(min_start - Duration::seconds(1));
    let mut stmt = db.prepare(
        "SELECT seq, at, payload FROM events
         WHERE (?1 IS NULL OR group_id=?1)
           AND json_extract(payload,'$.type')='tool_activity'
           AND unixepoch(trim(at,'\"'),'subsec') >= unixepoch(?2,'subsec')
           AND instr(lower(payload),'compact') > 0
         ORDER BY seq",
    )?;
    let rows = stmt.query_map(params![group_id.map(|g| g.to_string()), cutoff], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    let mut map: HashMap<LeaseId, Vec<CompactEvent>> = HashMap::new();
    for row in rows {
        let (seq, at_raw, payload_raw) = row?;
        let Some(at) = parse_at(&at_raw) else {
            continue;
        };
        let Ok(EventPayload::ToolActivity {
            lease_id,
            tool,
            detail,
        }) = serde_json::from_str::<EventPayload>(&payload_raw)
        else {
            continue;
        };
        if is_compact_tool(&tool, &detail) {
            map.entry(lease_id)
                .or_default()
                .push(CompactEvent { at, seq });
        }
    }
    Ok(map)
}

fn count_reads_after_event(
    db: &Connection,
    turn: &Turn,
    after: CompactEvent,
    end: OffsetDateTime,
) -> Result<u64> {
    let end_stamp = rfc3339(end + Duration::seconds(1));
    let mut stmt = db.prepare(
        "SELECT at, payload FROM events
         WHERE group_id=?1
           AND json_extract(payload,'$.type')='tool_activity'
           AND seq > ?2
           AND unixepoch(trim(at,'\"'),'subsec') <= unixepoch(?3,'subsec')
         ORDER BY seq",
    )?;
    let rows = stmt.query_map(
        params![turn.group_id.to_string(), after.seq, end_stamp],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )?;
    let mut reads = 0u64;
    for row in rows {
        let (at_raw, payload_raw) = row?;
        let Some(at) = parse_at(&at_raw) else {
            continue;
        };
        if at < after.at || at > end {
            continue;
        }
        let Ok(EventPayload::ToolActivity {
            lease_id,
            tool,
            detail,
        }) = serde_json::from_str::<EventPayload>(&payload_raw)
        else {
            continue;
        };
        if lease_id == turn.lease_id && ops::classify(&tool, &detail) == Some("read") {
            reads += 1;
        }
    }
    Ok(reads)
}

fn tool_compact_stats(tools: &[ToolTrace]) -> (u64, Option<u64>) {
    let mut first: Option<usize> = None;
    let mut count = 0u64;
    for (idx, item) in tools.iter().enumerate() {
        if is_compact_tool(&item.tool, &item.detail) {
            count += 1;
            if first.is_none() {
                first = Some(idx);
            }
        }
    }
    let Some(pos) = first else {
        return (0, None);
    };
    let reads = tools[pos + 1..]
        .iter()
        .filter(|t| ops::classify(&t.tool, &t.detail) == Some("read"))
        .count() as u64;
    (count, Some(reads))
}

fn turn_compacts(
    db: &Connection,
    turn: &Turn,
    read_calls: u64,
    events: Option<&Vec<CompactEvent>>,
    end: OffsetDateTime,
) -> Result<(u64, u64)> {
    let (tool_count, tool_post_reads) = tool_compact_stats(&turn.tools);
    let (event_count, first_event) = events
        .into_iter()
        .flatten()
        .filter(|ev| ev.at >= turn.started_at && ev.at <= end)
        .fold((0u64, None), |(count, first), ev| {
            (count + 1, first.or(Some(*ev)))
        });
    let prompt_flag = u64::from(is_compact_prompt(&turn.prompt));
    let explicit = tool_count.max(event_count).max(prompt_flag);
    if explicit == 0 {
        return Ok((0, 0));
    }
    let post_reads = if let Some(reads) = tool_post_reads {
        reads
    } else if let Some(ev) = first_event {
        count_reads_after_event(db, turn, ev, end)?
    } else {
        0
    };
    Ok((explicit, post_reads.min(read_calls)))
}

#[derive(Default)]
struct CompactAcc {
    compacts: u64,
    recovery_reads: u64,
    total_reads: u64,
}

fn process_lease_turns(
    db: &Connection,
    list: &mut [(&Turn, &TurnOpsSummary)],
    events: Option<&Vec<CompactEvent>>,
    now: OffsetDateTime,
    acc: &mut CompactAcc,
) -> Result<()> {
    list.sort_by(|a, b| {
        a.0.started_at
            .cmp(&b.0.started_at)
            .then_with(|| a.0.id.cmp(&b.0.id))
    });
    let mut prev_ctx = 0u64;
    let mut pending_recovery = false;
    for (turn, summary) in list.iter() {
        let (_, read_calls) = turn_tool_counts(turn, summary);
        acc.total_reads = acc.total_reads.saturating_add(read_calls);
        let end = turn.ended_at.unwrap_or(now);
        let (explicit, post_reads) = turn_compacts(db, turn, read_calls, events, end)?;
        let cur_ctx = turn.usage.context_used;
        let ctx_drop = !pending_recovery
            && explicit == 0
            && prev_ctx >= COMPACT_MIN_PREV_CONTEXT
            && cur_ctx > 0
            && cur_ctx.saturating_mul(2) <= prev_ctx;
        if pending_recovery {
            acc.recovery_reads = acc.recovery_reads.saturating_add(read_calls);
            pending_recovery = false;
        }
        if explicit > 0 {
            acc.compacts = acc.compacts.saturating_add(explicit);
            acc.recovery_reads = acc.recovery_reads.saturating_add(post_reads);
            pending_recovery = post_reads == 0;
            prev_ctx = if cur_ctx > 0 && cur_ctx.saturating_mul(2) <= prev_ctx {
                cur_ctx
            } else {
                0
            };
        } else if ctx_drop {
            acc.compacts = acc.compacts.saturating_add(1);
            acc.recovery_reads = acc.recovery_reads.saturating_add(read_calls);
            pending_recovery = read_calls == 0;
            prev_ctx = cur_ctx;
        } else if cur_ctx > 0 {
            prev_ctx = cur_ctx;
        }
    }
    Ok(())
}

fn compact_overhead(
    db: &Connection,
    group_id: Option<GroupId>,
    turns: &[Turn],
    summaries: &[TurnOpsSummary],
    now: OffsetDateTime,
) -> Result<CompactRecoveryOverhead> {
    if turns.is_empty() {
        return Ok(CompactRecoveryOverhead::default());
    }
    let min_start = turns.iter().map(|t| t.started_at).min().unwrap_or(now);
    let compact_events = query_compact_events(db, group_id, min_start)?;
    let mut by_lease: HashMap<LeaseId, Vec<(&Turn, &TurnOpsSummary)>> = HashMap::new();
    for (turn, summary) in turns.iter().zip(summaries.iter()) {
        by_lease
            .entry(turn.lease_id)
            .or_default()
            .push((turn, summary));
    }
    let mut acc = CompactAcc::default();
    for (lease_id, mut list) in by_lease {
        process_lease_turns(db, &mut list, compact_events.get(&lease_id), now, &mut acc)?;
    }
    Ok(CompactRecoveryOverhead {
        compact_count: acc.compacts,
        recovery_read_calls: acc.recovery_reads,
        total_read_calls: acc.total_reads,
        recovery_read_ratio: ratio(acc.recovery_reads, acc.total_reads),
    })
}

pub(super) fn aggregate(
    db: &Connection,
    group_id: Option<GroupId>,
    turns: &[Turn],
    summaries: &[TurnOpsSummary],
    agents: &HashMap<AgentId, &Agent>,
    now: OffsetDateTime,
) -> Result<ControlTelemetry> {
    Ok(ControlTelemetry {
        human_turn_latency: human_latency(turns, summaries, agents),
        leader_tool_streak_alerts: leader_alerts(turns, summaries, agents, now),
        compact_recovery_overhead: compact_overhead(db, group_id, turns, summaries, now)?,
    })
}
