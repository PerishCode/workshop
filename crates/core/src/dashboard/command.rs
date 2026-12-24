#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct DashboardCommandSummary {
    #[serde(default)]
    pub alerts: DashboardAlertSummary,
    #[serde(default)]
    pub initiatives: DashboardInitiativesSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct DashboardAlertSummary {
    #[serde(default)]
    pub firing_total: u64,
    #[serde(default)]
    pub firing_high: u64,
    #[serde(default)]
    pub firing_warn: u64,
    #[serde(default)]
    pub resolved_window: u64,
    #[serde(default)]
    pub suppressed_occurrences_window: u64,
    #[serde(default)]
    pub by_deputy: Vec<DeputyAlertLoad>,
    #[serde(default)]
    pub recent_firing: Vec<DashboardAlertItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct DeputyAlertLoad {
    pub routed_agent_id: String,
    pub agent_name: String,
    #[serde(default)]
    pub firing_count: u64,
    #[serde(default)]
    pub high_count: u64,
    #[serde(default)]
    pub resolved_window: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct DashboardAlertItem {
    pub id: String,
    pub kind: String,
    pub severity: String,
    pub state: String,
    pub occurrences: u64,
    pub summary: String,
    #[serde(default)]
    pub source_group_id: Option<String>,
    #[serde(default)]
    pub source_group_title: Option<String>,
    #[serde(default)]
    pub routed_agent_id: Option<String>,
    #[serde(default)]
    pub routed_agent_name: Option<String>,
    pub last_fired_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct DashboardInitiativesSummary {
    #[serde(default)]
    pub pending_interactions: u64,
    #[serde(default)]
    pub active_dispatches: u64,
    #[serde(default)]
    pub queued_dispatches: u64,
    #[serde(default)]
    pub active_timers: u64,
    #[serde(default)]
    pub idle_groups_count: u64,
    #[serde(default)]
    pub active_groups: Vec<ActiveInitiativeGroup>,
    #[serde(default)]
    pub idle_groups: Vec<ActiveInitiativeGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct ActiveInitiativeGroup {
    pub group_id: String,
    pub title: String,
    #[serde(default)]
    pub is_secretary: bool,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub current_focus: Option<String>,
    #[serde(default)]
    pub current_focus_kind: Option<String>,
    #[serde(default)]
    pub deputy_label: Option<String>,
    #[serde(default)]
    pub domain_label: Option<String>,
    #[serde(default)]
    pub active_open_tasks: u64,
    #[serde(default)]
    pub awaiting_review_tasks: u64,
    #[serde(default)]
    pub active_dispatches: u64,
    #[serde(default)]
    pub queued_dispatches: u64,
    #[serde(default)]
    pub working_agents: u64,
    #[serde(default)]
    pub blocked_interactions: u64,
    #[serde(default)]
    pub pending_decisions: u64,
    #[serde(default)]
    pub firing_alerts: u64,
    #[serde(default)]
    pub latest_dispatch_summary: Option<String>,
    #[serde(default)]
    pub next_timer_at: Option<String>,
    #[serde(default)]
    pub last_activity_at: Option<String>,
}
