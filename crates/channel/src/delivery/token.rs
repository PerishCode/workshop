use crate::{
    ChannelError, Result,
    vault::{BotSecret, ChannelVault},
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use time::OffsetDateTime;
use tokio::sync::Mutex;
use workshop_core::{CapabilityScope, ChannelId, CredentialHandle, HostRole};
use zeroize::Zeroizing;

const REFRESH_MARGIN: Duration = Duration::from_secs(120);

struct CachedToken {
    token: Zeroizing<String>,
    expires_at: Instant,
}

#[derive(Deserialize)]
struct TenantTokenResponse {
    code: i32,
    #[serde(default)]
    msg: String,
    #[serde(default)]
    tenant_access_token: String,
    #[serde(default)]
    expire: u64,
}

#[derive(Clone)]
pub struct TenantTokenCache {
    http: reqwest::Client,
    entries: Arc<Mutex<HashMap<(ChannelId, u64), CachedToken>>>,
}

impl TenantTokenCache {
    pub fn new(http: reqwest::Client) -> Self {
        Self {
            http,
            entries: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub async fn get_or_refresh(
        &self,
        channel_id: ChannelId,
        generation: u64,
        api_base: &str,
        secret: &BotSecret,
    ) -> Result<Zeroizing<String>> {
        if let Some(token) = self.get_cached(channel_id, generation).await {
            return Ok(token);
        }
        let fresh = self.fetch(api_base, secret).await?;
        let token = fresh.token.clone();
        let mut guard = self.entries.lock().await;
        guard.retain(|(id, g), _| *id != channel_id || *g == generation);
        guard.insert((channel_id, generation), fresh);
        Ok(token)
    }

    async fn get_cached(
        &self,
        channel_id: ChannelId,
        generation: u64,
    ) -> Option<Zeroizing<String>> {
        let now = Instant::now();
        let guard = self.entries.lock().await;
        let entry = guard.get(&(channel_id, generation))?;
        (entry.expires_at > now + REFRESH_MARGIN).then(|| entry.token.clone())
    }

    pub async fn invalidate(&self, channel_id: ChannelId) {
        self.entries
            .lock()
            .await
            .retain(|(id, _), _| *id != channel_id);
    }

    async fn fetch(&self, api_base: &str, secret: &BotSecret) -> Result<CachedToken> {
        let base = api_base.trim_end_matches('/');
        let url = format!("{base}/open-apis/auth/v3/tenant_access_token/internal");
        let resp = self
            .http
            .post(url)
            .json(&serde_json::json!({
                "app_id": secret.app_id,
                "app_secret": secret.app_secret,
            }))
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(ChannelError::Protocol(format!(
                "tenant token http {}",
                status.as_u16()
            )));
        }
        let body: TenantTokenResponse = resp.json().await?;
        if body.code != 0 || body.tenant_access_token.is_empty() {
            return Err(ChannelError::Protocol(format!(
                "tenant token code {}: {}",
                body.code, body.msg
            )));
        }
        let ttl = Duration::from_secs(body.expire.max(300));
        Ok(CachedToken {
            token: Zeroizing::new(body.tenant_access_token),
            expires_at: Instant::now() + ttl,
        })
    }
}

pub fn verified_user_token(
    vault: &ChannelVault,
    handle: &CredentialHandle,
    required_scope: CapabilityScope,
) -> Result<Zeroizing<String>> {
    let secret = vault.resolve_user(HostRole::Delivery, handle, required_scope)?;
    vault.verify_active_user(&secret, OffsetDateTime::now_utc())?;
    Ok(Zeroizing::new(secret.access_token.clone()))
}
