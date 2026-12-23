use super::{HierarchyHint, RuntimeBridge, log::log_line};
use crate::*;
use std::{
    collections::HashSet,
    sync::{Mutex as SyncMutex, OnceLock},
};
use time::format_description::well_known::Rfc3339;
use workshop_runtime::profile::{DEFAULT_AGY_COMPACT, NON_LEAF_AGY_COMPACT};

pub const HARD_NON_LEAF_THRESHOLD: u64 = 110_000;
pub const HARD_LEAF_THRESHOLD: u64 = 180_000;
pub const SOFT_NON_LEAF_THRESHOLD: u64 = 80_000;
pub const HARD_COOLDOWN_SECS: i64 = 180;
pub const SOFT_COOLDOWN_SECS: i64 = 300;
pub const AUTO_COMPACT_LABEL: &str = "auto_compact";
pub const HARD_COMPACT_REASON: &str = "hard_ceiling";
pub const SOFT_COMPACT_REASON: &str = "soft_wave_idle";
pub const MILESTONE_COMPACT_PROMPT: &str = "/compact Preserve active goals, open decisions, task states, material references, and exact identifiers.";

static IN_FLIGHT: OnceLock<SyncMutex<HashSet<AgentId>>> = OnceLock::new();

struct Claim(AgentId);

impl Claim {
    fn take(agent_id: AgentId) -> Option<Self> {
        let mut set = IN_FLIGHT
            .get_or_init(|| SyncMutex::new(HashSet::new()))
            .lock()
            .unwrap();
        set.insert(agent_id).then_some(Self(agent_id))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        if let Some(set) = IN_FLIGHT.get() {
            set.lock().unwrap().remove(&self.0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Hard,
    Soft,
}

impl Level {
    fn slug(self) -> &'static str {
        match self {
            Self::Hard => "hard",
            Self::Soft => "soft",
        }
    }

    fn reason(self) -> &'static str {
        match self {
            Self::Hard => HARD_COMPACT_REASON,
            Self::Soft => SOFT_COMPACT_REASON,
        }
    }

    fn cooldown_secs(self) -> i64 {
        match self {
            Self::Hard => HARD_COOLDOWN_SECS,
            Self::Soft => SOFT_COOLDOWN_SECS,
        }
    }
}

struct Candidate {
    agent: Agent,
    lease_id: LeaseId,
    level: Level,
    ctx: u64,
    threshold: u64,
    has_pending_inbox: bool,
}

struct Skip {
    ctx: u64,
    reason: &'static str,
}

fn skip(ctx: u64, reason: &'static str) -> std::result::Result<Candidate, Skip> {
    Err(Skip { ctx, reason })
}

pub fn is_non_leaf_seat(agent: &Agent) -> bool {
    agent.is_leader() || agent.tags.iter().any(|t| t.starts_with("secretary:"))
}

pub fn default_for(agent: &Agent, hierarchy: &HierarchyHint) -> String {
    if is_non_leaf_seat(agent) || !matches!(hierarchy, HierarchyHint::None) {
        NON_LEAF_AGY_COMPACT.into()
    } else {
        DEFAULT_AGY_COMPACT.into()
    }
}

fn is_compact_prompt(prompt: &str) -> bool {
    let trimmed = prompt.trim_start().to_ascii_lowercase();
    trimmed == "/compact" || trimmed.starts_with("/compact ") || trimmed.starts_with("/compact\n")
}

pub fn is_compact_turn(turn: &Turn) -> bool {
    turn.source_label.as_deref() == Some(AUTO_COMPACT_LABEL)
        || matches!(
            turn.source_ref.as_deref(),
            Some(HARD_COMPACT_REASON | SOFT_COMPACT_REASON | "milestone_wave_idle")
        )
        || is_compact_prompt(&turn.prompt)
}

fn reentry_reason(turns: &[Turn], latest: &Turn, now: Clock, level: Level) -> Option<&'static str> {
    if is_compact_turn(latest) {
        return Some("compact_turn_latest");
    }
    let cooldown = time::Duration::seconds(level.cooldown_secs());
    for prior in turns.iter().rev().skip(1) {
        if !is_compact_turn(prior) {
            continue;
        }
        let ref_at = prior.ended_at.unwrap_or(prior.started_at);
        if now - ref_at < cooldown {
            return Some(match level {
                Level::Hard => "cooldown_hard",
                Level::Soft => "cooldown_soft",
            });
        }
    }
    None
}

fn has_own_open_task(db: &Store, group_id: GroupId, agent_id: AgentId) -> bool {
    db.list_tasks(group_id).ok().is_some_and(|tasks| {
        tasks
            .iter()
            .any(|t| t.assignee_agent_id == agent_id && t.status.is_open_work())
    })
}

fn idle_for_compact(state: TurnState) -> bool {
    matches!(
        state,
        TurnState::Completed | TurnState::Cancelled | TurnState::Queued
    )
}

fn terminal_idle(state: TurnState) -> bool {
    matches!(state, TurnState::Completed | TurnState::Cancelled)
}

fn check_candidate(
    db: &Store,
    inbox: &inbox::Inbox,
    agent_id: AgentId,
    now: Clock,
    allow_soft: bool,
) -> Option<std::result::Result<Candidate, Skip>> {
    let agent = db.get_agent(agent_id).ok().flatten()?;
    if agent.is_retired() {
        return None;
    }
    let has_pending_inbox = inbox.has_items(agent_id);
    if !idle_for_compact(agent.turn_state) {
        return Some(skip(0, "not_idle"));
    }
    let lease_id = agent.active_lease?;
    if db.open_turn(lease_id).ok().flatten().is_some() {
        return Some(skip(0, "open_turn"));
    }
    let turns = db
        .list_turns_page(agent.group_id, Some(agent_id), None, None, 20)
        .ok()?
        .items;
    if turns.iter().any(|t| t.ended_at.is_none()) {
        return Some(skip(0, "open_turn"));
    }
    let latest = turns.last()?;
    let ctx = latest.usage.context_used;
    if latest.lease_id != lease_id {
        return Some(skip(ctx, "lease_mismatch"));
    }
    if !terminal_idle(latest.state) {
        return Some(skip(ctx, "latest_not_idle"));
    }
    if is_compact_turn(latest) {
        return Some(skip(ctx, "compact_turn_latest"));
    }
    let non_leaf = is_non_leaf_seat(&agent);
    let hard_threshold = if non_leaf {
        HARD_NON_LEAF_THRESHOLD
    } else {
        HARD_LEAF_THRESHOLD
    };
    if ctx >= hard_threshold {
        if let Some(reason) = reentry_reason(&turns, latest, now, Level::Hard) {
            return Some(skip(ctx, reason));
        }
        return Some(Ok(Candidate {
            agent,
            lease_id,
            level: Level::Hard,
            ctx,
            threshold: hard_threshold,
            has_pending_inbox,
        }));
    }
    if !allow_soft {
        return Some(skip(ctx, "below_hard_threshold"));
    }
    if !non_leaf {
        return Some(skip(ctx, "below_leaf_hard_threshold"));
    }
    if ctx < SOFT_NON_LEAF_THRESHOLD {
        return Some(skip(ctx, "below_threshold"));
    }
    if has_pending_inbox {
        return Some(skip(ctx, "pending_inbox"));
    }
    if let Some(reason) = reentry_reason(&turns, latest, now, Level::Soft) {
        return Some(skip(ctx, reason));
    }
    if has_own_open_task(db, agent.group_id, agent_id) {
        return Some(skip(ctx, "own_open_task"));
    }
    Some(Ok(Candidate {
        agent,
        lease_id,
        level: Level::Soft,
        ctx,
        threshold: SOFT_NON_LEAF_THRESHOLD,
        has_pending_inbox: false,
    }))
}

fn log_skip(agent_id: AgentId, info: Skip) {
    if info.ctx >= SOFT_NON_LEAF_THRESHOLD {
        log_line(
            "compact",
            &format!(
                "compact_skipped agent_id={agent_id} ctx={} reason={}",
                info.ctx, info.reason
            ),
        );
    }
}

fn record_compact_turn(
    db: &Store,
    agent: &Agent,
    lease: &Lease,
    level: Level,
    now: Clock,
) -> Api<Turn> {
    let fresh = Turn {
        id: TurnId::new(),
        group_id: lease.group_id,
        agent_id: agent.id,
        lease_id: lease.id,
        template_id: agent.template_id,
        harness: lease.harness,
        model: lease.model.clone(),
        state: agent.turn_state,
        origin: TurnOrigin::System,
        source_label: Some(AUTO_COMPACT_LABEL.into()),
        source_ref: Some(level.reason().into()),
        trigger_task_id: None,
        prompt: MILESTONE_COMPACT_PROMPT.into(),
        steers: Vec::new(),
        output: String::new(),
        tools: Vec::new(),
        tool_outputs: Vec::new(),
        tool_count: 0,
        stdout_bytes: 0,
        usage: TokenUsage::default(),
        started_at: now,
        ended_at: None,
        ops_summary: None,
        error: None,
    };
    db.create_turn(&fresh)?;
    Ok(fresh)
}

fn record_telemetry(db: &mut Store, agent: &Agent, level: Level, now: Clock) {
    let ts = now.format(&Rfc3339).unwrap_or_default();
    let event = TelemetryEvent {
        ts,
        component: "runtime".into(),
        action: AUTO_COMPACT_LABEL.into(),
        label: Some(level.reason().into()),
        track: Some(agent.id.to_string()),
        surface: Some(agent.harness.slug().into()),
        group_id: Some(agent.group_id.to_string()),
        duration_ms: None,
    };
    let _ = db.insert_telemetry(&[event]);
}

async fn trigger(app: &App, agent_id: AgentId, allow_soft: bool) -> bool {
    let Some(_claim) = Claim::take(agent_id) else {
        return false;
    };
    let lease_hint = {
        let db = app.db.lock().await;
        match check_candidate(&db, &app.inbox, agent_id, Clock::now_utc(), allow_soft) {
            Some(Ok(c)) => c.lease_id,
            Some(Err(info)) => {
                log_skip(agent_id, info);
                return false;
            }
            None => return false,
        }
    };
    let Ok(_operation) = app.operation(agent_id).await else {
        return false;
    };
    let _prompt_guard = app.prompt_lock(lease_hint).await;
    let candidate = {
        let db = app.db.lock().await;
        match check_candidate(&db, &app.inbox, agent_id, Clock::now_utc(), allow_soft) {
            Some(Ok(c)) => c,
            Some(Err(info)) => {
                log_skip(agent_id, info);
                return false;
            }
            None => return false,
        }
    };
    if candidate.lease_id != lease_hint
        || (candidate.level == Level::Soft && app.inbox.has_items(agent_id))
    {
        return false;
    }
    let Ok(next_state) = app
        .bridge
        .prompt(&candidate.agent, MILESTONE_COMPACT_PROMPT.into(), false)
        .await
    else {
        return false;
    };
    let mut db = app.db.lock().await;
    let Ok(Some(mut agent)) = db.get_agent(agent_id) else {
        return false;
    };
    if agent.is_retired() || agent.active_lease != Some(lease_hint) {
        return false;
    }
    let now = Clock::now_utc();
    app.inbox.touch(agent_id);
    agent.turn_state = next_state;
    if db.update_agent(&agent).is_err() {
        return false;
    }
    if let Ok(Some(lease)) = db.get_lease(lease_hint)
        && let Ok(turn) = record_compact_turn(&db, &agent, &lease, candidate.level, now)
    {
        record_telemetry(&mut db, &agent, candidate.level, now);
        log_line(
            "compact",
            &format!(
                "compact_triggered agent_id={} tier={} reason={} ctx={} threshold={} has_pending_inbox={} context_at_start={} compacted=true",
                agent.id,
                candidate.level.slug(),
                candidate.level.reason(),
                candidate.ctx,
                candidate.threshold,
                candidate.has_pending_inbox,
                candidate.ctx,
            ),
        );
        let _ = app.emit(&db, Some(agent.group_id), EventPayload::TurnChanged(turn));
    }
    let _ = app.emit(
        &db,
        Some(agent.group_id),
        EventPayload::AgentChanged(agent.clone()),
    );
    true
}

pub async fn maybe_trigger_hard(app: &App, agent_id: AgentId) -> bool {
    trigger(app, agent_id, false).await
}

pub async fn maybe_trigger_milestone(app: &App, agent_id: AgentId) -> bool {
    trigger(app, agent_id, true).await
}

#[cfg(test)]
mod tests;
