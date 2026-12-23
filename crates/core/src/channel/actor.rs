use crate::ChannelId;
use time::OffsetDateTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    Bot,
    User,
}

impl ActorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bot => "bot",
            Self::User => "user",
        }
    }

    pub fn default_slot(self) -> &'static str {
        match self {
            Self::Bot => "bot",
            Self::User => "user",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityScope {
    Ingress,
    Delivery,
    UserRead,
    UserWrite,
}

impl CapabilityScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ingress => "ingress",
            Self::Delivery => "delivery",
            Self::UserRead => "user_read",
            Self::UserWrite => "user_write",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "ingress" => Some(Self::Ingress),
            "delivery" => Some(Self::Delivery),
            "user_read" => Some(Self::UserRead),
            "user_write" => Some(Self::UserWrite),
            _ => None,
        }
    }

    pub fn allows_actor(self, actor: ActorKind) -> bool {
        match self {
            Self::Ingress | Self::Delivery => actor == ActorKind::Bot,
            Self::UserRead | Self::UserWrite => actor == ActorKind::User,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostRole {
    Ingress,
    Delivery,
}

impl HostRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ingress => "ingress",
            Self::Delivery => "delivery",
        }
    }

    pub fn socket_name(self) -> &'static str {
        match self {
            Self::Ingress => "channel-ingress.sock",
            Self::Delivery => "channel-delivery.sock",
        }
    }

    pub fn allows(self, actor: ActorKind, scope: CapabilityScope) -> bool {
        let user_scope = matches!(
            scope,
            CapabilityScope::UserRead | CapabilityScope::UserWrite
        );
        let bot_delivery = actor == ActorKind::Bot && scope == CapabilityScope::Delivery;
        let user_delivery = actor == ActorKind::User && user_scope;
        match self {
            Self::Ingress => actor == ActorKind::Bot && scope == CapabilityScope::Ingress,
            Self::Delivery => bot_delivery || user_delivery,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserGrantStatus {
    #[default]
    Disconnected,
    Active,
    Expired,
    Revoked,
    RefreshFailed,
    Uncertain,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ActorSlot {
    pub channel_id: ChannelId,
    pub actor: ActorKind,
    pub actor_slot: String,
    pub generation: u64,
    #[serde(default)]
    pub scopes: Vec<String>,
    pub has_credentials: bool,
    pub credential_hint: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UserTokenState {
    pub channel_id: ChannelId,
    pub actor_slot: String,
    pub generation: u64,
    pub status: UserGrantStatus,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub expires_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub refresh_expires_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub expected_open_id: Option<String>,
    #[serde(default)]
    pub bound_open_id: Option<String>,
    #[serde(default)]
    pub token_stamp: Option<String>,
    #[serde(default)]
    pub has_retained_return: bool,
    pub last_error: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeviceAuthStart {
    pub session_id: String,
    pub device_code_handle: String,
    pub verification_uri: String,
    #[serde(default)]
    pub verification_uri_complete: Option<String>,
    pub user_code: String,
    pub expires_in: u64,
    pub interval: u64,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub expected_open_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FeishuAuthStatus {
    pub channel_id: ChannelId,
    pub has_bot_credentials: bool,
    #[serde(default)]
    pub bot_hint: Option<String>,
    #[serde(default)]
    pub bot_generation: Option<u64>,
    pub user_status: UserGrantStatus,
    #[serde(default)]
    pub user_generation: Option<u64>,
    #[serde(default)]
    pub expected_open_id: Option<String>,
    #[serde(default)]
    pub bound_open_id: Option<String>,
    #[serde(default)]
    pub token_stamp: Option<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub expires_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub refresh_expires_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub has_retained_return: bool,
    #[serde(default)]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CredentialHandle {
    pub channel_id: ChannelId,
    pub actor: ActorKind,
    pub actor_slot: String,
    pub generation: u64,
    pub cap_token: String,
    pub nonce: String,
}
