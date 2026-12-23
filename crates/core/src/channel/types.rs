use crate::*;
use time::OffsetDateTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    Feishu,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelMode {
    IngressOnly,
    IngressAndDelivery,
    Paused,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelStatus {
    Disconnected,
    Connecting,
    Connected,
    Degraded,
    Paused,
    Retired,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryPolicy {
    Disabled,
    SecretaryOnly,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FooterMode {
    Auto,
    CardOnly,
    Off,
}
impl Default for FooterMode {
    fn default() -> Self {
        Self::CardOnly
    }
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Channel {
    pub id: ChannelId,
    pub name: String,
    pub kind: ChannelKind,
    pub mode: ChannelMode,
    pub status: ChannelStatus,
    pub delivery_policy: DeliveryPolicy,
    #[serde(default)]
    pub preserve_periods: bool,
    #[serde(default)]
    pub footer_mode: FooterMode,
    pub app_id: Option<String>,
    pub bot_open_id: Option<String>,
    pub admin_open_id: Option<String>,
    pub has_credentials: bool,
    pub credential_hint: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_event_at: Option<OffsetDateTime>,
    pub last_error: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub retired_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub alert_agent_id: Option<AgentId>,
}
impl Channel {
    pub fn is_retired(&self) -> bool {
        self.retired_at.is_some() || self.status == ChannelStatus::Retired
    }
    pub fn allows_ack_onit(&self) -> bool {
        self.mode != ChannelMode::IngressOnly && self.delivery_policy != DeliveryPolicy::Disabled
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatFilter {
    Any,
    P2p,
    Group,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedMode {
    PostAndWake,
    PostOnly,
    BufferOnly,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelRoute {
    pub id: RouteId,
    pub channel_id: ChannelId,
    pub chat_filter: ChatFilter,
    pub chat_ids: Vec<String>,
    pub sender_ids: Vec<String>,
    pub require_mention: bool,
    pub target_group_id: GroupId,
    pub feed_mode: FeedMode,
    pub ack_onit: bool,
    #[serde(default)]
    pub live_status: bool,
    #[serde(default)]
    pub allow_wake: bool,
    #[serde(default)]
    pub target_agent_id: Option<AgentId>,
    #[serde(default)]
    pub burst_window_ms: Option<u64>,
    #[serde(default)]
    pub context_limit: Option<usize>,
    #[serde(default)]
    pub signal_patterns: Vec<String>,
    #[serde(default)]
    pub signal_cooldown_secs: Option<u64>,
    pub enabled: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IngressMention {
    pub key: String,
    pub name: String,
    pub open_id: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IngressEvent {
    pub id: IngressId,
    pub channel_id: ChannelId,
    pub external_id: String,
    pub chat_id: String,
    pub chat_type: String,
    pub root_id: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub anchor_key: String,
    pub sender_id: String,
    pub sender_name: Option<String>,
    pub sender_type: String,
    pub mentions: Vec<IngressMention>,
    pub mentioned_bot: bool,
    #[serde(default)]
    pub direct_bot_reply: bool,
    pub text: String,
    pub raw_event_type: String,
    #[serde(default)]
    pub msg_type: Option<String>,
    #[serde(default)]
    pub raw_payload_json: Option<String>,
    #[serde(default)]
    pub risk_flags: Vec<String>,
    pub matched_route_ids: Vec<RouteId>,
    pub posted_group_ids: Vec<GroupId>,
    #[serde(default)]
    pub status: IngressStatus,
    #[serde(default)]
    pub disposition_reason: Option<String>,
    #[serde(default)]
    pub ack_reaction_id: Option<String>,
    #[serde(default)]
    pub live_message_id: Option<String>,
    #[serde(default)]
    pub live_stages: Vec<LiveStageEntry>,
    #[serde(default)]
    pub matched_rule_id: Option<RuleId>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LiveStageEntry {
    pub label: String,
    pub state: String,
    pub at: String,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eta: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryStatus {
    Pending,
    Applied,
    FailedTerminal,
    Unknown,
    Cancelled,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryKind {
    #[default]
    Message,
    EphemeralStatus,
}
impl DeliveryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Message => "message",
            Self::EphemeralStatus => "ephemeral_status",
        }
    }
    pub fn parse(value: &str) -> Self {
        match value {
            "ephemeral_status" => Self::EphemeralStatus,
            _ => Self::Message,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelDelivery {
    pub id: DeliveryId,
    pub channel_id: ChannelId,
    pub idempotency_key: String,
    pub status: DeliveryStatus,
    #[serde(default)]
    pub delivery_kind: DeliveryKind,
    pub data: serde_json::Value,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelIdentity {
    pub channel_id: ChannelId,
    pub open_id: String,
    pub display_name: Option<String>,
    pub fetched_at: Option<String>,
    pub negative_until: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelChat {
    pub channel_id: ChannelId,
    pub chat_id: String,
    pub chat_name: Option<String>,
    pub chat_type: Option<String>,
    pub peer_open_id: Option<String>,
    pub peer_name: Option<String>,
    pub fetched_at: Option<String>,
    pub negative_until: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub chat_kind: Option<ChatKind>,
    #[serde(default)]
    pub purpose: Option<String>,
    #[serde(default)]
    pub linked_group_id: Option<GroupId>,
    #[serde(default)]
    pub trust: ProfileTrust,
}
impl ChannelChat {
    pub fn profile_summary(&self) -> Option<ChatProfileSummary> {
        let summary = ChatProfileSummary {
            kind: self.chat_kind,
            purpose: self.purpose.clone(),
            tags: self.tags.clone(),
            linked_group_id: self.linked_group_id,
            trust: self.trust,
        };
        summary.has_metadata().then_some(summary)
    }
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelProjection {
    pub id: ProjectionId,
    pub channel_id: ChannelId,
    pub data: serde_json::Value,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntakeStatus {
    Pending,
    Submitted,
    Cancelled,
    Expired,
}

impl IntakeStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Submitted => "submitted",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
        }
    }

    pub fn is_terminal(self) -> bool {
        self != Self::Pending
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntakeFieldKind {
    Text,
    Secret,
    PublicKey,
    Select,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IntakeFieldSpec {
    pub key: String,
    pub kind: IntakeFieldKind,
    pub label: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SealedSecretSummary {
    pub key: String,
    pub sha256_prefix: String,
    pub expires_at: String,
    pub burned: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelIntake {
    pub id: IntakeId,
    pub channel_id: ChannelId,
    pub interaction_id: InteractionId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consumer_group_id: Option<crate::GroupId>,
    pub chat_id: String,
    pub target_open_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub fields: Vec<IntakeFieldSpec>,
    pub ttl_secs: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    pub on_timeout: TimeoutPolicy,
    pub status: IntakeStatus,
    pub action_nonce: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ingress_id: Option<IngressId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overwrite_ingress_id: Option<IngressId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_by_open_id: Option<String>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub redacted_values: serde_json::Map<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sealed_secrets: Vec<SealedSecretSummary>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub resolved_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelIntakeView {
    pub id: IntakeId,
    pub channel_id: ChannelId,
    pub interaction_id: InteractionId,
    pub chat_id: String,
    pub target_open_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub fields: Vec<IntakeFieldSpec>,
    pub ttl_secs: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    pub on_timeout: TimeoutPolicy,
    pub status: IntakeStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ingress_id: Option<IngressId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overwrite_ingress_id: Option<IngressId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_by_open_id: Option<String>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub values: serde_json::Map<String, serde_json::Value>,
    pub sealed_secrets: Vec<SealedSecretSummary>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub resolved_at: Option<OffsetDateTime>,
}

impl ChannelIntake {
    pub fn sanitized(&self, secret_burned: bool) -> ChannelIntakeView {
        let sealed = self
            .sealed_secrets
            .iter()
            .map(|item| SealedSecretSummary {
                key: item.key.clone(),
                sha256_prefix: item.sha256_prefix.clone(),
                expires_at: item.expires_at.clone(),
                burned: item.burned || secret_burned,
            })
            .collect();
        ChannelIntakeView {
            id: self.id,
            channel_id: self.channel_id,
            interaction_id: self.interaction_id,
            chat_id: self.chat_id.clone(),
            target_open_id: self.target_open_id.clone(),
            title: self.title.clone(),
            summary: self.summary.clone(),
            fields: self.fields.clone(),
            ttl_secs: self.ttl_secs,
            expires_at: self.expires_at,
            on_timeout: self.on_timeout,
            status: self.status,
            message_id: self.message_id.clone(),
            source_ingress_id: self.source_ingress_id,
            overwrite_ingress_id: self.overwrite_ingress_id,
            notify_agent: self.notify_agent.clone(),
            resolved_by_open_id: self.resolved_by_open_id.clone(),
            values: self.redacted_values.clone(),
            sealed_secrets: sealed,
            created_at: self.created_at,
            updated_at: self.updated_at,
            resolved_at: self.resolved_at,
        }
    }
}
