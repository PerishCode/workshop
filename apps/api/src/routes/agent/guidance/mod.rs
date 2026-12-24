use super::*;

const COORDINATE_GUIDANCE: &str = "1x scout is strictly reserved for blind exploration (unknown file/PR/API coordinates) and --watch-pr/--watch-ci watching. Whenever explicit coordinates are known (PR URL, exact file paths, Material UUID, or API endpoint), Leaders MUST dispatch a single-hop 3x/8x worker directly to completion instead of inserting a 1x scout that adds an extra 25x Leader relay turn.";
const SUBMIT_GUIDANCE: &str = "Pricing: 1x micro pi-light (blind exploration and --watch-pr/--watch-ci) or pi-check (read-only checklists, diff scans, log triage, verify, synthesis); ~3x codex-light ⇄ agy-light bounded edits and reasoning investigate; ~8x agy-standard ⇄ codex-sol-standard cross-module (never agy-neon-standard for leaves); ~25x codex-standard heavy engineering. Balance 3x/8x leaves evenly when both pools are healthy (>=25% remaining). Use workshop integrate for merge/rebase/test/install handoffs. Spawn leaves with explicit --template and --task-kind. Add --tier-reason for heavy tiers, micro implement/repair, or pi-light verify. Split tip: run 1x scout -> focused Material -> --from-material into a clean short-context 3x~8x leaf for ~70% quota savings. Known-coordinate rule: 1x scout is strictly reserved for blind exploration (unknown file/PR/API coordinates) and --watch-pr/--watch-ci watching. Whenever explicit coordinates are known (PR URL, exact file paths, Material UUID, or API endpoint), Leaders MUST dispatch a single-hop 3x/8x worker directly to completion instead of inserting a 1x scout that adds an extra 25x Leader relay turn.";

pub(crate) const HEALTHY_POOL_FLOOR_PCT: f64 = 25.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PoolState {
    BothHealthy,
    PreferCodex,
    PreferAgy,
    BothLow,
}

pub(crate) fn submit_guidance() -> &'static str {
    SUBMIT_GUIDANCE
}

pub(crate) fn weekly_remaining_opt(quota: &QuotaSnapshot, id: &str) -> Option<f64> {
    let buckets = &quota.providers.iter().find(|p| p.id == id)?.buckets;
    let is_weekly = |b: &&QuotaBucket| {
        b.window.eq_ignore_ascii_case("7d") || b.window.eq_ignore_ascii_case("weekly")
    };
    buckets
        .iter()
        .filter(is_weekly)
        .map(|b| b.remaining_pct)
        .reduce(f64::min)
        .or_else(|| buckets.iter().map(|b| b.remaining_pct).reduce(f64::min))
}

pub(crate) fn weekly_remaining(quota: &QuotaSnapshot, id: &str) -> f64 {
    weekly_remaining_opt(quota, id).unwrap_or(0.0)
}

pub(crate) fn pool_state(q: &QuotaSnapshot) -> PoolState {
    match (
        weekly_remaining(q, "codex") >= HEALTHY_POOL_FLOOR_PCT,
        weekly_remaining(q, "antigravity") >= HEALTHY_POOL_FLOOR_PCT,
    ) {
        (true, true) => PoolState::BothHealthy,
        (true, false) => PoolState::PreferCodex,
        (false, true) => PoolState::PreferAgy,
        (false, false) => PoolState::BothLow,
    }
}

pub(crate) fn recent_pool_counts(db: &Store, group_id: GroupId) -> (usize, usize) {
    let mut leaves: Vec<Agent> = db
        .list_agents(group_id)
        .unwrap_or_default()
        .into_iter()
        .filter(|a| {
            is_ordinary_leaf(a) && a.tier != Tier::Micro && !a.tags.iter().any(|t| t == "scout")
        })
        .collect();
    leaves.sort_by_key(|a| a.created_at);
    leaves
        .into_iter()
        .rev()
        .take(12)
        .fold((0, 0), |(c, g), a| match a.harness {
            HarnessKind::Codex => (c + 1, g),
            HarnessKind::Antigravity => (c, g + 1),
            HarnessKind::Pi => (c, g),
        })
}

pub(crate) fn balanced_light_template(
    q: &QuotaSnapshot,
    codex_n: usize,
    agy_n: usize,
) -> &'static str {
    let codex_ge = weekly_remaining(q, "codex") >= weekly_remaining(q, "antigravity");
    let use_codex = match pool_state(q) {
        PoolState::PreferCodex => true,
        PoolState::PreferAgy => false,
        PoolState::BothHealthy if codex_n != agy_n => codex_n < agy_n,
        PoolState::BothHealthy | PoolState::BothLow => codex_ge,
    };
    if use_codex {
        "codex-light"
    } else {
        "agy-light"
    }
}

pub(crate) fn balanced_standard_template(
    q: &QuotaSnapshot,
    codex_n: usize,
    agy_n: usize,
) -> &'static str {
    let agy_ge = weekly_remaining(q, "antigravity") >= weekly_remaining(q, "codex");
    let use_agy = match pool_state(q) {
        PoolState::PreferCodex => false,
        PoolState::PreferAgy => true,
        PoolState::BothHealthy if codex_n != agy_n => agy_n < codex_n,
        PoolState::BothHealthy | PoolState::BothLow => agy_ge,
    };
    if use_agy {
        "agy-standard"
    } else {
        "codex-sol-standard"
    }
}

pub(crate) fn standard_pool(quota: &QuotaSnapshot) -> [&'static str; 3] {
    if balanced_standard_template(quota, 0, 0) == "agy-standard" {
        ["agy-standard", "codex-sol-standard", "agy-standard"]
    } else {
        ["codex-sol-standard", "agy-standard", "codex-sol-standard"]
    }
}

pub(crate) fn recommended_pool(q: &QuotaSnapshot, codex_n: usize, agy_n: usize) -> &'static str {
    if balanced_light_template(q, codex_n, agy_n) == "agy-light" {
        "antigravity"
    } else {
        "codex"
    }
}

pub(crate) fn routing_hint(q: &QuotaSnapshot, codex_n: usize, agy_n: usize) -> String {
    let (rec, pool, f) = (
        balanced_light_template(q, codex_n, agy_n),
        recommended_pool(q, codex_n, agy_n),
        HEALTHY_POOL_FLOOR_PCT,
    );
    match pool_state(q) {
        PoolState::BothHealthy => format!(
            "both pools healthy (>={f:.0}%): recommend {rec} (pool: {pool}, recent codex:{codex_n} agy:{agy_n}); alternate 3x codex-light ⇄ agy-light / 8x agy-standard ⇄ codex-sol-standard"
        ),
        PoolState::PreferCodex => format!(
            "agy low (<{f:.0}%): recommend codex-light / codex-sol-standard (pool: {pool}); keep pi-light/pi-check for 1x scout/watch/check"
        ),
        PoolState::PreferAgy => format!(
            "codex low (<{f:.0}%): recommend agy-light / agy-standard (pool: {pool}); keep pi-light/pi-check for 1x scout/watch/check"
        ),
        PoolState::BothLow => format!(
            "both pools low (<{f:.0}%): recommend {rec} (pool: {pool}) for minimal bounded work; prefer pi-light/pi-check for 1x scout/watch/check"
        ),
    }
}

pub(crate) fn group_routing_hint(db: &Store, group_id: GroupId, quota: &QuotaSnapshot) -> String {
    let (codex_recent, agy_recent) = recent_pool_counts(db, group_id);
    routing_hint(quota, codex_recent, agy_recent)
}

pub(crate) fn light_pool(quota: &QuotaSnapshot) -> [&'static str; 3] {
    if balanced_light_template(quota, 0, 0) == "codex-light" {
        ["codex-light", "agy-light", "codex-light"]
    } else {
        ["agy-light", "codex-light", "agy-light"]
    }
}

pub(crate) fn is_ordinary_leaf(agent: &Agent) -> bool {
    !agent.is_leader() && !agent.tags.iter().any(|tag| tag.starts_with("secretary:"))
}

fn step_reminder(db: &Store, agent: &Agent, step: u64) -> String {
    let secretary_group = db.get_secretary_config().ok().and_then(|c| c.group_id);
    let in_secretary = secretary_group == Some(agent.group_id)
        || agent.tags.iter().any(|t| t.starts_with("secretary:"));
    if step == 4 {
        let tail = if in_secretary {
            "workshop secretary dispatch"
        } else {
            "a leaf worker"
        };
        return format!(
            "Pre-reminder: step 4 reached (stay <= 5 steps). Batch remaining read-only checks into one command, or hand off via workshop scout, workshop integrate, or {tail}. {COORDINATE_GUIDANCE}"
        );
    }
    let lead = if step == 6 {
        "Reminder"
    } else {
        "Strong reminder"
    };
    if in_secretary {
        format!(
            "{lead}: step {step} reached (stay <= 5 steps). Hand off via workshop scout, workshop integrate for merge/rebase/test/install, or workshop secretary dispatch with explicit --template and --task-kind. {COORDINATE_GUIDANCE}"
        )
    } else {
        format!(
            "{lead}: step {step} reached (stay <= 5 steps). Hand off via workshop scout, workshop integrate for merge/rebase/test/install, or workshop agent spawn --template <pi-check|codex-light|agy-light|agy-standard|codex-sol-standard> --task-kind <kind> (balance 3x codex-light ⇄ agy-light / 8x agy-standard ⇄ codex-sol-standard), then assign the task. {COORDINATE_GUIDANCE}"
        )
    }
}

fn push_steer(turn: &mut Turn, label: &str, source_ref: &str, text: String) {
    turn.steers.push(TurnSteer {
        id: TurnId::new().to_string(),
        origin: TurnOrigin::System,
        source_label: Some(label.into()),
        source_ref: Some(source_ref.into()),
        text,
        sent_at: Clock::now_utc(),
        output_offset: Some(turn.output.encode_utf16().count()),
        tool_index: turn.tools.len(),
    });
}

fn has_steer(turn: &Turn, source_ref: &str) -> bool {
    turn.steers
        .iter()
        .any(|item| item.source_ref.as_deref() == Some(source_ref))
}

#[cfg(test)]
fn is_guard_steer(steer: &TurnSteer) -> bool {
    steer
        .source_ref
        .as_deref()
        .unwrap_or("")
        .starts_with("guard:step_budget")
}

fn evaluate_steer(db: &Store, agent: Option<Agent>, turn: &mut Turn) -> Option<(Agent, String)> {
    if !matches!(turn.state, TurnState::Started | TurnState::Streaming) {
        return None;
    }
    let agent = agent?;
    let step = turn.effective_tool_count();
    let emit = step == 4 || step == 6 || (step >= 10 && (step - 10) % 4 == 0);
    if is_ordinary_leaf(&agent) || !emit {
        return None;
    }
    let source_ref = if step == 6 {
        "guard:step_budget".into()
    } else {
        format!("guard:step_budget:{step}")
    };
    if has_steer(turn, &source_ref) {
        return None;
    }
    let reminder = step_reminder(db, &agent, step);
    push_steer(turn, "Step Guard", &source_ref, reminder.clone());
    Some((agent, reminder))
}

pub(crate) fn record_tool(
    db: &Store,
    lease_id: LeaseId,
    tool: &str,
    detail: &str,
) -> Api<(bool, Option<(Agent, String)>)> {
    let target = match db.open_turn(lease_id)? {
        Some(turn) => Some(turn),
        None => db.latest_turn(lease_id)?,
    };
    let Some(mut turn) = target else {
        return Ok((false, None));
    };
    if turn
        .tools
        .last()
        .is_some_and(|last| last.tool == tool && last.detail == detail)
    {
        return Ok((false, None));
    }
    turn.tool_count = turn.effective_tool_count().saturating_add(1);
    if turn.tools.len() >= 64 {
        let excess = turn.tools.len() - 63;
        turn.tools.drain(0..excess);
    }
    turn.tools.push(ToolTrace {
        tool: tool.to_string(),
        detail: detail.to_string(),
    });
    let agent = db.get_agent(turn.agent_id)?;
    let steer = evaluate_steer(db, agent, &mut turn);
    db.update_turn(&turn)?;
    Ok((true, steer))
}

#[cfg(test)]
mod tests;
