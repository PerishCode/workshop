use super::*;
use crate::ChannelId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelMetricsWindow {
    H24,
    D7,
    D30,
    All,
}

impl ChannelMetricsWindow {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "24h" => Some(Self::H24),
            "7d" => Some(Self::D7),
            "30d" => Some(Self::D30),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::H24 => "24h",
            Self::D7 => "7d",
            Self::D30 => "30d",
            Self::All => "all",
        }
    }

    pub fn cutoff(self, now: time::OffsetDateTime) -> Option<time::OffsetDateTime> {
        match self {
            Self::H24 => Some(now - time::Duration::hours(24)),
            Self::D7 => Some(now - time::Duration::days(7)),
            Self::D30 => Some(now - time::Duration::days(30)),
            Self::All => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelFunnelMetrics {
    pub ingress_total: u64,
    pub handled_zero_token: u64,
    pub breaker_blocked: u64,
    pub quota_shed: u64,
    pub quarantined: u64,
    pub alert_folded: u64,
    pub woke_turns: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelDeliveryMetrics {
    pub applied: u64,
    pub pending: u64,
    pub failed: u64,
    pub unknown: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelAttributionMetrics {
    pub turns: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelMetrics {
    pub id: ChannelId,
    pub name: String,
    pub kind: ChannelKind,
    pub status: String,
    pub connected: bool,
    pub last_error: Option<String>,
    pub circuit_mode: CircuitMode,
    pub quota_floor_pct: u8,
    pub funnel: ChannelFunnelMetrics,
    pub deliveries: ChannelDeliveryMetrics,
    pub attribution: ChannelAttributionMetrics,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelOverviewSummary {
    pub total_channels: u64,
    pub connected_channels: u64,
    pub degraded_channels: u64,
    pub paused_channels: u64,
    pub ingress_total: u64,
    pub handled_zero_token: u64,
    pub breaker_blocked: u64,
    pub quota_shed: u64,
    pub quarantined: u64,
    pub alert_folded: u64,
    pub woke_turns: u64,
    pub deliveries_applied: u64,
    pub deliveries_pending: u64,
    pub deliveries_failed: u64,
    pub deliveries_unknown: u64,
    pub attributed_tokens: u64,
}
