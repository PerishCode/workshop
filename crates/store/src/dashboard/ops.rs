use crate::dashboard::{duration_ms, ratio, round2};
use crate::store::*;
use rusqlite::{Connection, params};
use std::collections::HashMap;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::*;

const VERIFY_PATTERNS: &[&str] = &[
    "cargo test",
    "cargo check",
    "pnpm guard",
    "pnpm test",
    "pnpm -r test",
    "typecheck",
    "pnpm format",
    "vite build",
    "vitest",
    "svelte-check",
    "tsc ",
    " build",
];

const SCRATCH_PATTERNS: &[&str] = &[
    "/tmp/",
    "/private/tmp/",
    "/var/folders/",
    "$tmpdir",
    "${tmpdir}",
    "/scratch/",
    "/.system_generated/",
    "/brain/",
    "/artifacts/",
    "/.local/state/workshop/",
    "/.gemini/",
    "/.codex/",
];

const SCRATCH_PREFIXES: &[&str] = &["tmp/", "scratch/", "brain/", "artifacts/"];

const TAIL_ALLOWANCE_MS: u64 = 10_000;

fn is_scratch_path(detail: &str) -> bool {
    SCRATCH_PATTERNS.iter().any(|p| detail.contains(p))
        || SCRATCH_PREFIXES.iter().any(|p| detail.starts_with(p))
}

#[derive(Clone, Copy)]
pub(crate) struct OpEvent {
    pub at: OffsetDateTime,
    pub seq: i64,
    pub category: &'static str,
}

pub(crate) fn classify(tool: &str, detail: &str) -> Option<&'static str> {
    let t = tool.trim().to_ascii_lowercase();
    let d = detail.trim().to_ascii_lowercase();
    if matches!(
        t.as_str(),
        "inbox" | "timeout" | "retry" | "error" | "warning" | "reroute" | "delegation_blocked"
    ) || d == "delegation_blocked"
    {
        return None;
    }
    if matches!(
        t.as_str(),
        "read_file"
            | "view_file"
            | "view_file_outline"
            | "view_code_item"
            | "grep"
            | "grep_search"
            | "glob"
            | "list_dir"
            | "find_by_name"
            | "read"
            | "search_web"
            | "read_url_content"
            | "read_resource"
            | "fetch"
    ) {
        return Some("read");
    }
    if matches!(
        t.as_str(),
        "edit_file"
            | "write_file"
            | "write_to_file"
            | "replace_file_content"
            | "multi_replace_file_content"
            | "apply_patch"
            | "edit"
            | "write"
    ) {
        return Some(if is_scratch_path(&d) { "other" } else { "edit" });
    }
    if matches!(
        t.as_str(),
        "run_command" | "commandexecution" | "command_execution" | "shell" | "exec" | "bash"
    ) {
        return Some(classify_shell(&d));
    }
    if t.starts_with("browser_") {
        return Some("verify");
    }
    Some("other")
}

fn classify_shell(detail: &str) -> &'static str {
    if VERIFY_PATTERNS.iter().any(|p| detail.contains(p)) {
        return "verify";
    }
    if detail.contains("workshop ") || detail == "workshop" {
        return "orchestrate";
    }
    if detail.contains("git ") || detail == "git" {
        return "git";
    }
    "shell"
}

fn parse_at(raw: &str) -> Option<OffsetDateTime> {
    let parsed: std::result::Result<String, _> = serde_json::from_str(raw);
    let text = match parsed {
        Ok(ref inner) => inner.as_str(),
        Err(_) => raw,
    };
    OffsetDateTime::parse(text, &Rfc3339).ok()
}

pub(crate) fn summarize_events(events: &[OpEvent], end: OffsetDateTime) -> TurnOpsSummary {
    if events.is_empty() {
        return TurnOpsSummary::default();
    }
    let mut total_ops: u64 = 0;
    let mut edit_ops: u64 = 0;
    let mut streaks = Vec::new();
    let mut start = 0;
    while start < events.len() {
        let cat = events[start].category;
        let mut stop = start;
        while stop + 1 < events.len() && events[stop + 1].category == cat {
            stop += 1;
        }
        let ops = (stop - start + 1) as u64;
        let serial_waves = 1
            + ((start + 1)..=stop)
                .filter(|&k| (events[k].at - events[k - 1].at).whole_milliseconds() > 500)
                .count() as u64;
        let dur = if stop + 1 < events.len() {
            duration_ms(events[start].at, events[stop + 1].at)
        } else {
            duration_ms(events[start].at, events[stop].at)
                .saturating_add(duration_ms(events[stop].at, end).min(TAIL_ALLOWANCE_MS))
        };
        total_ops += ops;
        if cat == "edit" {
            edit_ops += ops;
        }
        streaks.push(TurnStreak {
            category: cat.to_string(),
            ops,
            serial_waves,
            duration_ms: dur,
        });
        start = stop + 1;
    }
    TurnOpsSummary {
        total_ops,
        edit_ops,
        streaks,
    }
}

fn query_tool_events(
    db: &Connection,
    sql: &str,
    arg: Option<String>,
) -> Result<HashMap<LeaseId, Vec<OpEvent>>> {
    let mut stmt = db.prepare(sql)?;
    let rows = stmt.query_map([arg], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    let mut map: HashMap<LeaseId, Vec<OpEvent>> = HashMap::new();
    for row in rows {
        let (seq, at_raw, payload_raw) = row?;
        let Some(at) = parse_at(&at_raw) else {
            continue;
        };
        let payload: EventPayload = serde_json::from_str(&payload_raw)?;
        let EventPayload::ToolActivity {
            lease_id,
            tool,
            detail,
        } = payload
        else {
            continue;
        };
        let Some(category) = classify(&tool, &detail) else {
            continue;
        };
        map.entry(lease_id)
            .or_default()
            .push(OpEvent { at, seq, category });
    }
    for list in map.values_mut() {
        list.sort_unstable_by_key(|e| (e.at, e.seq));
    }
    Ok(map)
}

pub(crate) fn resolve_summaries(
    db: &Connection,
    group_id: Option<GroupId>,
    turns: &[Turn],
    now: OffsetDateTime,
) -> Result<Vec<TurnOpsSummary>> {
    let events = if turns.iter().any(|t| t.ops_summary.is_none()) {
        query_tool_events(
            db,
            "SELECT seq, at, payload FROM events
             WHERE (?1 IS NULL OR group_id=?1)
               AND json_extract(payload,'$.type')='tool_activity'
             ORDER BY seq",
            group_id.map(|g| g.to_string()),
        )?
    } else {
        HashMap::new()
    };
    let mut out = Vec::with_capacity(turns.len());
    for turn in turns {
        if let Some(ref summary) = turn.ops_summary {
            out.push(summary.clone());
            continue;
        }
        let end = turn.ended_at.unwrap_or(now);
        let filtered = filter_events(events.get(&turn.lease_id), turn.started_at, end);
        let summary = summarize_events(&filtered, end);
        if turn.ended_at.is_some() {
            persist_summary(db, turn, &summary);
        }
        out.push(summary);
    }
    Ok(out)
}

fn persist_summary(db: &Connection, turn: &Turn, summary: &TurnOpsSummary) {
    let mut sealed = turn.clone();
    sealed.ops_summary = Some(summary.clone());
    let Ok(data) = serde_json::to_string(&sealed) else {
        return;
    };
    let _ = db.execute(
        "UPDATE turns SET data=?1 WHERE id=?2",
        params![data, turn.id.to_string()],
    );
}

fn filter_events(
    list: Option<&Vec<OpEvent>>,
    started_at: OffsetDateTime,
    end: OffsetDateTime,
) -> Vec<OpEvent> {
    let Some(items) = list else {
        return Vec::new();
    };
    items
        .iter()
        .copied()
        .filter(|e| e.at >= started_at && e.at <= end)
        .collect()
}

#[derive(Default)]
struct BucketAcc {
    streaks: u64,
    ops: u64,
    duration_ms: u64,
}

#[derive(Default)]
struct CatAcc {
    ops: u64,
    duration_ms: u64,
    ge3_ops: u64,
    ge3_duration_ms: u64,
    ge2_streaks: u64,
    ge2_waves: u64,
}

fn bucket_index(ops: u64) -> usize {
    match ops {
        0 | 1 => 0,
        2..=3 => 1,
        4..=6 => 2,
        _ => 3,
    }
}

pub(crate) fn aggregate_operations(
    turns: &[Turn],
    summaries: &[TurnOpsSummary],
    agents: &HashMap<AgentId, &Agent>,
) -> OperationsMetrics {
    let mut b_acc = [
        BucketAcc::default(),
        BucketAcc::default(),
        BucketAcc::default(),
        BucketAcc::default(),
    ];
    let mut cats: HashMap<String, CatAcc> = HashMap::new();
    let mut tops: Vec<TopStreak> = Vec::new();
    let mut total_ops: u64 = 0;
    let mut total_streaks: u64 = 0;
    let mut total_duration_ms: u64 = 0;
    let mut ge2_streaks: u64 = 0;
    let mut ge2_waves: u64 = 0;
    let mut serial_ge3_ops: u64 = 0;
    for (turn, summary) in turns.iter().zip(summaries.iter()) {
        let agent_name = agents
            .get(&turn.agent_id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| turn.agent_id.to_string());
        for streak in &summary.streaks {
            total_ops = total_ops.saturating_add(streak.ops);
            total_streaks += 1;
            total_duration_ms = total_duration_ms.saturating_add(streak.duration_ms);
            let bi = bucket_index(streak.ops);
            b_acc[bi].streaks += 1;
            b_acc[bi].ops = b_acc[bi].ops.saturating_add(streak.ops);
            b_acc[bi].duration_ms = b_acc[bi].duration_ms.saturating_add(streak.duration_ms);
            if streak.serial_waves >= 3 {
                serial_ge3_ops = serial_ge3_ops.saturating_add(streak.ops);
            }
            if streak.ops >= 2 {
                ge2_streaks += 1;
                ge2_waves = ge2_waves.saturating_add(streak.serial_waves);
                tops.push(make_top_streak(turn, &agent_name, streak));
            }
            record_category(&mut cats, streak);
        }
    }
    let labels = ["1", "2-3", "4-6", "7+"];
    let buckets: Vec<StreakBucket> = labels
        .iter()
        .zip(b_acc.iter())
        .map(|(name, acc)| StreakBucket {
            bucket: (*name).to_string(),
            streaks: acc.streaks,
            ops: acc.ops,
            duration_ms: acc.duration_ms,
            ops_ratio: ratio(acc.ops, total_ops),
            duration_ratio: ratio(acc.duration_ms, total_duration_ms),
        })
        .collect();
    let ge4_ops = b_acc[2].ops.saturating_add(b_acc[3].ops);
    let ge4_dur = b_acc[2].duration_ms.saturating_add(b_acc[3].duration_ms);
    let by_category = build_categories(cats);
    tops.sort_by(|a, b| {
        b.duration_ms
            .cmp(&a.duration_ms)
            .then_with(|| b.ops.cmp(&a.ops))
            .then_with(|| b.serial_waves.cmp(&a.serial_waves))
            .then_with(|| a.turn_id.cmp(&b.turn_id))
    });
    tops.truncate(5);
    OperationsMetrics {
        total_ops,
        total_streaks,
        total_duration_ms,
        ge4_ops_ratio: ratio(ge4_ops, total_ops),
        ge4_duration_ratio: ratio(ge4_dur, total_duration_ms),
        avg_serial_waves: round2(ge2_waves as f64, ge2_streaks as f64),
        serial_streak_ops_ratio: ratio(serial_ge3_ops, total_ops),
        buckets,
        by_category,
        top_streaks: tops,
        repeated_prefix_alerts_24h: 0,
        firing_prefix_alerts: 0,
    }
}

fn record_category(cats: &mut HashMap<String, CatAcc>, streak: &TurnStreak) {
    let cat = cats.entry(streak.category.clone()).or_default();
    cat.ops = cat.ops.saturating_add(streak.ops);
    cat.duration_ms = cat.duration_ms.saturating_add(streak.duration_ms);
    if streak.ops >= 3 {
        cat.ge3_ops = cat.ge3_ops.saturating_add(streak.ops);
        cat.ge3_duration_ms = cat.ge3_duration_ms.saturating_add(streak.duration_ms);
    }
    if streak.ops >= 2 {
        cat.ge2_streaks += 1;
        cat.ge2_waves = cat.ge2_waves.saturating_add(streak.serial_waves);
    }
}

fn build_categories(cats: HashMap<String, CatAcc>) -> Vec<CategoryStats> {
    let mut out: Vec<CategoryStats> = cats
        .into_iter()
        .map(|(category, acc)| CategoryStats {
            category,
            ops: acc.ops,
            duration_ms: acc.duration_ms,
            streak_ge3_ops: acc.ge3_ops,
            streak_ge3_ops_ratio: ratio(acc.ge3_ops, acc.ops),
            streak_ge3_duration_ms: acc.ge3_duration_ms,
            streak_ge3_duration_ratio: ratio(acc.ge3_duration_ms, acc.duration_ms),
            avg_serial_waves: round2(acc.ge2_waves as f64, acc.ge2_streaks as f64),
        })
        .collect();
    out.sort_by(|a, b| {
        b.duration_ms
            .cmp(&a.duration_ms)
            .then_with(|| b.ops.cmp(&a.ops))
            .then_with(|| a.category.cmp(&b.category))
    });
    out
}

impl Store {
    pub fn summarize_turn_ops(
        &self,
        lease_id: LeaseId,
        started_at: OffsetDateTime,
        ended_at: OffsetDateTime,
    ) -> Result<TurnOpsSummary> {
        let mut events = query_tool_events(
            &self.0,
            "SELECT seq, at, payload FROM events
             WHERE json_extract(payload,'$.type')='tool_activity'
               AND json_extract(payload,'$.data.lease_id')=?1
             ORDER BY seq",
            Some(lease_id.to_string()),
        )?;
        let filtered: Vec<OpEvent> = events
            .remove(&lease_id)
            .unwrap_or_default()
            .into_iter()
            .filter(|e| e.at >= started_at && e.at <= ended_at)
            .collect();
        Ok(summarize_events(&filtered, ended_at))
    }
}

fn make_top_streak(turn: &Turn, agent_name: &str, streak: &TurnStreak) -> TopStreak {
    TopStreak {
        turn_id: turn.id,
        group_id: turn.group_id,
        agent_id: turn.agent_id,
        agent_name: agent_name.to_string(),
        category: streak.category.clone(),
        ops: streak.ops,
        serial_waves: streak.serial_waves,
        duration_ms: streak.duration_ms,
    }
}
