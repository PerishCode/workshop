use crate::ChannelId;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct RuleId(pub Uuid);

impl RuleId {
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }
}

impl Default for RuleId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for RuleId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::str::FromStr for RuleId {
    type Err = uuid::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse().map(Self)
    }
}

fn default_true() -> bool {
    true
}

fn default_per_sender_limit() -> u32 {
    5
}

fn default_per_chat_limit() -> u32 {
    12
}

fn default_per_channel_limit() -> u32 {
    30
}

fn default_global_limit() -> u32 {
    60
}

fn default_window_secs() -> u64 {
    600
}

fn default_cooldown_secs() -> u64 {
    300
}

fn default_quota_floor_pct() -> f64 {
    25.0
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RuleAction {
    StaticReply {
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        card_json: Option<serde_json::Value>,
    },
    DropSilent,
    PassToBreaker,
}

impl RuleAction {
    pub fn validate(&self) -> Result<(), String> {
        let Self::StaticReply { text, card_json } = self else {
            return Ok(());
        };
        let has_text = text.as_deref().is_some_and(|v| !v.trim().is_empty());
        let has_card = card_json.as_ref().is_some_and(|v| !v.is_null());
        if !has_text && !has_card {
            return Err("static_reply requires text or card_json".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StaticRule {
    pub id: RuleId,
    pub channel_id: ChannelId,
    #[serde(default)]
    pub priority: i32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub chat_type: Option<String>,
    #[serde(default)]
    pub chat_id: Option<String>,
    #[serde(default)]
    pub sender_id: Option<String>,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub keyword: Option<String>,
    pub action: RuleAction,
    #[serde(default)]
    pub cooldown_secs: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl StaticRule {
    pub fn validate(&self) -> Result<(), String> {
        self.action.validate()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CircuitMode {
    #[default]
    Auto,
    Open,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CircuitState {
    #[default]
    Closed,
    Open,
    QuotaShed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IngressStatus {
    #[default]
    Recorded,
    Woke,
    #[serde(rename = "handled_0token")]
    Handled0Token,
    DroppedSilent,
    Quarantined,
    CircuitBlocked,
    QuotaShed,
    AlertFolded,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BreakerConfig {
    pub channel_id: ChannelId,
    #[serde(default)]
    pub mode: CircuitMode,
    #[serde(default = "default_per_sender_limit")]
    pub per_sender_limit: u32,
    #[serde(default = "default_window_secs")]
    pub per_sender_window_secs: u64,
    #[serde(default = "default_per_chat_limit")]
    pub per_chat_limit: u32,
    #[serde(default = "default_window_secs")]
    pub per_chat_window_secs: u64,
    #[serde(default = "default_per_channel_limit")]
    pub per_channel_limit: u32,
    #[serde(default = "default_window_secs")]
    pub per_channel_window_secs: u64,
    #[serde(default = "default_global_limit")]
    pub global_limit: u32,
    #[serde(default = "default_window_secs")]
    pub global_window_secs: u64,
    #[serde(default = "default_cooldown_secs")]
    pub cooldown_secs: u64,
    #[serde(default = "default_quota_floor_pct")]
    pub quota_floor_pct: f64,
    #[serde(default)]
    pub quarantine_reply: Option<String>,
    #[serde(default)]
    pub degrade_reply: Option<String>,
    #[serde(default)]
    pub silent_degrade: bool,
    #[serde(default = "default_cooldown_secs")]
    pub reply_cooldown_secs: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl BreakerConfig {
    pub fn default_for(channel_id: ChannelId, now: OffsetDateTime) -> Self {
        Self {
            channel_id,
            mode: CircuitMode::Auto,
            per_sender_limit: default_per_sender_limit(),
            per_sender_window_secs: default_window_secs(),
            per_chat_limit: default_per_chat_limit(),
            per_chat_window_secs: default_window_secs(),
            per_channel_limit: default_per_channel_limit(),
            per_channel_window_secs: default_window_secs(),
            global_limit: default_global_limit(),
            global_window_secs: default_window_secs(),
            cooldown_secs: default_cooldown_secs(),
            quota_floor_pct: default_quota_floor_pct(),
            quarantine_reply: None,
            degrade_reply: None,
            silent_degrade: false,
            reply_cooldown_secs: default_cooldown_secs(),
            updated_at: now,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.quota_floor_pct.is_finite() || !(0.0..=100.0).contains(&self.quota_floor_pct) {
            return Err("quota_floor_pct must be between 0 and 100".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct AdmissionCounts {
    pub handled_0token: u64,
    pub blocked: u64,
    pub wakes: u64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CircuitStatus {
    pub channel_id: ChannelId,
    pub mode: CircuitMode,
    pub state: CircuitState,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub cooldown_until: Option<OffsetDateTime>,
    pub handled_0token_today: u64,
    pub blocked_today: u64,
    pub wakes_today: u64,
    #[serde(default)]
    pub quota_min_pct: Option<f64>,
}
