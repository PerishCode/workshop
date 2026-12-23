mod http;
mod plan;
mod space;

use super::{FeishuDelivery, TenantTokenCache};
use crate::{ChannelError, Result, vault::ChannelVault};
pub(crate) use http::read_bounded;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt;
use time::OffsetDateTime;
use workshop_core::{
    ActorKind, CapabilityScope, CredentialHandle, HostRole, OfficeAction as A, UserGrantStatus,
    extract_wiki_target,
};
use zeroize::Zeroizing;

pub(crate) const DEFAULT_API_BASE: &str = "https://open.feishu.cn";
pub const MAX_DRIVE_BYTES: usize = 20 * 1024 * 1024;

#[derive(Clone)]
pub struct FeishuCredentials {
    pub credential: CredentialHandle,
    pub api_base: Option<String>,
    pub user_handle: Option<CredentialHandle>,
}

impl FeishuCredentials {
    pub fn new(credential: CredentialHandle) -> Self {
        Self {
            credential,
            api_base: None,
            user_handle: None,
        }
    }

    pub fn with_api_base(credential: CredentialHandle, api_base: impl Into<String>) -> Self {
        Self {
            credential,
            api_base: Some(api_base.into()),
            user_handle: None,
        }
    }

    pub fn with_user_handle(mut self, handle: CredentialHandle) -> Self {
        self.user_handle = Some(handle);
        self
    }

    pub(crate) fn base_url(&self) -> &str {
        self.api_base
            .as_deref()
            .unwrap_or(DEFAULT_API_BASE)
            .trim_end_matches('/')
    }
}

impl fmt::Debug for FeishuCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FeishuCredentials")
            .field("channel_id", &self.credential.channel_id)
            .field("generation", &self.credential.generation)
            .field("api_base", &self.api_base)
            .field("has_user_handle", &self.user_handle.is_some())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct OfficeCommand {
    pub credential: CredentialHandle,
    #[serde(default)]
    pub api_base: Option<String>,
    pub action: A,
}

impl fmt::Debug for OfficeCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OfficeCommand")
            .field("channel_id", &self.credential.channel_id)
            .field("action", &self.action.kind_name())
            .finish()
    }
}

#[derive(Clone)]
pub struct OfficeClient {
    vault: ChannelVault,
    tokens: TenantTokenCache,
}

impl fmt::Debug for OfficeClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OfficeClient").finish_non_exhaustive()
    }
}

impl OfficeClient {
    pub fn new(vault: ChannelVault, tokens: TenantTokenCache) -> Self {
        Self { vault, tokens }
    }

    pub fn from_delivery(delivery: &FeishuDelivery) -> Self {
        Self {
            vault: delivery.vault().clone(),
            tokens: delivery.tokens().clone(),
        }
    }

    pub async fn execute_command(&self, cmd: &OfficeCommand) -> Result<Value> {
        let creds = FeishuCredentials {
            credential: cmd.credential.clone(),
            api_base: cmd.api_base.clone(),
            user_handle: None,
        };
        self.execute(&creds, &cmd.action).await
    }

    pub async fn execute(&self, creds: &FeishuCredentials, action: &A) -> Result<Value> {
        self.execute_as(creds, action, ActorKind::Bot).await
    }

    pub async fn execute_as(
        &self,
        creds: &FeishuCredentials,
        action: &A,
        actor: ActorKind,
    ) -> Result<Value> {
        let plan = plan::build_plan(creds.base_url(), action)?;
        let cap_scope = if actor == ActorKind::User {
            if action.is_write() {
                CapabilityScope::UserWrite
            } else {
                CapabilityScope::UserRead
            }
        } else {
            CapabilityScope::Delivery
        };
        let (token, app_secret) = resolve_actor_token(
            &self.vault,
            &self.tokens,
            creds,
            actor,
            cap_scope,
            creds.user_handle.as_ref(),
            Some(action.scope()),
        )
        .await?;
        let secrets = [token.as_str(), app_secret.as_str()];
        let http = self.tokens.http();
        let mut data = match plan {
            plan::Plan::Json(m, url, q, body) => {
                http::send_json(http, m, &url, &token, &q, body, &secrets).await?
            }
            plan::Plan::Download(url) => http::download_file(http, &url, &token, &secrets).await?,
            plan::Plan::Upload(spec) => http::upload_file(http, &spec, &token, &secrets).await?,
        };
        if matches!(action, A::WikiGetNode { .. }) {
            attach_wiki_dereference(&mut data);
        }
        Ok(data)
    }
}

fn attach_wiki_dereference(data: &mut Value) {
    let Some((obj_type, obj_token)) = extract_wiki_target(data) else {
        return;
    };
    if let Some(map) = data.as_object_mut() {
        map.insert(
            "dereferenced".into(),
            json!({"obj_type": obj_type, "obj_token": obj_token}),
        );
    }
}

pub(crate) async fn resolve_actor_token(
    vault: &ChannelVault,
    tokens: &TenantTokenCache,
    creds: &FeishuCredentials,
    actor: ActorKind,
    cap_scope: CapabilityScope,
    user_handle: Option<&CredentialHandle>,
    required_api_scope: Option<&str>,
) -> Result<(Zeroizing<String>, Zeroizing<String>)> {
    if actor == ActorKind::User {
        let handle = user_handle.ok_or_else(|| {
            ChannelError::CapabilityDenied("user credential handle not provisioned".into())
        })?;
        let token = resolve_user_token(vault, handle, cap_scope, required_api_scope)?;
        return Ok((token, Zeroizing::new(String::new())));
    }
    let secret = vault.resolve_bot(HostRole::Delivery, &creds.credential, cap_scope)?;
    let app_secret = Zeroizing::new(secret.app_secret.clone());
    let cid = creds.credential.channel_id;
    let ver = creds.credential.generation;
    let token = tokens
        .get_or_refresh(cid, ver, creds.base_url(), &secret)
        .await?;
    Ok((token, app_secret))
}

pub fn resolve_user_token(
    vault: &ChannelVault,
    handle: &CredentialHandle,
    cap_scope: CapabilityScope,
    required_api_scope: Option<&str>,
) -> Result<Zeroizing<String>> {
    let secret = vault.resolve_user(HostRole::Delivery, handle, cap_scope)?;
    if secret.status != UserGrantStatus::Active {
        return Err(ChannelError::CapabilityDenied(
            "user grant is not active".into(),
        ));
    }
    if secret
        .expires_at
        .is_some_and(|exp| exp <= OffsetDateTime::now_utc())
    {
        return Err(ChannelError::CapabilityDenied("user token expired".into()));
    }
    if let Some(req_scope) = required_api_scope {
        if !secret.scopes.iter().any(|s| s == req_scope) {
            return Err(ChannelError::CapabilityDenied(format!(
                "missing required user scope {req_scope}"
            )));
        }
    }
    Ok(Zeroizing::new(secret.access_token.clone()))
}
