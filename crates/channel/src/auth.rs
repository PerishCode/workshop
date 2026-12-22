use crate::{
    CHANNEL_PROTOCOL_VERSION, ChannelError, Result,
    vault::{KeyProvider, MachineKeyProvider, random_hex},
};
use ring::hmac;
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc};
use tokio::net::UnixStream;
use workshop_core::HostRole;

const IPC_DOMAIN: &[u8] = b"workshop-channel-ipc-v2";

pub(crate) fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HandshakeChallenge {
    pub role: HostRole,
    pub protocol_version: u32,
    pub generation: u64,
    pub nonce: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HandshakeProof {
    pub generation: u64,
    pub nonce: String,
    pub client_nonce: String,
    pub mac: String,
}

#[derive(Clone)]
pub struct SessionAuth {
    keys: Arc<dyn KeyProvider>,
}

impl SessionAuth {
    pub fn from_state_dir(state_dir: &Path) -> Self {
        Self {
            keys: Arc::new(MachineKeyProvider::from_state_dir(state_dir)),
        }
    }

    pub fn with_provider(keys: Arc<dyn KeyProvider>) -> Self {
        Self { keys }
    }

    pub fn issue_challenge(&self, role: HostRole, generation: u64) -> Result<HandshakeChallenge> {
        Ok(HandshakeChallenge {
            role,
            protocol_version: CHANNEL_PROTOCOL_VERSION,
            generation,
            nonce: random_hex(16)?,
        })
    }

    pub fn prove(&self, challenge: &HandshakeChallenge) -> Result<HandshakeProof> {
        let client_nonce = random_hex(16)?;
        let mac = self.compute_mac(challenge, &client_nonce)?;
        Ok(HandshakeProof {
            generation: challenge.generation,
            nonce: challenge.nonce.clone(),
            client_nonce,
            mac,
        })
    }

    pub fn verify(&self, challenge: &HandshakeChallenge, proof: &HandshakeProof) -> Result<()> {
        if proof.generation != challenge.generation {
            return Err(ChannelError::Auth("handshake generation mismatch".into()));
        }
        if !constant_eq(proof.nonce.as_bytes(), challenge.nonce.as_bytes()) {
            return Err(ChannelError::Auth("handshake nonce mismatch".into()));
        }
        if proof.client_nonce.len() < 16 {
            return Err(ChannelError::Auth("client nonce too short".into()));
        }
        let mac_bytes = hex::decode(&proof.mac)
            .map_err(|_| ChannelError::Auth("malformed handshake mac".into()))?;
        let key = self.ipc_key()?;
        let msg = handshake_message(challenge, &proof.client_nonce);
        hmac::verify(&key, msg.as_bytes(), &mac_bytes)
            .map_err(|_| ChannelError::Auth("invalid handshake mac".into()))
    }

    fn compute_mac(&self, challenge: &HandshakeChallenge, client_nonce: &str) -> Result<String> {
        let key = self.ipc_key()?;
        let msg = handshake_message(challenge, client_nonce);
        let tag = hmac::sign(&key, msg.as_bytes());
        Ok(hex::encode(tag.as_ref()))
    }

    fn ipc_key(&self) -> Result<hmac::Key> {
        let master = self.keys.load_or_create()?;
        let derived = hmac::sign(
            &hmac::Key::new(hmac::HMAC_SHA256, master.as_slice()),
            IPC_DOMAIN,
        );
        Ok(hmac::Key::new(hmac::HMAC_SHA256, derived.as_ref()))
    }
}

fn handshake_message(challenge: &HandshakeChallenge, client_nonce: &str) -> String {
    format!(
        "v2|{}|{}|{}|{}|{}",
        challenge.role.as_str(),
        challenge.protocol_version,
        challenge.generation,
        challenge.nonce,
        client_nonce
    )
}

pub fn verify_peer_uid(stream: &UnixStream, expected_uid: u32) -> Result<u32> {
    #[cfg(unix)]
    {
        let cred = stream.peer_cred()?;
        if cred.uid() != expected_uid {
            return Err(ChannelError::Auth(format!(
                "peer uid {} does not match expected {}",
                cred.uid(),
                expected_uid
            )));
        }
        Ok(cred.uid())
    }
    #[cfg(not(unix))]
    {
        let _ = (stream, expected_uid);
        Ok(0)
    }
}

pub fn owner_uid(path: &Path) -> Result<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(std::fs::metadata(path)?.uid())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(0)
    }
}
