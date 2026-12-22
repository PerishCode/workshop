mod delivery;
mod ingress;

use crate::{
    ChannelError, ChannelHostStatus, ChannelRuntimeSpec, Result,
    auth::{HandshakeProof, SessionAuth, owner_uid, verify_peer_uid},
    delivery::{DeliveryCommand, ImReadCommand, ReconcileAction},
};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    path::{Path, PathBuf},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream, unix::OwnedWriteHalf},
};
use workshop_core::{ChannelId, DeliveryIntent, HostRole};

pub use delivery::{serve_delivery_host, serve_delivery_host_with};
pub use ingress::{serve_host, serve_ingress_host, serve_ingress_host_with};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostRequest {
    Attach { since_seq: u64 },
    Status,
    UpsertChannel(ChannelRuntimeSpec),
    RemoveChannel { channel_id: ChannelId },
    Shutdown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostResponse {
    Attached {
        role: HostRole,
        pid: u32,
        protocol_version: u32,
        generation: u64,
        connected_channels: usize,
        last_seq: u64,
        #[serde(default)]
        exe_path: Option<String>,
        #[serde(default)]
        exe_stamp: Option<String>,
    },
    Status {
        role: HostRole,
        pid: u32,
        protocol_version: u32,
        generation: u64,
        connected_channels: usize,
        last_seq: u64,
        #[serde(default)]
        exe_path: Option<String>,
        #[serde(default)]
        exe_stamp: Option<String>,
    },
    Ok,
    Error {
        message: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DeliveryHostRequest {
    Status,
    Execute {
        command: DeliveryCommand,
    },
    Read {
        command: ImReadCommand,
    },
    InspectIntent {
        idempotency_key: String,
    },
    Reconcile {
        intent_id: String,
        resolution: ReconcileAction,
    },
    Shutdown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DeliveryHostResponse {
    Status { status: ChannelHostStatus },
    Intent { intent: Option<DeliveryIntent> },
    ReadResult { data: serde_json::Value },
    UnknownOutcome { intent_id: String, reason: String },
    Ok,
    Error { message: String },
}

pub(super) struct HostBinding {
    _lock: File,
    pub(super) listener: UnixListener,
    pub(super) socket: PathBuf,
    pid: PathBuf,
    alias: Option<PathBuf>,
    pub(super) inode: u64,
    pub(super) uid: u32,
}

impl Drop for HostBinding {
    fn drop(&mut self) {
        if metadata_inode(&self.socket).ok() == Some(self.inode) {
            let _ = std::fs::remove_file(&self.socket);
        }
        let _ = std::fs::remove_file(&self.pid);
        if let Some(alias) = &self.alias {
            if std::fs::symlink_metadata(alias).is_ok() {
                let _ = std::fs::remove_file(alias);
            }
        }
    }
}

pub(super) async fn authenticate(
    stream: UnixStream,
    expected_uid: u32,
    auth: &SessionAuth,
    role: HostRole,
    generation: u64,
) -> Result<(
    tokio::io::Lines<BufReader<tokio::net::unix::OwnedReadHalf>>,
    OwnedWriteHalf,
)> {
    verify_peer_uid(&stream, expected_uid)?;
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    let challenge = auth.issue_challenge(role, generation)?;
    write_json(&mut write, &challenge).await?;
    let line = lines
        .next_line()
        .await?
        .ok_or_else(|| ChannelError::Auth("missing handshake proof".into()))?;
    let proof: HandshakeProof = serde_json::from_str(&line)
        .map_err(|_| ChannelError::Auth("invalid handshake proof format".into()))?;
    if let Err(err) = auth.verify(&challenge, &proof) {
        let _ = write_json(
            &mut write,
            &HostResponse::Error {
                message: err.to_string(),
            },
        )
        .await;
        return Err(err);
    }
    Ok((lines, write))
}

pub(super) fn bind_host(state_dir: &Path, role: HostRole) -> Result<HostBinding> {
    std::fs::create_dir_all(state_dir)?;
    let prefix = match role {
        HostRole::Ingress => "channel-ingress",
        HostRole::Delivery => "channel-delivery",
    };
    let socket = state_dir.join(role.socket_name());
    let lock_path = state_dir.join(format!("{prefix}.lock"));
    let pid = state_dir.join(format!("{prefix}.pid"));
    let lock = File::options()
        .create(true)
        .read(true)
        .write(true)
        .open(lock_path)?;
    lock.try_lock_exclusive().map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            format!("{prefix} host already running"),
        )
    })?;
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket)?;
    private(&socket)?;
    let alias = create_compat_alias(state_dir, role)?;
    std::fs::write(&pid, format!("{}\n", std::process::id()))?;
    private(&pid)?;
    let inode = metadata_inode(&socket)?;
    let uid = owner_uid(&socket)?;
    Ok(HostBinding {
        _lock: lock,
        listener,
        socket,
        pid,
        alias,
        inode,
        uid,
    })
}

fn create_compat_alias(state_dir: &Path, role: HostRole) -> Result<Option<PathBuf>> {
    if role != HostRole::Ingress {
        return Ok(None);
    }
    let alias = state_dir.join("channel.sock");
    let _ = std::fs::remove_file(&alias);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(role.socket_name(), &alias)?;
    }
    Ok(Some(alias))
}

pub(super) fn socket_replaced(socket: &Path, inode: u64) -> bool {
    !socket.exists() || metadata_inode(socket).unwrap_or(0) != inode
}

pub(super) async fn write_json<T: Serialize>(write: &mut OwnedWriteHalf, value: &T) -> Result<()> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    write.write_all(&bytes).await?;
    write.flush().await?;
    Ok(())
}

fn private(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn metadata_inode(path: &Path) -> Result<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        return Ok(std::fs::metadata(path)?.ino());
    }
    #[cfg(not(unix))]
    {
        Ok(std::fs::metadata(path)?.len())
    }
}
