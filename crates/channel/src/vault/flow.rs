use super::{
    BotSecret, ChannelVault, UserSecret,
    oauth::{
        PendingDeviceSession, empty_user_secret, ensure_not_active_overwrite,
        ensure_offline_access, parse_grant_payload, require_offline_access, token_stamp,
        verify_open_id,
    },
};
use crate::{ChannelError, Result};
use serde::Deserialize;
use time::{Duration, OffsetDateTime};
use workshop_core::{
    ActorKind, ChannelId, DeviceAuthStart, FeishuAuthStatus, UserGrantStatus, UserTokenState,
};
use zeroize::Zeroizing;

const DEFAULT_API_BASE: &str = "https://open.feishu.cn";
const DEVICE_GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:device_code";
const DEFAULT_INTERVAL_SECS: u64 = 5;
const DEFAULT_EXPIRES_IN_SECS: u64 = 600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DevicePollResult {
    Pending { interval: u64 },
    SlowDown { interval: u64 },
    Authorized(UserTokenState),
}

#[derive(Deserialize)]
struct DeviceAuthResponse {
    #[serde(default)]
    device_code: String,
    #[serde(default)]
    user_code: String,
    #[serde(default)]
    verification_uri: String,
    #[serde(default)]
    verification_uri_complete: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
    #[serde(default)]
    interval: Option<u64>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

fn clean_opt(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(String::from)
}

fn oauth_error_code(raw: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    val.get("error")
        .and_then(serde_json::Value::as_str)
        .map(String::from)
}

#[derive(Clone)]
pub struct FeishuOAuthClient {
    vault: ChannelVault,
    http: reqwest::Client,
    default_api_base: Option<String>,
}

impl FeishuOAuthClient {
    pub fn new(
        vault: ChannelVault,
        http: reqwest::Client,
        default_api_base: Option<String>,
    ) -> Self {
        Self {
            vault,
            http,
            default_api_base,
        }
    }

    pub fn vault(&self) -> &ChannelVault {
        &self.vault
    }

    fn retain(&self, id: ChannelId, slot: &str, raw: &str, reason: &str) -> Result<UserTokenState> {
        self.vault
            .retain_user_return(id, slot, raw, Some(reason.into()))
    }

    fn base(&self, override_base: Option<&str>) -> String {
        override_base
            .or(self.default_api_base.as_deref())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or(DEFAULT_API_BASE)
            .trim_end_matches('/')
            .to_string()
    }

    fn bot_credentials(&self, channel_id: ChannelId) -> Result<BotSecret> {
        self.vault
            .read_bot_secret(channel_id, ActorKind::Bot.default_slot())?
            .ok_or_else(|| ChannelError::Auth("bot credentials not provisioned".into()))
    }

    pub fn status(&self, channel_id: ChannelId, actor_slot: &str) -> Result<FeishuAuthStatus> {
        self.vault.feishu_auth_status(channel_id, actor_slot)
    }

    pub fn recover(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
        payload: Option<&str>,
        verified_open_id: Option<&str>,
    ) -> Result<UserTokenState> {
        self.vault
            .recover_user_grant(channel_id, actor_slot, payload, verified_open_id)
    }

    pub fn revoke(&self, channel_id: ChannelId, actor_slot: &str) -> Result<UserTokenState> {
        self.vault.revoke_user_local(channel_id, actor_slot)
    }

    pub async fn start_device_login(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
        scopes: &[String],
        expected_open_id: Option<&str>,
        force: bool,
        api_base: Option<&str>,
    ) -> Result<DeviceAuthStart> {
        let current = self
            .vault
            .user_state(channel_id, actor_slot)?
            .map(|s| s.status);
        ensure_not_active_overwrite(current, force)?;
        let bot = self.bot_credentials(channel_id)?;
        let normalized_scopes = ensure_offline_access(scopes);
        let scope_param = normalized_scopes.join(" ");
        let base = self.base(api_base);
        let url = format!("{base}/open-apis/authen/v2/oauth/device_authorization");
        let resp = self
            .http
            .post(url)
            .form(&[
                ("client_id", bot.app_id.as_str()),
                ("client_secret", bot.app_secret.as_str()),
                ("scope", scope_param.as_str()),
            ])
            .send()
            .await?;
        let http_ok = resp.status().is_success();
        let body: DeviceAuthResponse = resp
            .json()
            .await
            .map_err(|_| ChannelError::Auth("invalid device authorization response".into()))?;
        if !http_ok || body.error.is_some() || body.device_code.is_empty() {
            let msg = body
                .error_description
                .or(body.error)
                .unwrap_or_else(|| "device authorization rejected".into());
            return Err(ChannelError::Auth(msg));
        }
        let session_id = ChannelVault::new_session_id()?;
        let expires_in = body.expires_in.unwrap_or(DEFAULT_EXPIRES_IN_SECS).max(1);
        let interval = body.interval.unwrap_or(DEFAULT_INTERVAL_SECS).max(1);
        let expected = clean_opt(expected_open_id);
        let session = PendingDeviceSession {
            session_id: session_id.clone(),
            device_code: body.device_code,
            app_id: bot.app_id.clone(),
            scopes: normalized_scopes.clone(),
            expected_open_id: expected.clone(),
            api_base: api_base.map(String::from),
            interval,
            expires_at: OffsetDateTime::now_utc() + Duration::seconds(expires_in as i64),
        };
        self.vault
            .save_pending_device(channel_id, actor_slot, &session)?;
        Ok(DeviceAuthStart {
            session_id: session_id.clone(),
            device_code_handle: session_id,
            verification_uri: body.verification_uri,
            verification_uri_complete: body.verification_uri_complete,
            user_code: body.user_code,
            expires_in,
            interval,
            scopes: normalized_scopes,
            expected_open_id: expected,
        })
    }

    pub async fn poll_device_login(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
        session_id: Option<&str>,
        force: bool,
        api_base: Option<&str>,
    ) -> Result<DevicePollResult> {
        let current = self
            .vault
            .user_state(channel_id, actor_slot)?
            .map(|s| s.status);
        ensure_not_active_overwrite(current, force)?;
        let session = self
            .vault
            .load_pending_device(channel_id, actor_slot)?
            .ok_or_else(|| ChannelError::Auth("no pending device login session".into()))?;
        if let Some(id) = session_id.map(str::trim).filter(|v| !v.is_empty())
            && id != session.session_id
        {
            return Err(ChannelError::Auth("device session_id mismatch".into()));
        }
        if session.expires_at <= OffsetDateTime::now_utc() {
            self.vault.clear_pending_device(channel_id, actor_slot)?;
            return Err(ChannelError::Auth("device login session expired".into()));
        }
        let bot = self.bot_credentials(channel_id)?;
        let base = self.base(api_base.or(session.api_base.as_deref()));
        let url = format!("{base}/open-apis/authen/v2/oauth/token");
        let resp = self
            .http
            .post(url)
            .form(&[
                ("grant_type", DEVICE_GRANT_TYPE),
                ("device_code", session.device_code.as_str()),
                ("client_id", bot.app_id.as_str()),
                ("client_secret", bot.app_secret.as_str()),
            ])
            .send()
            .await?;
        let status_code = resp.status();
        let raw = Zeroizing::new(resp.text().await?);
        if let Some(err) = oauth_error_code(&raw) {
            return self.handle_device_error(channel_id, actor_slot, &session, &err);
        }
        let mut staged = empty_user_secret(
            bot.app_id.clone(),
            session.expected_open_id.clone(),
            session.scopes.clone(),
            UserGrantStatus::Uncertain,
            Some("device exchange response retained before commit".into()),
        );
        staged.retained_return = Some(raw.as_str().to_string());
        self.vault.put_user(channel_id, actor_slot, &staged)?;
        if !status_code.is_success() {
            let reason = format!("device token http {}", status_code.as_u16());
            let _ = self.retain(channel_id, actor_slot, &raw, &reason);
            return Err(ChannelError::Auth(reason));
        }
        let state = self
            .finalize_grant(
                channel_id,
                actor_slot,
                &bot.app_id,
                &raw,
                &session.scopes,
                session.expected_open_id.clone(),
                None,
                &base,
            )
            .await?;
        self.vault.clear_pending_device(channel_id, actor_slot)?;
        Ok(DevicePollResult::Authorized(state))
    }

    fn handle_device_error(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
        session: &PendingDeviceSession,
        code: &str,
    ) -> Result<DevicePollResult> {
        if code == "authorization_pending" {
            return Ok(DevicePollResult::Pending {
                interval: session.interval,
            });
        }
        if code == "slow_down" {
            let mut next = session.clone();
            next.interval = (session.interval + 5).min(60);
            self.vault
                .save_pending_device(channel_id, actor_slot, &next)?;
            return Ok(DevicePollResult::SlowDown {
                interval: next.interval,
            });
        }
        if matches!(code, "access_denied" | "expired_token") {
            self.vault.clear_pending_device(channel_id, actor_slot)?;
            return Err(ChannelError::Auth(format!("device login {code}")));
        }
        Err(ChannelError::Auth(format!("device login error: {code}")))
    }

    pub async fn refresh_user_grant(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
        api_base: Option<&str>,
    ) -> Result<UserTokenState> {
        let current = self
            .vault
            .read_user_secret(channel_id, actor_slot)?
            .ok_or_else(|| ChannelError::Auth("user grant not found".into()))?;
        if current.status == UserGrantStatus::Uncertain {
            return Err(ChannelError::Auth(
                "user grant is uncertain; run recover from retained_return or revoke before re-login".into(),
            ));
        }
        if matches!(
            current.status,
            UserGrantStatus::Disconnected | UserGrantStatus::Revoked
        ) {
            return Err(ChannelError::Auth("user grant is not refreshable".into()));
        }
        require_offline_access(&current.scopes)?;
        let refresh_token = Zeroizing::new(
            current
                .refresh_token
                .clone()
                .filter(|v| !v.is_empty())
                .ok_or_else(|| ChannelError::Auth("missing refresh_token".into()))?,
        );
        let bot = self.bot_credentials(channel_id)?;
        let base = self.base(api_base);
        self.vault
            .mark_user_uncertain(channel_id, actor_slot, Some("refresh in flight".into()))?;
        let url = format!("{base}/open-apis/authen/v2/oauth/token");
        let sent = self
            .http
            .post(url)
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token.as_str()),
                ("client_id", bot.app_id.as_str()),
                ("client_secret", bot.app_secret.as_str()),
            ])
            .send()
            .await;
        let resp = match sent {
            Ok(resp) => resp,
            Err(err) => {
                let msg = Some(format!("refresh transport interrupted: {err}"));
                let _ = self.vault.mark_user_uncertain(channel_id, actor_slot, msg);
                return Err(err.into());
            }
        };
        let status_code = resp.status();
        let raw = Zeroizing::new(resp.text().await?);
        self.retain(
            channel_id,
            actor_slot,
            &raw,
            "refresh response retained before commit",
        )?;
        if !status_code.is_success() {
            let reason = format!("refresh token http {}", status_code.as_u16());
            let _ = self.retain(channel_id, actor_slot, &raw, &reason);
            return Err(ChannelError::Auth(reason));
        }
        self.finalize_grant(
            channel_id,
            actor_slot,
            &bot.app_id,
            &raw,
            &current.scopes,
            current.expected_open_id.clone(),
            current.refresh_token.clone(),
            &base,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn finalize_grant(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
        app_id: &str,
        raw: &str,
        fallback_scopes: &[String],
        expected_open_id: Option<String>,
        fallback_refresh: Option<String>,
        api_base: &str,
    ) -> Result<UserTokenState> {
        let now = OffsetDateTime::now_utc();
        let parsed = match parse_grant_payload(raw, now) {
            Ok(v) => v,
            Err(err) => {
                let _ = self.retain(channel_id, actor_slot, raw, &err.to_string());
                return Err(err);
            }
        };
        let scopes = if parsed.scopes.is_empty() {
            fallback_scopes.to_vec()
        } else {
            parsed.scopes.clone()
        };
        if let Err(err) = require_offline_access(&scopes) {
            let _ = self.retain(channel_id, actor_slot, raw, &err.to_string());
            return Err(err);
        }
        let fetched = self
            .fetch_user_open_id(api_base, parsed.access_token.as_str())
            .await;
        let bound = match fetched {
            Ok(id) => Some(id),
            Err(_) if parsed.open_id.is_some() => parsed.open_id.clone(),
            Err(err) if expected_open_id.is_some() => {
                let _ = self.retain(channel_id, actor_slot, raw, &err.to_string());
                return Err(err);
            }
            Err(_) => None,
        };
        if let Err(err) = verify_open_id(expected_open_id.as_deref(), bound.as_deref()) {
            let _ = self.retain(channel_id, actor_slot, raw, &err.to_string());
            return Err(err);
        }
        let stamp = token_stamp(parsed.access_token.as_str());
        let secret = UserSecret {
            app_id: app_id.to_string(),
            access_token: parsed.access_token.as_str().to_string(),
            refresh_token: parsed
                .refresh_token
                .map(|v| v.as_str().to_string())
                .or(fallback_refresh),
            scopes,
            expires_at: parsed.expires_at,
            refresh_expires_at: parsed.refresh_expires_at,
            expected_open_id,
            bound_open_id: bound,
            token_stamp: Some(stamp),
            retained_return: None,
            status: UserGrantStatus::Active,
            last_error: None,
        };
        self.vault.put_user(channel_id, actor_slot, &secret)
    }

    pub async fn fetch_user_open_id(&self, api_base: &str, access_token: &str) -> Result<String> {
        let base = api_base.trim_end_matches('/');
        let url = format!("{base}/open-apis/authen/v1/user_info");
        let resp = self.http.get(url).bearer_auth(access_token).send().await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(ChannelError::Auth(format!(
                "user_info http {}",
                status.as_u16()
            )));
        }
        let body: serde_json::Value = resp.json().await?;
        if let Some(code) = body.get("code").and_then(serde_json::Value::as_i64)
            && code != 0
        {
            let msg = body
                .get("msg")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("user_info rejected");
            return Err(ChannelError::Auth(format!("user_info code {code}: {msg}")));
        }
        body.pointer("/data/open_id")
            .or_else(|| body.get("open_id"))
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(String::from)
            .ok_or_else(|| ChannelError::Auth("missing open_id in user_info response".into()))
    }
}
