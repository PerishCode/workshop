use crate::*;
use std::collections::BTreeMap;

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

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct RoleUsageBucket {
    pub key: String,
    pub label: String,
    pub category: String,
    pub turns: u64,
    pub usage: TokenUsage,
    pub billable_tokens: u64,
    pub weighted_quota_units: u64,
    pub zero_tool_turns: u64,
    pub one_tool_turns: u64,
    pub zero_tool_billable: u64,
    pub one_tool_billable: u64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct OriginUsageBucket {
    pub origin: String,
    pub label: String,
    pub turns: u64,
    pub raw_tokens: u64,
    pub billable_tokens: u64,
    pub weighted_quota_units: u64,
    pub zero_or_one_tool_turns: u64,
    pub zero_or_one_tool_billable: u64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct TelemetryBreakdown {
    #[serde(default)]
    pub by_role: Vec<RoleUsageBucket>,
    #[serde(default)]
    pub coordination_by_origin: Vec<OriginUsageBucket>,
    #[serde(default)]
    pub heavy_by_origin: Vec<OriginUsageBucket>,
}
