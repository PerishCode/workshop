use crate::{AgentId, ChannelId, GroupId, IngressId};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ChannelDraftId(pub Uuid);

impl ChannelDraftId {
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }
}

impl Default for ChannelDraftId {
    fn default() -> Self {
        Self::new()
    }
}
impl std::fmt::Display for ChannelDraftId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl std::str::FromStr for ChannelDraftId {
    type Err = uuid::Error;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value.parse().map(Self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftStatus {
    Pending,
    Published,
    Discarded,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DraftTarget {
    SendMessage {
        receive_id_type: String,
        receive_id: String,
    },
    ReplyMessage {
        message_id: String,
        reply_in_thread: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateDecision {
    Allow,
    MergeExisting {
        draft_id: ChannelDraftId,
        reason: String,
    },
    Block {
        code: String,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RedlinePolicy {
    pub cooldown_secs: u64,
    pub force: bool,
}

impl Default for RedlinePolicy {
    fn default() -> Self {
        Self {
            cooldown_secs: 300,
            force: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelDraft {
    pub id: ChannelDraftId,
    pub channel_id: ChannelId,
    pub status: DraftStatus,
    pub author_group_id: Option<GroupId>,
    pub author_agent_id: Option<AgentId>,
    pub author_label: String,
    pub source_ingress_id: Option<IngressId>,
    pub dedupe_key: Option<String>,
    pub target: DraftTarget,
    pub title: Option<String>,
    pub markdown: String,
    #[serde(default)]
    pub footer: Option<String>,
    #[serde(default)]
    pub raw_text: bool,
    #[serde(default)]
    pub preserve_periods: Option<bool>,
    pub card_template: Option<String>,
    pub template_data: Option<serde_json::Value>,
    pub overwrite_ingress: Option<IngressId>,
    pub gate_verdict: String,
    pub gate_reason: Option<String>,
    pub delivery_id: Option<String>,
    pub safe_receipt: Option<String>,
    pub published_by: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub published_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}
