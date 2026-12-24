use super::*;
use crate::{ChannelId, IngressStatus, PersonProfileSummary};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ChannelSecurityEventId(pub Uuid);

impl ChannelSecurityEventId {
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }
}

impl Default for ChannelSecurityEventId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for ChannelSecurityEventId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::str::FromStr for ChannelSecurityEventId {
    type Err = uuid::Error;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.parse().map(Self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelSecuritySeverity {
    Info,
    Warning,
    High,
    Critical,
}

impl ChannelSecuritySeverity {
    pub fn rank(self) -> u8 {
        match self {
            Self::Info => 0,
            Self::Warning => 1,
            Self::High => 2,
            Self::Critical => 3,
        }
    }

    pub fn is_red_light(self) -> bool {
        matches!(self, Self::High | Self::Critical)
    }

    pub fn max(self, other: Self) -> Self {
        if other.rank() > self.rank() {
            other
        } else {
            self
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelSecurityKind {
    IronCageBlock,
    IronCageRedaction,
    InboundRisk,
    PolicyDenial,
    IsolationRejected,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelSecurityEvent {
    pub id: ChannelSecurityEventId,
    pub channel_id: ChannelId,
    #[serde(default)]
    pub chat_id: Option<String>,
    #[serde(default)]
    pub thread_id: Option<String>,
    pub direction: String,
    pub severity: ChannelSecuritySeverity,
    pub kind: ChannelSecurityKind,
    pub code: String,
    pub summary: String,
    #[serde(default)]
    pub detail_json: Option<String>,
    #[serde(default)]
    pub risk_flags: Vec<String>,
    #[serde(default)]
    pub source_ref: Option<String>,
    #[serde(default)]
    pub actor_label: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ActiveLiveStatus {
    pub stage: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ThreadLiveStatus {
    pub closed: bool,
    pub stage: Option<String>,
    pub label: Option<String>,
    pub eta: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatKind {
    Project,
    Review,
    Alert,
    Team,
}
impl ChatKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Review => "review",
            Self::Alert => "alert",
            Self::Team => "team",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "project" => Some(Self::Project),
            "review" => Some(Self::Review),
            "alert" => Some(Self::Alert),
            "team" => Some(Self::Team),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChatProfileSummary {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ChatKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_group_id: Option<crate::GroupId>,
    #[serde(default)]
    pub trust: crate::ProfileTrust,
}

impl ChatProfileSummary {
    pub fn has_metadata(&self) -> bool {
        self.kind.is_some()
            || self
                .purpose
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            || !self.tags.is_empty()
            || self.linked_group_id.is_some()
    }
    pub fn format_line(&self) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(kind) = self.kind {
            parts.push(kind.as_str().to_string());
        }
        if let Some(purpose) = self
            .purpose
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parts.push(purpose.to_string());
        }
        if let Some(group_id) = self.linked_group_id {
            parts.push(format!("group={group_id}"));
        }
        if parts.is_empty() {
            return None;
        }
        parts.push(self.trust.as_str().to_string());
        Some(parts.join(" | "))
    }
}

fn some_opt<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: serde::Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    <Option<T> as serde::Deserialize>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChatProfilePatch {
    #[serde(default, deserialize_with = "some_opt")]
    pub kind: Option<Option<ChatKind>>,
    #[serde(default, deserialize_with = "some_opt")]
    pub purpose: Option<Option<String>>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some_opt")]
    pub linked_group_id: Option<Option<crate::GroupId>>,
    #[serde(default)]
    pub trust: Option<crate::ProfileTrust>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ThreadSummary {
    pub chat_id: String,
    pub thread_id: Option<String>,
    pub anchor_key: String,
    #[serde(with = "time::serde::rfc3339")]
    pub last_at: OffsetDateTime,
    pub message_count: u64,
    pub inbound_count: u64,
    pub outbound_count: u64,
    pub has_user_actor: bool,
    pub user_actor_count: u64,
    pub risk_count: u64,
    pub security_event_count: u64,
    pub max_risk_severity: Option<ChannelSecuritySeverity>,
    pub last_preview: String,
    pub last_msg_type: Option<String>,
    pub last_direction: Option<String>,
    pub chat_type: Option<String>,
    pub display_name: Option<String>,
    pub chat_name: Option<String>,
    pub peer_name: Option<String>,
    pub peer_open_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_profile: Option<PersonProfileSummary>,
    pub active_live_stage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_status: Option<ThreadLiveStatus>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_profile: Option<ChatProfileSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ThreadItem {
    Inbound {
        id: String,
        #[serde(with = "time::serde::rfc3339")]
        at: OffsetDateTime,
        chat_id: String,
        thread_id: Option<String>,
        external_id: String,
        sender: String,
        sender_id: String,
        sender_name: Option<String>,
        sender_type: String,
        msg_type: Option<String>,
        rendered_text: String,
        raw_payload_json: Option<String>,
        status: IngressStatus,
        disposition_reason: Option<String>,
        risk_flags: Vec<String>,
        mentioned_bot: bool,
        actor_kind: Option<ActorKind>,
        delegated_by: Option<String>,
        active_live_status: Option<ActiveLiveStatus>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        live_status: Option<ThreadLiveStatus>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sender_profile: Option<PersonProfileSummary>,
    },
    Outbound {
        id: String,
        source: String,
        #[serde(with = "time::serde::rfc3339")]
        at: OffsetDateTime,
        chat_id: String,
        thread_id: Option<String>,
        external_id: Option<String>,
        sender: String,
        actor_kind: Option<ActorKind>,
        delegated_by: Option<String>,
        msg_type: Option<String>,
        rendered_text: String,
        raw_payload_json: Option<String>,
        status: String,
        risk_flags: Vec<String>,
        delivery_id: Option<String>,
        draft_id: Option<String>,
        delivery_kind: DeliveryKind,
        live_stages_count: Option<u32>,
        live_stages: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sealed_secrets: Option<Vec<SealedSecretSummary>>,
    },
    Security {
        id: String,
        #[serde(with = "time::serde::rfc3339")]
        at: OffsetDateTime,
        chat_id: Option<String>,
        thread_id: Option<String>,
        severity: ChannelSecuritySeverity,
        event_kind: ChannelSecurityKind,
        code: String,
        summary: String,
        rendered_text: String,
        raw_payload_json: Option<String>,
        risk_flags: Vec<String>,
        source_ref: Option<String>,
        actor_kind: Option<ActorKind>,
        delegated_by: Option<String>,
    },
}

impl ThreadItem {
    pub fn at(&self) -> OffsetDateTime {
        match self {
            Self::Inbound { at, .. } | Self::Outbound { at, .. } | Self::Security { at, .. } => *at,
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::Inbound { id, .. } | Self::Outbound { id, .. } | Self::Security { id, .. } => id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ThreadPage {
    pub channel_id: ChannelId,
    pub threads: Vec<ThreadSummary>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ThreadTimeline {
    pub channel_id: ChannelId,
    pub chat_id: String,
    pub thread_id: Option<String>,
    pub items: Vec<ThreadItem>,
    pub security_events: Vec<ChannelSecurityEvent>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
    #[serde(default)]
    pub has_older: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_cursor: Option<String>,
    #[serde(default)]
    pub retention_days: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_profile: Option<ChatProfileSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_profile: Option<PersonProfileSummary>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_open_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

pub fn channel_retention_days() -> u32 {
    std::env::var("WORKSHOP_CHANNEL_RETENTION_DAYS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(14)
        .clamp(1, 365)
}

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
