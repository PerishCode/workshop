use crate::{Api, Failure};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use ring::{
    aead,
    rand::{SecureRandom, SystemRandom},
};
use std::path::Path;
use workshop_channel::{
    BotSecret, ChannelVault, FeishuOAuthClient, KeyProvider, MachineKeyProvider, build_http_client,
};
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

pub(crate) fn issue_user_handle(
    dir: &Path,
    id: ChannelId,
    scope: CapabilityScope,
) -> Api<Option<CredentialHandle>> {
    let vault = ChannelVault::from_state_dir(dir);
    let slot = ActorKind::User.default_slot();
    let Some(state) = vault.user_state(id, slot).map_err(fail)? else {
        return Ok(None);
    };
    if state.status != workshop_core::UserGrantStatus::Active {
        return Ok(None);
    }
    let handle = vault
        .issue_handle(id, ActorKind::User, slot, scope, DEFAULT_HANDLE_TTL_SECS)
        .map_err(fail)?;
    Ok(Some(handle))
}

fn bot_secret(value: &serde_json::Value) -> Option<BotSecret> {
    Some(BotSecret {
        app_id: value.get("app_id")?.as_str()?.into(),
        app_secret: value.get("app_secret")?.as_str()?.into(),
        encrypt_key: None,
        verification_token: None,
    })
}

pub(crate) async fn delivery_credential(
    app: &crate::App,
    channel: &workshop_core::Channel,
    actor: ActorKind,
    scope: CapabilityScope,
) -> Api<CredentialHandle> {
    if actor == ActorKind::User
        && let Some(handle) = issue_user_handle(&app.config.dir, channel.id, scope)?
    {
        return Ok(handle);
    }
    let db = app.db.lock().await;
    let denied = || {
        Failure(
            axum::http::StatusCode::FORBIDDEN,
            "channel credentials required".into(),
        )
    };
    let (ct, nonce, _) = db.get_channel_secret(channel.id)?.ok_or_else(denied)?;
    let value = open(&app.config.dir, channel.id, &ct, &nonce)?;
    let bot = bot_secret(&value).ok_or_else(denied)?;
    drop(db);
    ensure_delivery_handle(&app.config.dir, channel.id, &bot)
}

pub(crate) fn delete_channel(dir: &Path, id: ChannelId) {
    let _ = ChannelVault::from_state_dir(dir).delete_channel(id);
}

pub(crate) fn feishu_api_base() -> Option<String> {
    std::env::var("WORKSHOP_FEISHU_API_BASE")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub(crate) fn feishu_oauth(dir: &Path) -> Api<FeishuOAuthClient> {
    let http = build_http_client().map_err(fail)?;
    Ok(FeishuOAuthClient::new(
        ChannelVault::from_state_dir(dir),
        http,
        feishu_api_base(),
    ))
}

pub(crate) async fn ensure_bot_slot(app: &crate::App, id: ChannelId) -> Api<()> {
    let vault = ChannelVault::from_state_dir(&app.config.dir);
    let slot = ActorKind::Bot.default_slot();
    if vault
        .actor_slot_info(id, ActorKind::Bot, slot)
        .map_err(fail)?
        .is_some()
    {
        return Ok(());
    }
    let db = app.db.lock().await;
    db.get_channel(id)?
        .ok_or(axum::http::StatusCode::NOT_FOUND)?;
    let (ct, nonce, _) = db.get_channel_secret(id)?.ok_or(Failure(
        axum::http::StatusCode::BAD_REQUEST,
        "bot credentials required before user oauth login".into(),
    ))?;
    drop(db);
    let value = open(&app.config.dir, id, &ct, &nonce)?;
    let app_id = value
        .get("app_id")
        .and_then(serde_json::Value::as_str)
        .ok_or(Failure(
            axum::http::StatusCode::BAD_REQUEST,
            "bot app_id missing".into(),
        ))?;
    let app_secret = value
        .get("app_secret")
        .and_then(serde_json::Value::as_str)
        .ok_or(Failure(
            axum::http::StatusCode::BAD_REQUEST,
            "bot app_secret missing".into(),
        ))?;
    let bot = BotSecret {
        app_id: app_id.into(),
        app_secret: app_secret.into(),
        encrypt_key: value
            .get("encrypt_key")
            .and_then(serde_json::Value::as_str)
            .map(String::from),
        verification_token: value
            .get("verification_token")
            .and_then(serde_json::Value::as_str)
            .map(String::from),
    };
    vault.put_bot(id, slot, &bot).map_err(fail)?;
    Ok(())
}
