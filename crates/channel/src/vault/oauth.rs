use super::{ChannelVault, PrivateFile, SealedEnvelope, UserSecret, permit::random_hex};
use crate::{ChannelError, Result};
use ring::digest;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use time::{Duration, OffsetDateTime};
use workshop_core::{ActorKind, ChannelId, FeishuAuthStatus, UserGrantStatus, UserTokenState};
use zeroize::{Zeroize, Zeroizing};

pub const OFFLINE_ACCESS_SCOPE: &str = "offline_access";

pub fn token_stamp(access_token: &str) -> String {
    let sum = digest::digest(&digest::SHA256, access_token.as_bytes());
    hex::encode(sum.as_ref())
}

pub fn verify_token_stamp(access_token: &str, expected_stamp: &str) -> Result<()> {
    let actual = token_stamp(access_token);
    let (a, b) = (actual.as_bytes(), expected_stamp.as_bytes());
    let mut diff = a.len() ^ b.len();
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= usize::from(x ^ y);
    }
    if diff != 0 {
        return Err(ChannelError::Auth("token stamp mismatch".into()));
    }
    Ok(())
}

pub fn verify_open_id(expected: Option<&str>, bound: Option<&str>) -> Result<()> {
    let Some(exp) = expected.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(());
    };
    let got = bound
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            ChannelError::Auth("missing bound open_id for expected_open_id verification".into())
        })?;
    if exp != got {
        return Err(ChannelError::Auth(
            "bound open_id does not match expected_open_id".into(),
        ));
    }
    Ok(())
}

pub fn normalize_scopes(scopes: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for item in scopes {
        for part in item.split_whitespace() {
            let trimmed = part.trim();
            if !trimmed.is_empty() && !out.iter().any(|s: &String| s == trimmed) {
                out.push(trimmed.to_string());
            }
        }
    }
    out
}

pub fn ensure_offline_access(scopes: &[String]) -> Vec<String> {
    let mut out = normalize_scopes(scopes);
    if !out.iter().any(|s| s == OFFLINE_ACCESS_SCOPE) {
        out.push(OFFLINE_ACCESS_SCOPE.to_string());
    }
    out
}

pub fn require_offline_access(scopes: &[String]) -> Result<()> {
    if scopes.iter().any(|s| s == OFFLINE_ACCESS_SCOPE) {
        Ok(())
    } else {
        Err(ChannelError::Auth(
            "offline_access scope is required".into(),
        ))
    }
}

pub fn ensure_not_active_overwrite(current: Option<UserGrantStatus>, force: bool) -> Result<()> {
    if current == Some(UserGrantStatus::Active) && !force {
        return Err(ChannelError::Auth(
            "active user session already exists; revoke or force overwrite".into(),
        ));
    }
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct PendingDeviceSession {
    pub(super) session_id: String,
    pub(super) device_code: String,
    pub(super) app_id: String,
    pub(super) scopes: Vec<String>,
    #[serde(default)]
    pub(super) expected_open_id: Option<String>,
    #[serde(default)]
    pub(super) api_base: Option<String>,
    pub(super) interval: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub(super) expires_at: OffsetDateTime,
}

impl Drop for PendingDeviceSession {
    fn drop(&mut self) {
        self.device_code.zeroize();
    }
}

#[derive(Clone, Debug)]
pub struct ParsedGrant {
    pub access_token: Zeroizing<String>,
    pub refresh_token: Option<Zeroizing<String>>,
    pub scopes: Vec<String>,
    pub expires_at: Option<OffsetDateTime>,
    pub refresh_expires_at: Option<OffsetDateTime>,
    pub open_id: Option<String>,
}

fn clean_opt(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(String::from)
}

fn parse_expiry(secs: Option<i64>, now: OffsetDateTime) -> Option<OffsetDateTime> {
    secs.filter(|v| *v > 0).map(|v| now + Duration::seconds(v))
}

pub fn parse_grant_payload(raw: &str, now: OffsetDateTime) -> Result<ParsedGrant> {
    let root: serde_json::Value = serde_json::from_str(raw)
        .map_err(|_| ChannelError::Auth("invalid oauth token json payload".into()))?;
    if let Some(err) = root.get("error").and_then(serde_json::Value::as_str) {
        let desc = root
            .get("error_description")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(err);
        return Err(ChannelError::Auth(format!("oauth error {err}: {desc}")));
    }
    if let Some(code) = root.get("code").and_then(serde_json::Value::as_i64)
        && code != 0
    {
        let msg = root
            .get("msg")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("token exchange failed");
        return Err(ChannelError::Auth(format!("oauth code {code}: {msg}")));
    }
    let body = root.get("data").unwrap_or(&root);
    let access_token = body
        .get("access_token")
        .and_then(serde_json::Value::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| ChannelError::Auth("missing access_token in oauth payload".into()))?;
    let refresh_token = body
        .get("refresh_token")
        .and_then(serde_json::Value::as_str)
        .filter(|v| !v.is_empty())
        .map(|v| Zeroizing::new(v.to_string()));
    let scopes = body
        .get("scope")
        .and_then(serde_json::Value::as_str)
        .map(|s| normalize_scopes(&[s.to_string()]))
        .unwrap_or_default();
    let expires_in = body
        .get("expires_in")
        .and_then(serde_json::Value::as_i64)
        .or_else(|| body.get("expire").and_then(serde_json::Value::as_i64));
    let refresh_expires_in = body
        .get("refresh_token_expires_in")
        .and_then(serde_json::Value::as_i64)
        .or_else(|| {
            body.get("refresh_expires_in")
                .and_then(serde_json::Value::as_i64)
        });
    let open_id = clean_opt(body.get("open_id").and_then(serde_json::Value::as_str));
    Ok(ParsedGrant {
        access_token: Zeroizing::new(access_token.to_string()),
        refresh_token,
        scopes,
        expires_at: parse_expiry(expires_in, now),
        refresh_expires_at: parse_expiry(refresh_expires_in, now),
        open_id,
    })
}

pub(super) fn user_state_from_env(env: &SealedEnvelope) -> UserTokenState {
    UserTokenState {
        channel_id: env.channel_id,
        actor_slot: env.actor_slot.clone(),
        generation: env.generation,
        status: env.user_status.unwrap_or(UserGrantStatus::Disconnected),
        scopes: env.scopes.clone(),
        expires_at: env.expires_at,
        refresh_expires_at: env.refresh_expires_at,
        expected_open_id: env.expected_open_id.clone(),
        bound_open_id: env.bound_open_id.clone(),
        token_stamp: env.token_stamp.clone(),
        has_retained_return: env.has_retained_return,
        last_error: env.last_error.clone(),
        updated_at: env.updated_at,
    }
}

pub(super) fn empty_user_secret(
    app_id: String,
    expected_open_id: Option<String>,
    scopes: Vec<String>,
    status: UserGrantStatus,
    last_error: Option<String>,
) -> UserSecret {
    UserSecret {
        app_id,
        access_token: String::new(),
        refresh_token: None,
        scopes,
        expires_at: None,
        refresh_expires_at: None,
        expected_open_id,
        bound_open_id: None,
        token_stamp: None,
        retained_return: None,
        status,
        last_error,
    }
}

impl ChannelVault {
    pub fn feishu_auth_status(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
    ) -> Result<FeishuAuthStatus> {
        let bot =
            self.actor_slot_info(channel_id, ActorKind::Bot, ActorKind::Bot.default_slot())?;
        let user = self.user_state(channel_id, actor_slot)?;
        Ok(FeishuAuthStatus {
            channel_id,
            has_bot_credentials: bot.is_some(),
            bot_hint: bot.as_ref().and_then(|v| v.credential_hint.clone()),
            bot_generation: bot.as_ref().map(|v| v.generation),
            user_status: user
                .as_ref()
                .map_or(UserGrantStatus::Disconnected, |v| v.status),
            user_generation: user.as_ref().map(|v| v.generation),
            expected_open_id: user.as_ref().and_then(|v| v.expected_open_id.clone()),
            bound_open_id: user.as_ref().and_then(|v| v.bound_open_id.clone()),
            token_stamp: user.as_ref().and_then(|v| v.token_stamp.clone()),
            scopes: user.as_ref().map(|v| v.scopes.clone()).unwrap_or_default(),
            expires_at: user.as_ref().and_then(|v| v.expires_at),
            refresh_expires_at: user.as_ref().and_then(|v| v.refresh_expires_at),
            has_retained_return: user.as_ref().is_some_and(|v| v.has_retained_return),
            last_error: user.as_ref().and_then(|v| v.last_error.clone()),
        })
    }

    pub fn verify_active_user(&self, secret: &UserSecret, now: OffsetDateTime) -> Result<()> {
        if secret.status == UserGrantStatus::Uncertain {
            return Err(ChannelError::Auth(
                "user grant is uncertain; run recover from retained_return or revoke".into(),
            ));
        }
        if secret.status != UserGrantStatus::Active {
            return Err(ChannelError::Auth("user grant is not active".into()));
        }
        if secret.access_token.is_empty() {
            return Err(ChannelError::Auth("user access_token is empty".into()));
        }
        if secret.expires_at.is_some_and(|exp| exp <= now) {
            return Err(ChannelError::Auth("user access_token expired".into()));
        }
        let stamp = secret
            .token_stamp
            .as_deref()
            .ok_or_else(|| ChannelError::Auth("missing token_stamp on active user grant".into()))?;
        verify_token_stamp(&secret.access_token, stamp)?;
        verify_open_id(
            secret.expected_open_id.as_deref(),
            secret.bound_open_id.as_deref(),
        )
    }

    pub fn read_user_secret(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
    ) -> Result<Option<UserSecret>> {
        let Some(env) = self.read_envelope(channel_id, ActorKind::User, actor_slot)? else {
            return Ok(None);
        };
        let plain = self.open(&env)?;
        Ok(Some(serde_json::from_slice(&plain)?))
    }

    pub(super) fn read_bot_secret(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
    ) -> Result<Option<super::BotSecret>> {
        let Some(env) = self.read_envelope(channel_id, ActorKind::Bot, actor_slot)? else {
            return Ok(None);
        };
        let plain = self.open(&env)?;
        Ok(Some(serde_json::from_slice(&plain)?))
    }

    pub fn mark_user_uncertain(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
        reason: Option<String>,
    ) -> Result<UserTokenState> {
        let mut secret = self
            .read_user_secret(channel_id, actor_slot)?
            .ok_or_else(|| ChannelError::Auth("user grant not found".into()))?;
        secret.status = UserGrantStatus::Uncertain;
        secret.last_error = reason;
        self.put_user(channel_id, actor_slot, &secret)
    }

    pub fn retain_user_return(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
        raw_payload: &str,
        reason: Option<String>,
    ) -> Result<UserTokenState> {
        let mut secret = self
            .read_user_secret(channel_id, actor_slot)?
            .ok_or_else(|| ChannelError::Auth("user grant not found".into()))?;
        secret.status = UserGrantStatus::Uncertain;
        secret.retained_return = Some(raw_payload.to_string());
        if reason.is_some() {
            secret.last_error = reason;
        }
        self.put_user(channel_id, actor_slot, &secret)
    }

    pub fn recover_user_grant(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
        fallback_payload: Option<&str>,
        verified_open_id: Option<&str>,
    ) -> Result<UserTokenState> {
        let current = self
            .read_user_secret(channel_id, actor_slot)?
            .ok_or_else(|| ChannelError::Auth("user grant not found".into()))?;
        let candidate = fallback_payload
            .map(str::to_string)
            .or_else(|| current.retained_return.clone())
            .ok_or_else(|| {
                ChannelError::Auth("no retained_return available; re-login required".into())
            })?;
        let now = OffsetDateTime::now_utc();
        let parsed = parse_grant_payload(&candidate, now)?;
        let scopes = if parsed.scopes.is_empty() {
            normalize_scopes(&current.scopes)
        } else {
            parsed.scopes.clone()
        };
        require_offline_access(&scopes)?;
        let bound = clean_opt(verified_open_id)
            .or_else(|| parsed.open_id.clone())
            .or_else(|| current.bound_open_id.clone());
        verify_open_id(current.expected_open_id.as_deref(), bound.as_deref())?;
        let stamp = token_stamp(parsed.access_token.as_str());
        let next = UserSecret {
            app_id: current.app_id.clone(),
            access_token: parsed.access_token.as_str().to_string(),
            refresh_token: parsed
                .refresh_token
                .map(|v| v.as_str().to_string())
                .or_else(|| current.refresh_token.clone()),
            scopes,
            expires_at: parsed.expires_at,
            refresh_expires_at: parsed.refresh_expires_at.or(current.refresh_expires_at),
            expected_open_id: current.expected_open_id.clone(),
            bound_open_id: bound,
            token_stamp: Some(stamp),
            retained_return: None,
            status: UserGrantStatus::Active,
            last_error: None,
        };
        self.put_user(channel_id, actor_slot, &next)
    }

    pub fn revoke_user_local(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
    ) -> Result<UserTokenState> {
        let prev = self.read_user_secret(channel_id, actor_slot)?;
        let app_id = prev.as_ref().map(|v| v.app_id.clone()).unwrap_or_default();
        let expected_open_id = prev.and_then(|v| v.expected_open_id.clone());
        let cleared = empty_user_secret(
            app_id,
            expected_open_id,
            Vec::new(),
            UserGrantStatus::Revoked,
            Some("local user grant cleared; remote revocation not claimed".into()),
        );
        self.clear_pending_device(channel_id, actor_slot)?;
        self.put_user(channel_id, actor_slot, &cleared)
    }

    fn pending_path(&self, channel_id: ChannelId, actor_slot: &str) -> PathBuf {
        self.root()
            .join(channel_id.to_string())
            .join(ActorKind::User.as_str())
            .join(format!("{actor_slot}.device.seal"))
    }

    pub(super) fn new_session_id() -> Result<String> {
        random_hex(16)
    }

    pub(super) fn save_pending_device(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
        session: &PendingDeviceSession,
    ) -> Result<()> {
        let plain = Zeroizing::new(serde_json::to_vec(session)?);
        let (ciphertext, nonce) = self.seal(channel_id, ActorKind::User, actor_slot, 0, &plain)?;
        let env = SealedEnvelope {
            channel_id,
            actor: ActorKind::User,
            actor_slot: actor_slot.into(),
            generation: 0,
            scopes: session.scopes.clone(),
            hint: None,
            user_status: Some(UserGrantStatus::Disconnected),
            expires_at: Some(session.expires_at),
            refresh_expires_at: None,
            expected_open_id: session.expected_open_id.clone(),
            bound_open_id: None,
            token_stamp: None,
            has_retained_return: false,
            last_error: None,
            ciphertext,
            nonce,
            updated_at: OffsetDateTime::now_utc(),
        };
        let bytes = serde_json::to_vec(&env)?;
        PrivateFile::new(self.pending_path(channel_id, actor_slot)).write_atomic(&bytes)
    }

    pub(super) fn load_pending_device(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
    ) -> Result<Option<PendingDeviceSession>> {
        let path = self.pending_path(channel_id, actor_slot);
        if !path.exists() {
            return Ok(None);
        }
        let raw = PrivateFile::new(path).read()?;
        let env: SealedEnvelope = serde_json::from_slice(&raw)?;
        let plain = self.open(&env)?;
        Ok(Some(serde_json::from_slice(&plain)?))
    }

    pub(super) fn clear_pending_device(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
    ) -> Result<()> {
        PrivateFile::new(self.pending_path(channel_id, actor_slot)).remove()
    }
}
