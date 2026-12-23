mod canary;
mod control;
mod cycle;
mod fleet;
mod ops;
mod telemetry;

use crate::store::*;
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, HashMap};
use time::OffsetDateTime;
use workshop_core::*;

pub(super) fn is_deputy(agent: &Agent) -> bool {
    agent.tags.iter().any(|t| t == "secretary:deputy")
}

pub(super) fn is_non_leaf(agent: &Agent) -> bool {
    agent.is_leader() || is_deputy(agent)
}

pub(super) fn role_of(
    agent: Option<&Agent>,
    secretary_group_id: Option<GroupId>,
) -> (&'static str, &'static str) {
    let Some(a) = agent else {
        return ("worker", "Worker");
    };
    if a.is_leader() {
        if secretary_group_id == Some(a.group_id) {
            ("chief", "Chief")
        } else {
            ("leader", "Leader")
        }
    } else if is_deputy(a) {
        ("deputy", "Deputy")
    } else {
        ("worker", "Worker")
    }
}

pub(crate) fn duration_ms(start: OffsetDateTime, end: OffsetDateTime) -> u64 {
    let diff = (end - start).whole_milliseconds();
    if diff > 0 { diff as u64 } else { 0 }
}

pub(crate) fn ratio(num: u64, den: u64) -> f64 {
    if den == 0 {
        0.0
    } else {
        (num as f64 / den as f64 * 10000.0).round() / 10000.0
    }
}

pub(crate) fn round2(num: f64, den: f64) -> f64 {
    if den == 0.0 {
        0.0
    } else {
        (num / den * 100.0).round() / 100.0
    }
}

pub(crate) fn normalized_usage(turn: &Turn) -> TokenUsage {
    let mut usage = turn.usage.clone();
    let sum = usage
        .input
        .saturating_add(usage.cached)
        .saturating_add(usage.output);
    let agy = turn.harness == HarnessKind::Antigravity && usage.total >= sum;
    if usage.cached > 0 && (usage.cached > usage.input || agy) {
        usage.input = usage.input.saturating_add(usage.cached);
    }
    usage
}

fn is_ended(turn: &Turn) -> bool {
    turn.ended_at.is_some()
        || matches!(
            turn.state,
            TurnState::Completed
                | TurnState::Cancelled
                | TurnState::Failed
                | TurnState::Limited
                | TurnState::Auth
                | TurnState::Unknown
        )
}

fn bucket(
    map: &mut BTreeMap<String, UsageBucket>,
    key: String,
    label: String,
    turn: &Turn,
    usage: &TokenUsage,
    dur: u64,
) {
    let entry = map.entry(key.clone()).or_insert_with(|| UsageBucket {
        key,
        label,
        ..Default::default()
    });
    entry.turns += 1;
    if turn.state == TurnState::Completed {
        entry.completed_turns += 1;
    }
    if is_ended(turn) {
        entry.ended_turns += 1;
    }
    entry.success_rate = ratio(entry.completed_turns, entry.ended_turns);
    entry.usage.add(usage);
    entry.billable_tokens = entry.billable_tokens.saturating_add(
        usage
            .input
            .saturating_sub(usage.cached)
            .saturating_add(usage.output),
    );
    if matches!(
        turn.state,
        TurnState::Failed
            | TurnState::Limited
            | TurnState::Cancelled
            | TurnState::Unknown
            | TurnState::Auth
    ) {
        entry.wasted_tokens = entry.wasted_tokens.saturating_add(usage.total);
    }
    entry.duration_ms = entry.duration_ms.saturating_add(dur);
}

pub(crate) mod quota;
mod usage;
use usage::*;

fn tier_label(tier: Tier) -> &'static str {
    match tier {
        Tier::Micro => "Micro",
        Tier::Heavy => "Heavy",
        Tier::Standard => "Standard",
        Tier::Light => "Light",
    }
}

fn tier_order(key: &str) -> u8 {
    match key {
        "heavy" => 0,
        "standard" => 1,
        "light" => 2,
        _ => 3,
    }
}

pub(crate) fn migrate_turns(tx: &Connection) -> rusqlite::Result<()> {
    match tx.execute("ALTER TABLE turns ADD COLUMN trigger_task_id TEXT", []) {
        Ok(_) => {}
        Err(err) if err.to_string().contains("duplicate column name") => {}
        Err(err) => return Err(err),
    }
    tx.execute_batch("CREATE INDEX IF NOT EXISTS idx_turns_trigger_task ON turns(trigger_task_id);")
}

impl Store {
    pub fn create_turn(&self, item: &Turn) -> Result<()> {
        let trigger = item.trigger_task_id.map(|id| id.to_string());
        changed(self.0.execute(
            "INSERT INTO turns(data, trigger_task_id) VALUES (?, ?)",
            params![json(item)?, trigger],
        )?)
    }

    pub fn update_turn(&self, item: &Turn) -> Result<()> {
        let trigger = item.trigger_task_id.map(|id| id.to_string());
        changed(self.0.execute(
            "UPDATE turns SET data=?, trigger_task_id=? WHERE id=?",
            params![json(item)?, trigger, item.id.to_string()],
        )?)
    }

    pub fn open_turn(&self, lease_id: LeaseId) -> Result<Option<Turn>> {
        one(
            &self.0,
            "SELECT data FROM turns WHERE lease_id=? AND ended_at IS NULL ORDER BY rowid DESC LIMIT 1",
            [lease_id.to_string()],
        )
    }

    pub fn latest_turn(&self, lease_id: LeaseId) -> Result<Option<Turn>> {
        one(
            &self.0,
            "SELECT data FROM turns WHERE lease_id=? ORDER BY rowid DESC LIMIT 1",
            [lease_id.to_string()],
        )
    }

    pub fn list_turns(&self, group_id: Option<GroupId>) -> Result<Vec<Turn>> {
        match group_id {
            Some(id) => many(
                &self.0,
                "SELECT data FROM turns WHERE group_id=? ORDER BY rowid",
                [id.to_string()],
            ),
            None => many(&self.0, "SELECT data FROM turns ORDER BY rowid", []),
        }
    }

    fn count_inbox_timeouts(
        &self,
        group_id: Option<GroupId>,
        cutoff: Option<OffsetDateTime>,
    ) -> Result<u64> {
        let sql = "SELECT data FROM posts
            WHERE (?1 IS NULL OR group_id=?1)
              AND (json_extract(data,'$.system_event')='inbox_timeout'
                OR instr(json_extract(data,'$.body'),'[Inbox Timeout]')>0)";
        let posts: Vec<Post> = many(&self.0, sql, [group_id.map(|g| g.to_string())])?;
        let count = posts
            .iter()
            .filter(|p| is_inbox_timeout(p))
            .filter(|p| cutoff.is_none_or(|at| p.created_at >= at))
            .count();
        Ok(count as u64)
    }

    pub fn dashboard(&self, group_id: Option<GroupId>) -> Result<Dashboard> {
        self.dashboard_in_window(group_id, DashboardWindow::All)
    }

    pub fn dashboard_in_window(
        &self,
        group_id: Option<GroupId>,
        window: DashboardWindow,
    ) -> Result<Dashboard> {
        let now = OffsetDateTime::now_utc();
        let cutoff = window.cutoff(now);
        let secretary_group_id = self.get_secretary_config()?.group_id;
        let groups: Vec<Group> = match group_id {
            Some(id) => self.get_group(id)?.into_iter().collect(),
            None => self.list_groups()?,
        };
        let agents = match group_id {
            Some(id) => self.list_agents(id)?,
            None => self.all_agents()?,
        };
        let tasks: Vec<Task> = match group_id {
            Some(id) => self.list_tasks(id)?,
            None => self.all_tasks()?,
        }
        .into_iter()
        .filter(|t| task_in_window(t, cutoff))
        .collect();
        let turns: Vec<Turn> = self
            .list_turns(group_id)?
            .into_iter()
            .filter(|t| cutoff.is_none_or(|at| t.ended_at.unwrap_or(now) >= at))
            .collect();
        let titles: BTreeMap<GroupId, String> =
            groups.iter().map(|g| (g.id, g.title.clone())).collect();
        let agent_map: HashMap<AgentId, &Agent> = agents.iter().map(|a| (a.id, a)).collect();
        let summaries = ops::resolve_summaries(&self.0, group_id, &turns, now)?;
        let operations = ops::aggregate_operations(&turns, &summaries, &agent_map);
        let control = control::aggregate(&self.0, group_id, &turns, &summaries, &agent_map, now)?;
        let mut total = TokenUsage::default();
        let mut by_harness = BTreeMap::new();
        let mut by_model = BTreeMap::new();
        let mut by_group = BTreeMap::new();
        let mut by_role = BTreeMap::new();
        let mut by_tier = BTreeMap::new();
        let mut by_lane = BTreeMap::new();
        let mut by_lane_tier = BTreeMap::new();
        let mut by_provider = BTreeMap::new();
        let providers = self.list_providers()?;
        let provider_names: HashMap<ProviderId, String> =
            providers.into_iter().map(|p| (p.id, p.name)).collect();
        let mut total_ms: u64 = 0;
        let mut total_edits: u64 = 0;
        let mut leader_direct_edits: u64 = 0;
        let mut max_context: u64 = 0;
        let mut step_loads: Vec<u64> = Vec::with_capacity(turns.len());
        let mut turns_by_agent: HashMap<AgentId, Vec<&Turn>> = HashMap::new();
        for (turn, summary) in turns.iter().zip(summaries.iter()) {
            turns_by_agent.entry(turn.agent_id).or_default().push(turn);
            let dur = duration_ms(turn.started_at, turn.ended_at.unwrap_or(now));
            let usage = normalized_usage(turn);
            total.add(&usage);
            max_context = max_context.max(turn.usage.context_used);
            step_loads.push(usage.total / summary.total_ops.max(1));
            total_ms = total_ms.saturating_add(dur);
            total_edits = total_edits.saturating_add(summary.edit_ops);
            let hkey = turn.harness.slug().to_string();
            bucket(&mut by_harness, hkey.clone(), hkey, turn, &usage, dur);
            let mkey = format!("{}:{}", turn.harness.slug(), turn.model);
            bucket(&mut by_model, mkey, turn.model.clone(), turn, &usage, dur);
            let gkey = turn.group_id.to_string();
            let glabel = titles
                .get(&turn.group_id)
                .cloned()
                .unwrap_or_else(|| gkey.clone());
            bucket(&mut by_group, gkey, glabel, turn, &usage, dur);
            let agent = agent_map.get(&turn.agent_id).copied();
            if agent.is_some_and(is_non_leaf) {
                leader_direct_edits = leader_direct_edits.saturating_add(summary.edit_ops);
            }
            let (rkey, rlabel) = role_of(agent, secretary_group_id);
            bucket(&mut by_role, rkey.into(), rlabel.into(), turn, &usage, dur);
            let (lkey, llabel) = lane(agent, Some(turn));
            bucket(&mut by_lane, lkey.into(), llabel.into(), turn, &usage, dur);
            let Some(a) = agent else { continue };
            let tier = a.tier;
            bucket_lane_tier(&mut by_lane_tier, lkey, llabel, tier, turn, &usage, dur);
            bucket_provider(
                &mut by_provider,
                agent,
                Some(turn),
                &provider_names,
                Some((turn, &usage, dur)),
            );
            let tkey = tier.slug().to_string();
            let tlabel = tier_label(a.tier).to_string();
            bucket(&mut by_tier, tkey, tlabel, turn, &usage, dur);
        }
        for task in &tasks {
            let Some(agent) = agent_map.get(&task.assignee_agent_id).copied() else {
                continue;
            };
            let matched = resolve_task_turn(task, &turns_by_agent, now);
            let harness = matched.map_or(agent.harness, |t| t.harness);
            let model = matched.map_or(&agent.model, |t| &t.model);
            let hkey = harness.slug().to_string();
            task_at(&mut by_harness, hkey.clone(), hkey, task);
            let mkey = format!("{}:{}", harness.slug(), model);
            task_at(&mut by_model, mkey, model.clone(), task);
            let gkey = task.group_id.to_string();
            let glabel = titles
                .get(&task.group_id)
                .cloned()
                .unwrap_or_else(|| gkey.clone());
            task_at(&mut by_group, gkey, glabel, task);
            let (rkey, rlabel) = role_of(Some(agent), secretary_group_id);
            task_at(&mut by_role, rkey.into(), rlabel.into(), task);
            let tkey = agent.tier.slug().to_string();
            task_at(&mut by_tier, tkey, tier_label(agent.tier).into(), task);
            let (lkey, llabel) = lane(Some(agent), matched);
            task_at(&mut by_lane, lkey.into(), llabel.into(), task);
            let ltkey = format!("{lkey}:{}", agent.tier.slug());
            task_at(
                &mut by_lane_tier,
                ltkey,
                format!("{llabel} · {}", tier_label(agent.tier)),
                task,
            );
            if let Some(pkey) = provider_key(Some(agent), matched) {
                let plabel = provider_label(Some(agent), &pkey, &provider_names);
                task_at(&mut by_provider, pkey, plabel, task);
            }
        }
        let mut tiers: Vec<UsageBucket> = by_tier.into_values().collect();
        tiers.sort_by_key(|b| tier_order(&b.key));
        let mut lanes: Vec<UsageBucket> = by_lane.into_values().collect();
        lanes.sort_by_key(|bucket| if bucket.key == "subscription" { 0 } else { 1 });
        let mut lane_tiers: Vec<UsageBucket> = by_lane_tier.into_values().collect();
        lane_tiers.sort_by_key(lane_sort_key);
        let turn_count = turns.len() as u64;
        let settled_count = tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Settled)
            .count() as u64;
        let par = cycle::parallelism(&turns, total_ms, now);
        let cyc = cycle::task_cycles(&self.0, group_id, &tasks)?;
        let inbox_timeouts = self.count_inbox_timeouts(group_id, cutoff)?;
        let uncached_input = total.input.saturating_sub(total.cached);
        let (canary_comparison, tier_overprovisioning_alerts) =
            canary::aggregate(&groups, &agents, &tasks, &turns, now);
        let stalled_groups = fleet::detect_stalled_groups(
            self,
            &groups,
            &agents,
            secretary_group_id,
            now,
            Self::stall_threshold_mins(),
        )?;
        Ok(Dashboard {
            fleet: fleet::fleet(
                &groups,
                &agents,
                &agent_map,
                &turns,
                &summaries,
                inbox_timeouts,
                secretary_group_id,
                now,
            ),
            usage: UsageMetrics {
                cache_hit_rate: ratio(total.cached.min(total.input), total.input),
                total: total.clone(),
                turns: turn_count,
                by_harness: by_harness.into_values().collect(),
                by_model: sort_buckets(by_model),
                by_group: sort_buckets(by_group),
                by_role: by_role.into_values().collect(),
                by_tier: tiers,
                by_lane: lanes,
                by_lane_tier: lane_tiers,
                by_provider: by_provider.into_values().collect(),
                avg_tokens_per_step: total.total.checked_div(operations.total_ops).unwrap_or(0),
                uncached_input,
                billable_tokens: uncached_input.saturating_add(total.output),
                max_context_tokens: max_context,
                p90_tokens_per_step: percentile90(&mut step_loads),
            },
            efficiency: EfficiencyMetrics {
                avg_turn_ms: total_ms.checked_div(turn_count).unwrap_or(0),
                total_active_ms: total_ms,
                avg_task_cycle_ms: cyc.avg_task_cycle_ms,
                tokens_per_settled_task: total.total.checked_div(settled_count).unwrap_or(0),
                wall_clock_busy_ms: par.wall_clock_busy_ms,
                effective_concurrency: par.effective_concurrency,
                single_thread_ratio: par.single_thread_ratio,
                avg_exec_ms: cyc.avg_exec_ms,
                avg_settle_lag_ms: cyc.avg_settle_lag_ms,
                p90_task_cycle_ms: cyc.p90_task_cycle_ms,
                leader_direct_edits,
                total_edits,
                leader_edit_ratio: ratio(leader_direct_edits, total_edits),
            },
            quality: fleet::quality(&tasks, &turns, total_ms, now),
            operations,
            human_turn_latency: control.human_turn_latency,
            leader_tool_streak_alerts: control.leader_tool_streak_alerts,
            compact_recovery_overhead: control.compact_recovery_overhead,
            window: window.slug().to_string(),
            canary_comparison,
            tier_overprovisioning_alerts,
            stalled_groups,
        })
    }
}

fn task_in_window(task: &Task, cutoff: Option<OffsetDateTime>) -> bool {
    let Some(at) = cutoff else {
        return true;
    };
    if !matches!(task.status, TaskStatus::Settled | TaskStatus::Cancelled) {
        return true;
    }
    task.settled_at.unwrap_or(task.updated_at) >= at
}

fn percentile90(values: &mut [u64]) -> u64 {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    let rank = (90 * values.len()).div_ceil(100);
    values[rank.saturating_sub(1)]
}

fn is_inbox_timeout(post: &Post) -> bool {
    post.system_event.as_deref() == Some("inbox_timeout")
        || post.body.trim_start().starts_with("[Inbox Timeout]")
}

#[cfg(test)]
mod tests;
