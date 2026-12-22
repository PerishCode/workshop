use crate::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    System,
    Light,
    #[default]
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct Preferences {
    #[serde(default)]
    pub theme: Theme,
    #[serde(default)]
    pub dashboard_tab: Option<String>,
    #[serde(default)]
    pub group_dashboard_tab: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct TelemetryEvent {
    pub component: String,
    pub action: String,
    pub label: Option<String>,
    pub track: Option<String>,
    pub surface: Option<String>,
    pub group_id: Option<String>,
    pub duration_ms: Option<u64>,
    pub ts: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct TelemetryControlStat {
    pub component: String,
    pub action: String,
    pub label: Option<String>,
    pub track: Option<String>,
    pub events: u64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct TelemetryRepeat {
    pub component: String,
    pub action: String,
    pub events: u64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct TelemetryDurationStat {
    pub count: u64,
    pub avg_ms: u64,
    pub p90_ms: u64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct TelemetrySummary {
    pub window: String,
    pub surface: Option<String>,
    pub group_id: Option<String>,
    pub events: u64,
    pub components: BTreeMap<String, u64>,
    pub actions: BTreeMap<String, u64>,
    pub top_controls: Vec<TelemetryControlStat>,
    pub low_freq_controls: Vec<TelemetryControlStat>,
    pub repeat_sequences: Vec<TelemetryRepeat>,
    pub approval_duration_ms: Option<TelemetryDurationStat>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct StalledTurn {
    pub turn_id: TurnId,
    pub group_id: GroupId,
    pub agent_id: AgentId,
    pub agent_name: String,
    pub role: String,
    pub elapsed_ms: u64,
    pub tool_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct FleetMetrics {
    pub total_groups: usize,
    pub active_groups: usize,
    pub total_agents: usize,
    pub streaming_agents: usize,
    pub error_agents: usize,
    #[serde(default)]
    pub live_leases: usize,
    #[serde(default)]
    pub active_agents: usize,
    #[serde(default)]
    pub retired_agents: usize,
    #[serde(default)]
    pub inbox_timeouts: u64,
    #[serde(default)]
    pub stalled_turns: Vec<StalledTurn>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct UsageBucket {
    pub key: String,
    pub label: String,
    pub turns: u64,
    pub usage: TokenUsage,
    pub duration_ms: u64,
    #[serde(default)]
    pub completed_turns: u64,
    #[serde(default)]
    pub ended_turns: u64,
    #[serde(default)]
    pub success_rate: f64,
    #[serde(default)]
    pub billable_tokens: u64,
    #[serde(default)]
    pub settled_tasks: u64,
    #[serde(default)]
    pub first_pass_tasks: u64,
    #[serde(default)]
    pub repair_tasks: u64,
    #[serde(default)]
    pub wasted_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct UsageMetrics {
    pub total: TokenUsage,
    pub cache_hit_rate: f64,
    pub turns: u64,
    pub by_harness: Vec<UsageBucket>,
    pub by_model: Vec<UsageBucket>,
    pub by_group: Vec<UsageBucket>,
    #[serde(default)]
    pub by_role: Vec<UsageBucket>,
    #[serde(default)]
    pub by_tier: Vec<UsageBucket>,
    #[serde(default)]
    pub by_lane: Vec<UsageBucket>,
    #[serde(default)]
    pub by_lane_tier: Vec<UsageBucket>,
    #[serde(default)]
    pub by_provider: Vec<UsageBucket>,
    #[serde(default)]
    pub avg_tokens_per_step: u64,
    #[serde(default)]
    pub uncached_input: u64,
    #[serde(default)]
    pub billable_tokens: u64,
    #[serde(default)]
    pub max_context_tokens: u64,
    #[serde(default)]
    pub p90_tokens_per_step: u64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct EfficiencyMetrics {
    pub avg_turn_ms: u64,
    pub total_active_ms: u64,
    pub avg_task_cycle_ms: u64,
    pub tokens_per_settled_task: u64,
    #[serde(default)]
    pub wall_clock_busy_ms: u64,
    #[serde(default)]
    pub effective_concurrency: f64,
    #[serde(default)]
    pub single_thread_ratio: f64,
    #[serde(default)]
    pub avg_exec_ms: u64,
    #[serde(default)]
    pub avg_settle_lag_ms: u64,
    #[serde(default)]
    pub p90_task_cycle_ms: u64,
    #[serde(default)]
    pub leader_direct_edits: u64,
    #[serde(default)]
    pub total_edits: u64,
    #[serde(default)]
    pub leader_edit_ratio: f64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct QualityMetrics {
    pub total_tasks: usize,
    pub open_tasks: usize,
    pub settled_tasks: usize,
    pub first_pass_rate: f64,
    pub total_repairs: u64,
    pub failed_turns: u64,
    pub limited_turns: u64,
    pub cancelled_turns: u64,
    #[serde(default)]
    pub unknown_turns: u64,
    #[serde(default)]
    pub completed_turns: u64,
    #[serde(default)]
    pub wasted_ms: u64,
    #[serde(default)]
    pub wasted_time_ratio: f64,
    #[serde(default)]
    pub wasted_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct TurnStreak {
    pub category: String,
    pub ops: u64,
    pub serial_waves: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct TurnOpsSummary {
    pub total_ops: u64,
    pub edit_ops: u64,
    #[serde(default)]
    pub streaks: Vec<TurnStreak>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct StreakBucket {
    pub bucket: String,
    pub streaks: u64,
    pub ops: u64,
    pub duration_ms: u64,
    pub ops_ratio: f64,
    pub duration_ratio: f64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct CategoryStats {
    pub category: String,
    pub ops: u64,
    pub duration_ms: u64,
    pub streak_ge3_ops: u64,
    pub streak_ge3_ops_ratio: f64,
    pub streak_ge3_duration_ms: u64,
    pub streak_ge3_duration_ratio: f64,
    pub avg_serial_waves: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct TopStreak {
    pub turn_id: TurnId,
    pub group_id: GroupId,
    pub agent_id: AgentId,
    pub agent_name: String,
    pub category: String,
    pub ops: u64,
    pub serial_waves: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct OperationsMetrics {
    pub total_ops: u64,
    pub total_streaks: u64,
    pub total_duration_ms: u64,
    pub ge4_ops_ratio: f64,
    pub ge4_duration_ratio: f64,
    pub avg_serial_waves: f64,
    pub serial_streak_ops_ratio: f64,
    #[serde(default)]
    pub buckets: Vec<StreakBucket>,
    #[serde(default)]
    pub by_category: Vec<CategoryStats>,
    #[serde(default)]
    pub top_streaks: Vec<TopStreak>,
}

pub const SLOW_HUMAN_TURN_MS: u64 = 120_000;
pub const LEADER_TOOL_BUDGET: u64 = 6;
pub const LEADER_READ_HEAVY_OPS: u64 = 4;

fn default_slow_human_ms() -> u64 {
    SLOW_HUMAN_TURN_MS
}

fn default_leader_tool_budget() -> u64 {
    LEADER_TOOL_BUDGET
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct SlowHumanTurn {
    pub turn_id: TurnId,
    pub group_id: GroupId,
    pub agent_id: AgentId,
    pub agent_name: String,
    pub duration_ms: u64,
    pub tool_calls: u64,
    pub started_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HumanTurnLatency {
    pub sample_count: u64,
    pub p50_ms: u64,
    pub p90_ms: u64,
    pub max_ms: u64,
    #[serde(default = "default_slow_human_ms")]
    pub threshold_ms: u64,
    pub slow_count: u64,
    #[serde(default)]
    pub slow_turns: Vec<SlowHumanTurn>,
}

impl Default for HumanTurnLatency {
    fn default() -> Self {
        Self {
            sample_count: 0,
            p50_ms: 0,
            p90_ms: 0,
            max_ms: 0,
            threshold_ms: SLOW_HUMAN_TURN_MS,
            slow_count: 0,
            slow_turns: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct LeaderStreakAlert {
    pub turn_id: TurnId,
    pub group_id: GroupId,
    pub agent_id: AgentId,
    pub tool_calls: u64,
    pub read_calls: u64,
    pub duration_ms: u64,
    pub started_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LeaderToolStreakAlerts {
    #[serde(default = "default_leader_tool_budget")]
    pub tool_budget: u64,
    pub over_budget_turns: u64,
    pub read_heavy_turns: u64,
    #[serde(default)]
    pub recent: Vec<LeaderStreakAlert>,
}

impl Default for LeaderToolStreakAlerts {
    fn default() -> Self {
        Self {
            tool_budget: LEADER_TOOL_BUDGET,
            over_budget_turns: 0,
            read_heavy_turns: 0,
            recent: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct CompactRecoveryOverhead {
    pub compact_count: u64,
    pub recovery_read_calls: u64,
    pub total_read_calls: u64,
    pub recovery_read_ratio: f64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct CanaryCohort {
    pub groups: u64,
    pub settled_tasks: u64,
    pub first_pass_tasks: u64,
    pub first_pass_rate: f64,
    pub repair_tasks: u64,
    pub repair_rate: f64,
    pub avg_duration_ms: u64,
    pub avg_billable_per_task: u64,
    pub billable_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct CanaryComparison {
    pub canary: CanaryCohort,
    pub control: CanaryCohort,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct TierOverprovisioningAlert {
    pub kind: String,
    pub group_id: GroupId,
    pub group_title: String,
    pub agent_id: Option<AgentId>,
    pub agent_name: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct Dashboard {
    pub fleet: FleetMetrics,
    pub usage: UsageMetrics,
    pub efficiency: EfficiencyMetrics,
    pub quality: QualityMetrics,
    #[serde(default)]
    pub operations: OperationsMetrics,
    #[serde(default)]
    pub human_turn_latency: HumanTurnLatency,
    #[serde(default)]
    pub leader_tool_streak_alerts: LeaderToolStreakAlerts,
    #[serde(default)]
    pub compact_recovery_overhead: CompactRecoveryOverhead,
    #[serde(default)]
    pub window: String,
    #[serde(default)]
    pub canary_comparison: CanaryComparison,
    #[serde(default)]
    pub tier_overprovisioning_alerts: Vec<TierOverprovisioningAlert>,
    #[serde(default)]
    pub stalled_groups: Vec<StalledGroup>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DashboardWindow {
    Hours1,
    Hours6,
    Hours24,
    Days7,
    Days30,
    #[default]
    All,
}

impl DashboardWindow {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "1h" => Some(Self::Hours1),
            "6h" => Some(Self::Hours6),
            "24h" => Some(Self::Hours24),
            "7d" => Some(Self::Days7),
            "30d" => Some(Self::Days30),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Hours1 => "1h",
            Self::Hours6 => "6h",
            Self::Hours24 => "24h",
            Self::Days7 => "7d",
            Self::Days30 => "30d",
            Self::All => "all",
        }
    }

    pub fn cutoff(self, now: time::OffsetDateTime) -> Option<time::OffsetDateTime> {
        let span = match self {
            Self::Hours1 => time::Duration::hours(1),
            Self::Hours6 => time::Duration::hours(6),
            Self::Hours24 => time::Duration::hours(24),
            Self::Days7 => time::Duration::days(7),
            Self::Days30 => time::Duration::days(30),
            Self::All => return None,
        };
        Some(now - span)
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct QuotaBucket {
    pub id: String,
    pub label: String,
    pub window: String,
    pub remaining_pct: f64,
    pub used_pct: f64,
    #[serde(default)]
    pub reset_at: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct QuotaProvider {
    pub id: String,
    pub label: String,
    pub status: String,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credits_balance: Option<f64>,
    #[serde(default)]
    pub buckets: Vec<QuotaBucket>,
    #[serde(default)]
    pub error: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct QuotaSnapshot {
    pub providers: Vec<QuotaProvider>,
    #[serde(default)]
    pub refreshed_at: Option<String>,
    #[serde(default)]
    pub refreshing: bool,
}
