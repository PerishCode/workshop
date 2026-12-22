use super::PrivateFile;
use crate::{ChannelError, Result};
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    path::{Path, PathBuf},
    sync::RwLock,
};
use zeroize::Zeroizing;

pub const MASTER_KEY_LEN: usize = 32;

pub trait KeyProvider: Send + Sync {
    fn load_or_create(&self) -> Result<Zeroizing<[u8; MASTER_KEY_LEN]>>;
    fn rotate(&self) -> Result<Zeroizing<[u8; MASTER_KEY_LEN]>>;
}

pub struct MachineKeyProvider {
    path: PathBuf,
}

impl MachineKeyProvider {
    pub fn from_state_dir(state_dir: &Path) -> Self {
        Self {
            path: state_dir.join("secrets").join("channel.key"),
        }
    }

    pub fn at_path(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn generate_key() -> Result<Zeroizing<[u8; MASTER_KEY_LEN]>> {
    let mut bytes = Zeroizing::new([0u8; MASTER_KEY_LEN]);
    SystemRandom::new()
        .fill(bytes.as_mut())
        .map_err(|_| ChannelError::Crypto("random key generation failed".into()))?;
    Ok(bytes)
}

fn decode_key(raw: &[u8]) -> Result<Zeroizing<[u8; MASTER_KEY_LEN]>> {
    let fixed: [u8; MASTER_KEY_LEN] = raw
        .try_into()
        .map_err(|_| ChannelError::Crypto("invalid master key length".into()))?;
    Ok(Zeroizing::new(fixed))
}

impl KeyProvider for MachineKeyProvider {
    fn load_or_create(&self) -> Result<Zeroizing<[u8; MASTER_KEY_LEN]>> {
        let file = PrivateFile::new(&self.path);
        if !self.path.exists() {
            let fresh = generate_key()?;
            let _ = file.create_if_absent(fresh.as_slice())?;
        }
        let raw = file.read()?;
        decode_key(&raw)
    }

    fn rotate(&self) -> Result<Zeroizing<[u8; MASTER_KEY_LEN]>> {
        let fresh = generate_key()?;
        let file = PrivateFile::new(&self.path);
        file.write_atomic(fresh.as_slice())?;
        Ok(fresh)
    }
}

pub struct MemoryKeyProvider {
    key: RwLock<Zeroizing<[u8; MASTER_KEY_LEN]>>,
}

impl MemoryKeyProvider {
    pub fn new(bytes: [u8; MASTER_KEY_LEN]) -> Self {
        Self {
            key: RwLock::new(Zeroizing::new(bytes)),
        }
    }

    pub fn random() -> Result<Self> {
        Ok(Self {
            key: RwLock::new(generate_key()?),
        })
    }
}

impl KeyProvider for MemoryKeyProvider {
    fn load_or_create(&self) -> Result<Zeroizing<[u8; MASTER_KEY_LEN]>> {
        let guard = self
            .key
            .read()
            .map_err(|_| ChannelError::Crypto("key lock poisoned".into()))?;
        Ok(Zeroizing::new(**guard))
    }

    fn rotate(&self) -> Result<Zeroizing<[u8; MASTER_KEY_LEN]>> {
        let fresh = generate_key()?;
        let mut guard = self
            .key
            .write()
            .map_err(|_| ChannelError::Crypto("key lock poisoned".into()))?;
        *guard = Zeroizing::new(*fresh);
        Ok(fresh)
    }
}
