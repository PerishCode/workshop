use crate::*;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy, Default)]
#[serde(rename_all = "snake_case")]
pub enum PostOrigin {
    #[default]
    Human,
    Agent,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Post {
    pub id: PostId,
    pub seq: i64,
    pub group_id: GroupId,
    pub author_agent_id: Option<AgentId>,
    pub author_label: String,
    pub origin: PostOrigin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_event: Option<String>,
    pub body: String,
    pub mentions: Vec<String>,
    #[serde(default)]
    pub woke_agent_ids: Vec<AgentId>,
    pub material_ids: Vec<MaterialId>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: time::OffsetDateTime,
}

#[derive(serde::Deserialize)]
struct PostWire {
    id: PostId,
    seq: i64,
    group_id: GroupId,
    author_agent_id: Option<AgentId>,
    author_label: String,
    #[serde(default)]
    origin: Option<PostOrigin>,
    #[serde(default)]
    system_event: Option<String>,
    body: String,
    mentions: Vec<String>,
    #[serde(default)]
    woke_agent_ids: Vec<AgentId>,
    material_ids: Vec<MaterialId>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: time::OffsetDateTime,
}

impl<'de> serde::Deserialize<'de> for Post {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let w = PostWire::deserialize(deserializer)?;
        let origin = w.origin.unwrap_or_else(|| {
            if w.author_agent_id.is_some() {
                PostOrigin::Agent
            } else if w.author_label.eq_ignore_ascii_case("workshop") {
                PostOrigin::System
            } else {
                PostOrigin::Human
            }
        });
        Ok(Self {
            id: w.id,
            seq: w.seq,
            group_id: w.group_id,
            author_agent_id: w.author_agent_id,
            author_label: w.author_label,
            origin,
            system_event: w.system_event,
            body: w.body,
            mentions: w.mentions,
            woke_agent_ids: w.woke_agent_ids,
            material_ids: w.material_ids,
            created_at: w.created_at,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Cursor {
    pub agent_id: AgentId,
    pub last_seq: i64,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy)]
#[serde(rename_all = "snake_case")]
pub enum MaterialKind {
    #[serde(alias = "spec")]
    Brief,
    Diff,
    Report,
    Evidence,
    Log,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Material {
    pub id: MaterialId,
    pub group_id: GroupId,
    pub name: String,
    pub version: u32,
    pub kind: MaterialKind,
    pub content: String,
    pub author_agent_id: Option<AgentId>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalKind {
    Context,
    Tool,
    Gap,
    Friction,
}

impl SignalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Context => "context",
            Self::Tool => "tool",
            Self::Gap => "gap",
            Self::Friction => "friction",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalStatus {
    #[default]
    Open,
    Triaged,
    Dismissed,
}

impl SignalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Triaged => "triaged",
            Self::Dismissed => "dismissed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Signal {
    pub id: SignalId,
    pub kind: SignalKind,
    pub status: SignalStatus,
    pub title: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_group_id: Option<GroupId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_agent_id: Option<AgentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_lease_id: Option<LeaseId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_harness: Option<HarnessKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_cwd: Option<std::path::PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_repo_root: Option<std::path::PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<ItemId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_ref: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: time::OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct FeedbackConfig {
    #[serde(default)]
    pub group_id: Option<GroupId>,
}
