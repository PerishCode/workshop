use crate::{ChannelError, Result};
use serde::{Deserialize, Serialize};
use std::fmt;
use time::OffsetDateTime;
use workshop_core::UserGrantStatus;
use zeroize::Zeroize;

#[derive(Clone, Serialize, Deserialize)]
pub struct BotSecret {
    pub app_id: String,
    pub app_secret: String,
    #[serde(default)]
    pub encrypt_key: Option<String>,
    #[serde(default)]
    pub verification_token: Option<String>,
}

impl Drop for BotSecret {
    fn drop(&mut self) {
        self.app_secret.zeroize();
        if let Some(ref mut v) = self.encrypt_key {
            v.zeroize();
        }
        if let Some(ref mut v) = self.verification_token {
            v.zeroize();
        }
    }
}

impl fmt::Debug for BotSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BotSecret")
            .field("app_id", &self.app_id)
            .field("app_secret", &"[redacted]")
            .field(
                "encrypt_key",
                &self.encrypt_key.as_ref().map(|_| "[redacted]"),
            )
            .field(
                "verification_token",
                &self.verification_token.as_ref().map(|_| "[redacted]"),
            )
            .finish()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct UserSecret {
    pub app_id: String,
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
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
    pub retained_return: Option<String>,
    #[serde(default)]
    pub status: UserGrantStatus,
    #[serde(default)]
    pub last_error: Option<String>,
}

impl Drop for UserSecret {
    fn drop(&mut self) {
        self.access_token.zeroize();
        if let Some(ref mut v) = self.refresh_token {
            v.zeroize();
        }
        if let Some(ref mut v) = self.retained_return {
            v.zeroize();
        }
    }
}

impl fmt::Debug for UserSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UserSecret")
            .field("app_id", &self.app_id)
            .field("access_token", &"[redacted]")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "[redacted]"),
            )
            .field("scopes", &self.scopes)
            .field("expected_open_id", &self.expected_open_id)
            .field("bound_open_id", &self.bound_open_id)
            .field("token_stamp", &self.token_stamp)
            .field("has_retained_return", &self.retained_return.is_some())
            .field("status", &self.status)
            .finish()
    }
}

pub(crate) fn validate_slot(slot: &str) -> Result<&str> {
    let valid = !slot.is_empty()
        && slot.len() <= 48
        && slot
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid {
        return Err(ChannelError::Protocol("invalid actor slot".into()));
    }
    Ok(slot)
}

pub(crate) fn mask_hint(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() <= 4 {
        return "****".into();
    }
    let prefix: String = chars[..4].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}…{suffix}")
}
