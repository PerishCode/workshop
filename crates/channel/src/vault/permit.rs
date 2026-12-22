use crate::{ChannelError, Result};
use ring::{
    hmac,
    rand::{SecureRandom, SystemRandom},
};
use workshop_core::{ActorKind, CapabilityScope, ChannelId};

pub(super) const CAP_DOMAIN: &[u8] = b"workshop-channel-cap-v1";

pub(super) fn cap_message(
    id: ChannelId,
    actor: ActorKind,
    slot: &str,
    generation: u64,
    scope: CapabilityScope,
    nonce: &str,
    expires_at: i64,
) -> String {
    format!(
        "v1|{id}|{}|{slot}|{generation}|{}|{nonce}|{expires_at}",
        actor.as_str(),
        scope.as_str()
    )
}

pub(super) fn parse_cap_token(token: &str) -> Result<(CapabilityScope, i64, &str)> {
    let mut parts = token.split('.');
    let scope_raw = parts
        .next()
        .ok_or_else(|| ChannelError::CapabilityDenied("missing capability scope".into()))?;
    let exp_raw = parts
        .next()
        .ok_or_else(|| ChannelError::CapabilityDenied("missing capability expiry".into()))?;
    let mac = parts
        .next()
        .ok_or_else(|| ChannelError::CapabilityDenied("missing capability mac".into()))?;
    if parts.next().is_some() {
        return Err(ChannelError::CapabilityDenied(
            "malformed capability token".into(),
        ));
    }
    let scope = CapabilityScope::parse(scope_raw)
        .ok_or_else(|| ChannelError::CapabilityDenied("unknown capability scope".into()))?;
    let expires_at = exp_raw
        .parse::<i64>()
        .map_err(|_| ChannelError::CapabilityDenied("invalid capability expiry".into()))?;
    Ok((scope, expires_at, mac))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sign_cap(
    cap_key: &hmac::Key,
    channel_id: ChannelId,
    actor: ActorKind,
    slot: &str,
    generation: u64,
    scope: CapabilityScope,
    nonce: &str,
    expires_at: i64,
) -> String {
    let msg = cap_message(
        channel_id, actor, slot, generation, scope, nonce, expires_at,
    );
    let tag = hmac::sign(cap_key, msg.as_bytes());
    hex::encode(tag.as_ref())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn verify_cap_mac(
    cap_key: &hmac::Key,
    channel_id: ChannelId,
    actor: ActorKind,
    slot: &str,
    generation: u64,
    scope: CapabilityScope,
    nonce: &str,
    expires_at: i64,
    mac_hex: &str,
) -> Result<()> {
    let expected = cap_message(
        channel_id, actor, slot, generation, scope, nonce, expires_at,
    );
    let mac_bytes = hex::decode(mac_hex)
        .map_err(|_| ChannelError::CapabilityDenied("malformed capability mac".into()))?;
    hmac::verify(cap_key, expected.as_bytes(), &mac_bytes)
        .map_err(|_| ChannelError::CapabilityDenied("invalid capability signature".into()))
}

pub(crate) fn random_hex(len: usize) -> Result<String> {
    let mut buf = vec![0u8; len];
    SystemRandom::new()
        .fill(&mut buf)
        .map_err(|_| ChannelError::Crypto("random bytes failed".into()))?;
    Ok(hex::encode(buf))
}
