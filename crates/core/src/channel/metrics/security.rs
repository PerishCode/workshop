use crate::ChannelId;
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
