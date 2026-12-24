use crate::{AgentId, AlertId, GroupId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    ToolCallOversizedArgs,
    ToolCallRepeatedPrefix,
    ChannelIngressUnreplied,
    ChannelLiveStatusStalled,
}

impl AlertKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ToolCallOversizedArgs => "tool_call_oversized_args",
            Self::ToolCallRepeatedPrefix => "tool_call_repeated_prefix",
            Self::ChannelIngressUnreplied => "channel_ingress_unreplied",
            Self::ChannelLiveStatusStalled => "channel_live_status_stalled",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "tool_call_oversized_args" => Some(Self::ToolCallOversizedArgs),
            "tool_call_repeated_prefix" => Some(Self::ToolCallRepeatedPrefix),
            "channel_ingress_unreplied" => Some(Self::ChannelIngressUnreplied),
            "channel_live_status_stalled" => Some(Self::ChannelLiveStatusStalled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertSeverity {
    Warn,
    High,
}

impl AlertSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warn => "warn",
            Self::High => "high",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "warn" => Some(Self::Warn),
            "high" => Some(Self::High),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertState {
    Firing,
    Resolved,
}

impl AlertState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Firing => "firing",
            Self::Resolved => "resolved",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "firing" => Some(Self::Firing),
            "resolved" => Some(Self::Resolved),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InternalAlert {
    pub id: AlertId,
    pub kind: AlertKind,
    pub severity: AlertSeverity,
    pub fingerprint: String,
    pub state: AlertState,
    pub occurrences: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub first_fired_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub last_fired_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub last_notified_at: Option<OffsetDateTime>,
    pub cooldown_secs: u64,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub resolved_at: Option<OffsetDateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolve_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_group_id: Option<GroupId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_agent_id: Option<AgentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_id: Option<String>,
    pub summary: String,
    pub suggested_action: String,
    #[serde(default)]
    pub evidence_json: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routed_agent_id: Option<AgentId>,
}
