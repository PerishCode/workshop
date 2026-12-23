use super::{
    BotSecret, KeyProvider, MachineKeyProvider, PrivateFile, UserSecret,
    permit::{CAP_DOMAIN, parse_cap_token, random_hex, sign_cap, verify_cap_mac},
    secret::{mask_hint, validate_slot},
};
use crate::{ChannelError, Result};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use ring::{
    aead, hmac,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use time::OffsetDateTime;
use workshop_core::{
    ActorKind, ActorSlot, CapabilityScope, ChannelId, CredentialHandle, HostRole, UserGrantStatus,
    UserTokenState,
};
use zeroize::Zeroizing;

const NONCE_LEN: usize = 12;
const ENC_DOMAIN: &[u8] = b"workshop-channel-vault-v1";

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct SealedEnvelope {
    pub(super) channel_id: ChannelId,
    pub(super) actor: ActorKind,
    pub(super) actor_slot: String,
    pub(super) generation: u64,
    #[serde(default)]
    pub(super) scopes: Vec<String>,
    #[serde(default)]
    pub(super) hint: Option<String>,
    #[serde(default)]
    pub(super) user_status: Option<UserGrantStatus>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub(super) expires_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub(super) refresh_expires_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub(super) expected_open_id: Option<String>,
    #[serde(default)]
    pub(super) bound_open_id: Option<String>,
    #[serde(default)]
    pub(super) token_stamp: Option<String>,
    #[serde(default)]
    pub(super) has_retained_return: bool,
    #[serde(default)]
    pub(super) last_error: Option<String>,
    pub(super) ciphertext: String,
    pub(super) nonce: String,
    #[serde(with = "time::serde::rfc3339")]
    pub(super) updated_at: OffsetDateTime,
}

#[derive(Clone)]
pub struct ChannelVault {
    root: PathBuf,
    keys: Arc<dyn KeyProvider>,
}

impl ChannelVault {
    pub fn from_state_dir(state_dir: &Path) -> Self {
        Self {
            root: state_dir.join("secrets").join("channel-vault"),
            keys: Arc::new(MachineKeyProvider::from_state_dir(state_dir)),
        }
    }

    pub fn with_provider(root: impl Into<PathBuf>, keys: Arc<dyn KeyProvider>) -> Self {
        Self {
            root: root.into(),
            keys,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn key_provider(&self) -> &Arc<dyn KeyProvider> {
        &self.keys
    }

    pub fn put_bot(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
        secret: &BotSecret,
    ) -> Result<ActorSlot> {
        let slot = validate_slot(actor_slot)?;
        let prev = self.read_envelope(channel_id, ActorKind::Bot, slot)?;
        let generation = prev.map_or(1, |e| e.generation + 1);
        let now = OffsetDateTime::now_utc();
        let plain = Zeroizing::new(serde_json::to_vec(secret)?);
        let (ciphertext, nonce) =
            self.seal(channel_id, ActorKind::Bot, slot, generation, &plain)?;
        let hint = Some(mask_hint(&secret.app_secret));
        let envelope = SealedEnvelope {
            channel_id,
            actor: ActorKind::Bot,
            actor_slot: slot.into(),
            generation,
            scopes: vec!["ingress".into(), "delivery".into()],
            hint: hint.clone(),
            user_status: None,
            expires_at: None,
            refresh_expires_at: None,
            expected_open_id: None,
            bound_open_id: None,
            token_stamp: None,
            has_retained_return: false,
            last_error: None,
            ciphertext,
            nonce,
            updated_at: now,
        };
        self.write_envelope(&envelope)?;
        Ok(ActorSlot {
            channel_id,
            actor: ActorKind::Bot,
            actor_slot: slot.into(),
            generation,
            scopes: envelope.scopes,
            has_credentials: true,
            credential_hint: hint,
            updated_at: now,
        })
    }

    pub fn put_user(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
        secret: &UserSecret,
    ) -> Result<UserTokenState> {
        let slot = validate_slot(actor_slot)?;
        if secret.status == UserGrantStatus::Active {
            super::oauth::verify_open_id(
                secret.expected_open_id.as_deref(),
                secret.bound_open_id.as_deref(),
            )?;
        }
        let stamp = if secret.access_token.is_empty() {
            secret.token_stamp.clone()
        } else if let Some(ref existing) = secret.token_stamp {
            super::oauth::verify_token_stamp(&secret.access_token, existing)?;
            Some(existing.clone())
        } else {
            Some(super::oauth::token_stamp(&secret.access_token))
        };
        let mut stored = secret.clone();
        stored.token_stamp = stamp.clone();
        let prev = self.read_envelope(channel_id, ActorKind::User, slot)?;
        let generation = prev.map_or(1, |e| e.generation + 1);
        let now = OffsetDateTime::now_utc();
        let plain = Zeroizing::new(serde_json::to_vec(&stored)?);
        let (ciphertext, nonce) =
            self.seal(channel_id, ActorKind::User, slot, generation, &plain)?;
        let envelope = SealedEnvelope {
            channel_id,
            actor: ActorKind::User,
            actor_slot: slot.into(),
            generation,
            scopes: stored.scopes.clone(),
            hint: (!stored.access_token.is_empty()).then(|| mask_hint(&stored.access_token)),
            user_status: Some(stored.status),
            expires_at: stored.expires_at,
            refresh_expires_at: stored.refresh_expires_at,
            expected_open_id: stored.expected_open_id.clone(),
            bound_open_id: stored.bound_open_id.clone(),
            token_stamp: stamp,
            has_retained_return: stored.retained_return.is_some(),
            last_error: stored.last_error.clone(),
            ciphertext,
            nonce,
            updated_at: now,
        };
        self.write_envelope(&envelope)?;
        Ok(super::oauth::user_state_from_env(&envelope))
    }

    pub fn actor_slot_info(
        &self,
        channel_id: ChannelId,
        actor: ActorKind,
        actor_slot: &str,
    ) -> Result<Option<ActorSlot>> {
        let slot = validate_slot(actor_slot)?;
        let Some(env) = self.read_envelope(channel_id, actor, slot)? else {
            return Ok(None);
        };
        Ok(Some(ActorSlot {
            channel_id: env.channel_id,
            actor: env.actor,
            actor_slot: env.actor_slot,
            generation: env.generation,
            scopes: env.scopes,
            has_credentials: true,
            credential_hint: env.hint,
            updated_at: env.updated_at,
        }))
    }

    pub fn user_state(
        &self,
        channel_id: ChannelId,
        actor_slot: &str,
    ) -> Result<Option<UserTokenState>> {
        let slot = validate_slot(actor_slot)?;
        let Some(env) = self.read_envelope(channel_id, ActorKind::User, slot)? else {
            return Ok(None);
        };
        Ok(Some(super::oauth::user_state_from_env(&env)))
    }

    pub fn delete_actor(
        &self,
        channel_id: ChannelId,
        actor: ActorKind,
        actor_slot: &str,
    ) -> Result<()> {
        let slot = validate_slot(actor_slot)?;
        PrivateFile::new(self.envelope_path(channel_id, actor, slot)).remove()
    }

    pub fn delete_channel(&self, channel_id: ChannelId) -> Result<()> {
        let dir = self.root.join(channel_id.to_string());
        if dir.exists() {
            std::fs::remove_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn issue_handle(
        &self,
        channel_id: ChannelId,
        actor: ActorKind,
        actor_slot: &str,
        scope: CapabilityScope,
        ttl_secs: u64,
    ) -> Result<CredentialHandle> {
        if !scope.allows_actor(actor) {
            return Err(ChannelError::CapabilityDenied(format!(
                "scope {} is incompatible with actor {}",
                scope.as_str(),
                actor.as_str()
            )));
        }
        let slot = validate_slot(actor_slot)?;
        let env = self
            .read_envelope(channel_id, actor, slot)?
            .ok_or_else(|| {
                ChannelError::CapabilityDenied("credential slot not provisioned".into())
            })?;
        let nonce = random_hex(16)?;
        let expires_at = OffsetDateTime::now_utc().unix_timestamp() + ttl_secs.max(1) as i64;
        let cap_key = self.derive_hmac_key(CAP_DOMAIN)?;
        let mac = sign_cap(
            &cap_key,
            channel_id,
            actor,
            slot,
            env.generation,
            scope,
            &nonce,
            expires_at,
        );
        Ok(CredentialHandle {
            channel_id,
            actor,
            actor_slot: slot.into(),
            generation: env.generation,
            cap_token: format!("{}.{}.{}", scope.as_str(), expires_at, mac),
            nonce,
        })
    }

    pub fn verify_handle(
        &self,
        role: HostRole,
        handle: &CredentialHandle,
        required_scope: CapabilityScope,
    ) -> Result<()> {
        if !role.allows(handle.actor, required_scope) {
            return Err(ChannelError::CapabilityDenied(format!(
                "host role {} forbids actor {} with scope {}",
                role.as_str(),
                handle.actor.as_str(),
                required_scope.as_str()
            )));
        }
        let slot = validate_slot(&handle.actor_slot)?;
        let (token_scope, expires_at, mac_hex) = parse_cap_token(&handle.cap_token)?;
        if token_scope != required_scope {
            return Err(ChannelError::CapabilityDenied(
                "capability scope mismatch".into(),
            ));
        }
        if OffsetDateTime::now_utc().unix_timestamp() > expires_at {
            return Err(ChannelError::CapabilityDenied(
                "capability token expired".into(),
            ));
        }
        let cap_key = self.derive_hmac_key(CAP_DOMAIN)?;
        verify_cap_mac(
            &cap_key,
            handle.channel_id,
            handle.actor,
            slot,
            handle.generation,
            token_scope,
            &handle.nonce,
            expires_at,
            mac_hex,
        )?;
        let env = self
            .read_envelope(handle.channel_id, handle.actor, slot)?
            .ok_or_else(|| ChannelError::CapabilityDenied("credential slot missing".into()))?;
        if env.generation != handle.generation {
            return Err(ChannelError::CapabilityDenied(
                "stale credential generation".into(),
            ));
        }
        Ok(())
    }

    pub fn resolve_bot(
        &self,
        role: HostRole,
        handle: &CredentialHandle,
        required_scope: CapabilityScope,
    ) -> Result<BotSecret> {
        if handle.actor != ActorKind::Bot {
            return Err(ChannelError::CapabilityDenied("bot actor required".into()));
        }
        self.verify_handle(role, handle, required_scope)?;
        let env = self
            .read_envelope(handle.channel_id, ActorKind::Bot, &handle.actor_slot)?
            .ok_or_else(|| ChannelError::CapabilityDenied("bot slot missing".into()))?;
        let plain = self.open(&env)?;
        Ok(serde_json::from_slice(&plain)?)
    }

    pub fn resolve_user(
        &self,
        role: HostRole,
        handle: &CredentialHandle,
        required_scope: CapabilityScope,
    ) -> Result<UserSecret> {
        if role == HostRole::Ingress {
            return Err(ChannelError::CapabilityDenied(
                "ingress host is statically forbidden from resolving user tokens".into(),
            ));
        }
        if handle.actor != ActorKind::User {
            return Err(ChannelError::CapabilityDenied("user actor required".into()));
        }
        self.verify_handle(role, handle, required_scope)?;
        let env = self
            .read_envelope(handle.channel_id, ActorKind::User, &handle.actor_slot)?
            .ok_or_else(|| ChannelError::CapabilityDenied("user slot missing".into()))?;
        let plain = self.open(&env)?;
        Ok(serde_json::from_slice(&plain)?)
    }

    fn envelope_path(&self, id: ChannelId, actor: ActorKind, slot: &str) -> PathBuf {
        self.root
            .join(id.to_string())
            .join(actor.as_str())
            .join(format!("{slot}.seal"))
    }

    pub(super) fn read_envelope(
        &self,
        id: ChannelId,
        actor: ActorKind,
        slot: &str,
    ) -> Result<Option<SealedEnvelope>> {
        let path = self.envelope_path(id, actor, slot);
        if !path.exists() {
            return Ok(None);
        }
        let raw = PrivateFile::new(path).read()?;
        Ok(Some(serde_json::from_slice(&raw)?))
    }

    fn write_envelope(&self, env: &SealedEnvelope) -> Result<()> {
        let path = self.envelope_path(env.channel_id, env.actor, &env.actor_slot);
        let bytes = serde_json::to_vec(env)?;
        PrivateFile::new(path).write_atomic(&bytes)
    }

    fn derive_aead_key(&self) -> Result<aead::LessSafeKey> {
        let master = self.keys.load_or_create()?;
        let tag = hmac::sign(
            &hmac::Key::new(hmac::HMAC_SHA256, master.as_slice()),
            ENC_DOMAIN,
        );
        let derived = Zeroizing::new(tag.as_ref().to_vec());
        let unbound = aead::UnboundKey::new(&aead::AES_256_GCM, &derived)
            .map_err(|_| ChannelError::Crypto("invalid derived aead key".into()))?;
        Ok(aead::LessSafeKey::new(unbound))
    }

    fn derive_hmac_key(&self, domain: &[u8]) -> Result<hmac::Key> {
        let master = self.keys.load_or_create()?;
        let tag = hmac::sign(
            &hmac::Key::new(hmac::HMAC_SHA256, master.as_slice()),
            domain,
        );
        Ok(hmac::Key::new(hmac::HMAC_SHA256, tag.as_ref()))
    }

    pub(super) fn seal(
        &self,
        id: ChannelId,
        actor: ActorKind,
        slot: &str,
        generation: u64,
        plain: &[u8],
    ) -> Result<(String, String)> {
        let key = self.derive_aead_key()?;
        let mut nonce = [0u8; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| ChannelError::Crypto("nonce generation failed".into()))?;
        let mut buf = Zeroizing::new(plain.to_vec());
        let aad = envelope_aad(id, actor, slot, generation);
        key.seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::from(aad.as_bytes()),
            &mut *buf,
        )
        .map_err(|_| ChannelError::Crypto("seal failed".into()))?;
        Ok((B64.encode(buf.as_slice()), B64.encode(nonce)))
    }

    pub(super) fn open(&self, env: &SealedEnvelope) -> Result<Zeroizing<Vec<u8>>> {
        let key = self.derive_aead_key()?;
        let mut buf = Zeroizing::new(
            B64.decode(&env.ciphertext)
                .map_err(|_| ChannelError::Crypto("bad ciphertext".into()))?,
        );
        let nonce_raw: [u8; NONCE_LEN] = B64
            .decode(&env.nonce)
            .map_err(|_| ChannelError::Crypto("bad nonce".into()))?
            .try_into()
            .map_err(|_| ChannelError::Crypto("bad nonce length".into()))?;
        let aad = envelope_aad(env.channel_id, env.actor, &env.actor_slot, env.generation);
        let plain = key
            .open_in_place(
                aead::Nonce::assume_unique_for_key(nonce_raw),
                aead::Aad::from(aad.as_bytes()),
                &mut *buf,
            )
            .map_err(|_| ChannelError::Crypto("decrypt failed".into()))?;
        Ok(Zeroizing::new(plain.to_vec()))
    }
}

fn envelope_aad(id: ChannelId, actor: ActorKind, slot: &str, generation: u64) -> String {
    format!("v1|{id}|{}|{slot}|{generation}", actor.as_str())
}
