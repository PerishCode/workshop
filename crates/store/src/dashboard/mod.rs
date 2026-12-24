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
    group: Option<&Group>,
    secretary_group_id: Option<GroupId>,
) -> (&'static str, &'static str) {
    role_short(classify_role(agent, group, secretary_group_id))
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
    meta: &TurnMeta,
    bucket_weight: f64,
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
    entry.billable_tokens = entry.billable_tokens.saturating_add(meta.billable);
    record_bucket_meta(entry, meta, bucket_weight);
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
        let group_map: HashMap<GroupId, &Group> = groups.iter().map(|g| (g.id, g)).collect();
        let agent_map: HashMap<AgentId, &Agent> = agents.iter().map(|a| (a.id, a)).collect();
        let summaries = ops::resolve_summaries(&self.0, group_id, &turns, now)?;
        let mut operations = ops::aggregate_operations(&turns, &summaries, &agent_map);
        let control = control::aggregate(&self.0, group_id, &turns, &summaries, &agent_map, now)?;
        let cmd = control::command::aggregate(
            &self.0,
            group_id,
            &groups,
            &agents,
            &agent_map,
            &tasks,
            &turns,
            secretary_group_id,
            cutoff,
            now,
        )?;
        operations.repeated_prefix_alerts_24h = cmd.repeated_prefix_alerts_24h;
        operations.firing_prefix_alerts = cmd.firing_prefix_alerts;
        let mut total = TokenUsage::default();
        let mut maps = UsageMaps::default();
        let mut breakdown = BreakdownAcc::default();
        let providers = self.list_providers()?;
        let provider_names: HashMap<ProviderId, String> =
            providers.into_iter().map(|p| (p.id, p.name)).collect();
        let mut total_ms: u64 = 0;
        let mut total_edits: u64 = 0;
        let mut leader_direct_edits: u64 = 0;
        let mut max_context: u64 = 0;
        let mut exact_billable: u64 = 0;
        let mut exact_quota_units: u64 = 0;
        let mut coord_quota_units: u64 = 0;
        let mut exec_billable: u64 = 0;
        let mut step_loads: Vec<u64> = Vec::with_capacity(turns.len());
        let mut turns_by_agent: HashMap<AgentId, Vec<&Turn>> = HashMap::new();
        for (turn, summary) in turns.iter().zip(summaries.iter()) {
            turns_by_agent.entry(turn.agent_id).or_default().push(turn);
            let dur = duration_ms(turn.started_at, turn.ended_at.unwrap_or(now));
            let usage = normalized_usage(turn);
            let agent = agent_map.get(&turn.agent_id).copied();
            let group = group_map.get(&turn.group_id).copied();
            let meta = TurnMeta::from_turn(turn, summary, &usage, agent, group, secretary_group_id);
            exact_billable = exact_billable.saturating_add(meta.billable);
            exact_quota_units = exact_quota_units.saturating_add(meta.units);
            if meta.is_coord() {
                coord_quota_units = coord_quota_units.saturating_add(meta.units);
            } else {
                exec_billable = exec_billable.saturating_add(meta.billable);
            }
            breakdown.record(&meta, &usage);
            total.add(&usage);
            max_context = max_context.max(turn.usage.context_used);
            step_loads.push(usage.total / summary.total_ops.max(1));
            total_ms = total_ms.saturating_add(dur);
            total_edits = total_edits.saturating_add(summary.edit_ops);
            if agent.is_some_and(is_non_leaf) {
                leader_direct_edits = leader_direct_edits.saturating_add(summary.edit_ops);
            }
            maps.record_turn(
                turn,
                &usage,
                dur,
                agent,
                group,
                &titles,
                &provider_names,
                secretary_group_id,
                &meta,
            );
        }
        for task in &tasks {
            let Some(agent) = agent_map.get(&task.assignee_agent_id).copied() else {
                continue;
            };
            let matched = resolve_task_turn(task, &turns_by_agent, now);
            let group = group_map.get(&agent.group_id).copied();
            maps.record_task(
                task,
                agent,
                group,
                matched,
                &titles,
                &provider_names,
                secretary_group_id,
            );
        }
        let mut by_harness: Vec<UsageBucket> = maps.harness.into_values().collect();
        let mut by_model = sort_buckets(maps.model);
        let mut by_group = sort_buckets(maps.group);
        let mut by_role: Vec<UsageBucket> = maps.role.into_values().collect();
        let mut tiers: Vec<UsageBucket> = maps.tier.into_values().collect();
        tiers.sort_by_key(|b| tier_order(&b.key));
        let mut lanes: Vec<UsageBucket> = maps.lane.into_values().collect();
        lanes.sort_by_key(|bucket| if bucket.key == "subscription" { 0 } else { 1 });
        let mut lane_tiers: Vec<UsageBucket> = maps.lane_tier.into_values().collect();
        lane_tiers.sort_by_key(lane_sort_key);
        let mut by_provider: Vec<UsageBucket> = maps.provider.into_values().collect();
        for list in [
            &mut by_harness,
            &mut by_model,
            &mut by_group,
            &mut by_role,
            &mut tiers,
            &mut lanes,
            &mut lane_tiers,
            &mut by_provider,
        ] {
            finalize_buckets(list);
        }
        let turn_count = turns.len() as u64;
        let settled_count = tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Settled)
            .count() as u64;
        let verified_count = tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Verified)
            .count() as u64;
        let exec_tokens_per_completed_task = exec_billable
            .checked_div(settled_count.saturating_add(verified_count))
            .unwrap_or(0);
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
                &group_map,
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
                by_harness,
                by_model,
                by_group,
                by_role,
                by_tier: tiers,
                by_lane: lanes,
                by_lane_tier: lane_tiers,
                by_provider,
                avg_tokens_per_step: total.total.checked_div(operations.total_ops).unwrap_or(0),
                uncached_input,
                billable_tokens: exact_billable,
                exact_quota_units,
                max_context_tokens: max_context,
                p90_tokens_per_step: percentile90(&mut step_loads),
                breakdown: breakdown.finish(),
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
                coordination_quota_share: ratio(coord_quota_units, exact_quota_units),
                exec_tokens_per_completed_task,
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
            command: cmd.command,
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
