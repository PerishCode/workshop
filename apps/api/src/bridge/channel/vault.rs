use crate::{Api, Failure};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use ring::{
    aead,
    rand::{SecureRandom, SystemRandom},
};
use std::path::Path;
use workshop_channel::{BotSecret, ChannelVault, KeyProvider, MachineKeyProvider};
use workshop_core::{ActorKind, CapabilityScope, ChannelId, CredentialHandle};

const DEFAULT_HANDLE_TTL_SECS: u64 = 86_400;

fn fail<E>(_: E) -> Failure {
    Failure(
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        "channel vault failure".into(),
    )
}

fn key(dir: &Path) -> Api<aead::LessSafeKey> {
    let raw = MachineKeyProvider::from_state_dir(dir)
        .load_or_create()
        .map_err(fail)?;
    Ok(aead::LessSafeKey::new(
        aead::UnboundKey::new(&aead::AES_256_GCM, raw.as_slice()).map_err(fail)?,
    ))
}

pub(crate) fn seal(dir: &Path, id: ChannelId, value: &serde_json::Value) -> Api<(String, String)> {
    let k = key(dir)?;
    let mut n = [0; 12];
    SystemRandom::new().fill(&mut n).map_err(fail)?;
    let mut b = serde_json::to_vec(value).map_err(fail)?;
    k.seal_in_place_append_tag(
        aead::Nonce::assume_unique_for_key(n),
        aead::Aad::from(id.to_string().into_bytes()),
        &mut b,
    )
    .map_err(fail)?;
    Ok((B64.encode(b), B64.encode(n)))
}

pub(crate) fn open(
    dir: &Path,
    id: ChannelId,
    ciphertext: &str,
    nonce: &str,
) -> Api<serde_json::Value> {
    let k = key(dir)?;
    let mut b = B64.decode(ciphertext).map_err(fail)?;
    let n: [u8; 12] = B64
        .decode(nonce)
        .map_err(fail)?
        .try_into()
        .map_err(|_| fail(()))?;
    let plain = k
        .open_in_place(
            aead::Nonce::assume_unique_for_key(n),
            aead::Aad::from(id.to_string().into_bytes()),
            &mut b,
        )
        .map_err(fail)?;
    serde_json::from_slice(plain).map_err(fail)
}

pub(crate) fn put_bot_and_issue_ingress(
    dir: &Path,
    id: ChannelId,
    secret: &BotSecret,
) -> Api<CredentialHandle> {
    let vault = ChannelVault::from_state_dir(dir);
    let slot = ActorKind::Bot.default_slot();
    vault.put_bot(id, slot, secret).map_err(fail)?;
    vault
        .issue_handle(
            id,
            ActorKind::Bot,
            slot,
            CapabilityScope::Ingress,
            DEFAULT_HANDLE_TTL_SECS,
        )
        .map_err(fail)
}

fn ensure_handle(
    dir: &Path,
    id: ChannelId,
    fallback: &BotSecret,
    scope: CapabilityScope,
) -> Api<CredentialHandle> {
    let vault = ChannelVault::from_state_dir(dir);
    let slot = ActorKind::Bot.default_slot();
    if vault
        .actor_slot_info(id, ActorKind::Bot, slot)
        .map_err(fail)?
        .is_none()
    {
        vault.put_bot(id, slot, fallback).map_err(fail)?;
    }
    vault
        .issue_handle(id, ActorKind::Bot, slot, scope, DEFAULT_HANDLE_TTL_SECS)
        .map_err(fail)
}

pub(crate) fn ensure_ingress_handle(
    dir: &Path,
    id: ChannelId,
    fallback: &BotSecret,
) -> Api<CredentialHandle> {
    ensure_handle(dir, id, fallback, CapabilityScope::Ingress)
}

pub(crate) fn ensure_delivery_handle(
    dir: &Path,
    id: ChannelId,
    fallback: &BotSecret,
) -> Api<CredentialHandle> {
    ensure_handle(dir, id, fallback, CapabilityScope::Delivery)
}

pub(crate) fn issue_delivery_handle(dir: &Path, id: ChannelId) -> Api<Option<CredentialHandle>> {
    let vault = ChannelVault::from_state_dir(dir);
    let slot = ActorKind::Bot.default_slot();
    if vault
        .actor_slot_info(id, ActorKind::Bot, slot)
        .map_err(fail)?
        .is_none()
    {
        return Ok(None);
    }
    let handle = vault
        .issue_handle(
            id,
            ActorKind::Bot,
            slot,
            CapabilityScope::Delivery,
            DEFAULT_HANDLE_TTL_SECS,
        )
        .map_err(fail)?;
    Ok(Some(handle))
}

pub(crate) fn delete_channel(dir: &Path, id: ChannelId) {
    let _ = ChannelVault::from_state_dir(dir).delete_channel(id);
}
