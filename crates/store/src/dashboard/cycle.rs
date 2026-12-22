use crate::dashboard::{duration_ms, round2};
use crate::store::*;
use rusqlite::Connection;
use std::collections::HashMap;
use time::OffsetDateTime;
use workshop_core::*;

pub(crate) struct Parallelism {
    pub wall_clock_busy_ms: u64,
    pub effective_concurrency: f64,
    pub single_thread_ratio: f64,
}

pub(crate) struct CycleSplit {
    pub avg_task_cycle_ms: u64,
    pub avg_exec_ms: u64,
    pub avg_settle_lag_ms: u64,
    pub p90_task_cycle_ms: u64,
}

pub(crate) fn parallelism(
    turns: &[Turn],
    total_active_ms: u64,
    now: OffsetDateTime,
) -> Parallelism {
    let mut points: Vec<(i128, i64)> = Vec::with_capacity(turns.len() * 2);
    for turn in turns {
        let start = turn.started_at.unix_timestamp_nanos();
        let end = turn.ended_at.unwrap_or(now).unix_timestamp_nanos();
        if end > start {
            points.push((start, 1));
            points.push((end, -1));
        }
    }
    points.sort_unstable_by_key(|p| p.0);
    let (busy_ns, single_ns) = sweep(&points);
    let wall_clock_busy_ms = (busy_ns.max(0) / 1_000_000) as u64;
    let effective_concurrency = round2(total_active_ms as f64, wall_clock_busy_ms as f64);
    let single_thread_ratio = if wall_clock_busy_ms == 0 || busy_ns <= 0 {
        0.0
    } else {
        ((single_ns as f64 / busy_ns as f64) * 10000.0).round() / 10000.0
    };
    Parallelism {
        wall_clock_busy_ms,
        effective_concurrency,
        single_thread_ratio,
    }
}

fn sweep(points: &[(i128, i64)]) -> (i128, i128) {
    let mut active: i64 = 0;
    let mut prev: i128 = 0;
    let mut busy_ns: i128 = 0;
    let mut single_ns: i128 = 0;
    let mut idx = 0;
    while idx < points.len() {
        let ts = points[idx].0;
        if active > 0 && ts > prev {
            let span = ts - prev;
            busy_ns += span;
            if active == 1 {
                single_ns += span;
            }
        }
        while idx < points.len() && points[idx].0 == ts {
            active += points[idx].1;
            idx += 1;
        }
        prev = ts;
    }
    (busy_ns, single_ns)
}

#[derive(Default)]
struct TaskTrace {
    first_submitted: Option<OffsetDateTime>,
    last_submitted: Option<OffsetDateTime>,
    settled: Option<OffsetDateTime>,
}

fn load_task_traces(
    db: &Connection,
    group_id: Option<GroupId>,
) -> Result<HashMap<TaskId, TaskTrace>> {
    let mut stmt = db.prepare(
        "SELECT payload FROM events
         WHERE (?1 IS NULL OR group_id=?1)
           AND json_extract(payload,'$.type')='task_changed'
         ORDER BY seq",
    )?;
    let rows = stmt.query_map([group_id.map(|g| g.to_string())], |r| r.get::<_, String>(0))?;
    let mut traces: HashMap<TaskId, TaskTrace> = HashMap::new();
    for raw in rows {
        let payload: EventPayload = serde_json::from_str(&raw?)?;
        let EventPayload::TaskChanged(task) = payload else {
            continue;
        };
        let entry = traces.entry(task.id).or_default();
        if task.status == TaskStatus::Submitted {
            let at = task.updated_at;
            entry.first_submitted = Some(entry.first_submitted.map_or(at, |cur| cur.min(at)));
            entry.last_submitted = Some(entry.last_submitted.map_or(at, |cur| cur.max(at)));
        } else if task.status == TaskStatus::Settled {
            entry.settled = Some(task.updated_at);
        }
    }
    Ok(traces)
}

pub(crate) fn task_cycles(
    db: &Connection,
    group_id: Option<GroupId>,
    tasks: &[Task],
) -> Result<CycleSplit> {
    let settled: Vec<&Task> = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Settled)
        .collect();
    if settled.is_empty() {
        return Ok(CycleSplit {
            avg_task_cycle_ms: 0,
            avg_exec_ms: 0,
            avg_settle_lag_ms: 0,
            p90_task_cycle_ms: 0,
        });
    }
    let traces = if settled
        .iter()
        .any(|t| t.submitted_at.is_none() || t.settled_at.is_none())
    {
        load_task_traces(db, group_id)?
    } else {
        HashMap::new()
    };
    let mut cycles: Vec<u64> = Vec::with_capacity(settled.len());
    let mut cycle_sum: u64 = 0;
    let mut exec_sum: u64 = 0;
    let mut lag_sum: u64 = 0;
    for task in &settled {
        let trace = traces.get(&task.id);
        let settled_at = task
            .settled_at
            .or_else(|| trace.and_then(|t| t.settled))
            .unwrap_or(task.updated_at);
        let first = task
            .submitted_at
            .or_else(|| trace.and_then(|t| t.first_submitted));
        let last = trace.and_then(|t| t.last_submitted).or(task.submitted_at);
        let cycle = duration_ms(task.created_at, settled_at);
        let exec = match first {
            Some(sub) => duration_ms(task.created_at, sub),
            None => duration_ms(task.created_at, task.updated_at),
        };
        let lag = match last {
            Some(sub) => duration_ms(sub, settled_at),
            None => 0,
        };
        cycles.push(cycle);
        cycle_sum = cycle_sum.saturating_add(cycle);
        exec_sum = exec_sum.saturating_add(exec);
        lag_sum = lag_sum.saturating_add(lag);
    }
    cycles.sort_unstable();
    let rank = (90 * cycles.len()).div_ceil(100);
    let p90_task_cycle_ms = cycles[rank.saturating_sub(1)];
    let count = settled.len() as u64;
    Ok(CycleSplit {
        avg_task_cycle_ms: cycle_sum / count,
        avg_exec_ms: exec_sum / count,
        avg_settle_lag_ms: lag_sum / count,
        p90_task_cycle_ms,
    })
}
