use crate::{
    ChannelError, ChannelHostStatus, ChannelRuntimeSpec, HostEnvelope, Result,
    auth::{HandshakeChallenge, SessionAuth},
    delivery::{DeliveryCommand, ImReadCommand, ReconcileAction},
    host::{DeliveryHostRequest, DeliveryHostResponse, HostRequest, HostResponse},
};
use serde::Serialize;
use std::{io, path::Path, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{UnixStream, unix::OwnedWriteHalf},
    sync::{Mutex, mpsc},
    time::timeout,
};
use workshop_core::{ChannelId, DeliveryIntent, HostRole};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(2);

fn timed_out(context: &str) -> ChannelError {
    ChannelError::Io(io::Error::new(io::ErrorKind::TimedOut, context))
}

pub struct ChannelClient {
    writer: Arc<Mutex<OwnedWriteHalf>>,
    status: Arc<Mutex<ChannelHostStatus>>,
}

impl ChannelClient {
    pub async fn connect_ingress(
        state_dir: &Path,
        since_seq: u64,
    ) -> Result<(Self, mpsc::UnboundedReceiver<HostEnvelope>)> {
        let socket = state_dir.join(HostRole::Ingress.socket_name());
        Self::connect(state_dir, &socket, since_seq).await
    }

    pub async fn connect(
        state_dir: &Path,
        socket_path: &Path,
        since_seq: u64,
    ) -> Result<(Self, mpsc::UnboundedReceiver<HostEnvelope>)> {
        let auth = SessionAuth::from_state_dir(state_dir);
        Self::connect_with_auth(socket_path, &auth, since_seq).await
    }

    pub async fn connect_with_auth(
        socket_path: &Path,
        auth: &SessionAuth,
        since_seq: u64,
    ) -> Result<(Self, mpsc::UnboundedReceiver<HostEnvelope>)> {
        let (mut lines, mut writer) = handshake(socket_path, auth, HostRole::Ingress).await?;
        timeout(
            HANDSHAKE_TIMEOUT,
            write_json(&mut writer, &HostRequest::Attach { since_seq }),
        )
        .await
        .map_err(|_| timed_out("channel attach write timed out"))??;
        let first = timeout(HANDSHAKE_TIMEOUT, lines.next_line())
            .await
            .map_err(|_| timed_out("channel attach response timed out"))??
            .ok_or_else(|| ChannelError::Protocol("missing attached".into()))?;
        let response: HostResponse = serde_json::from_str(&first)?;
        let status = match response {
            HostResponse::Attached {
                role,
                pid,
                protocol_version,
                generation,
                connected_channels,
                last_seq,
            } => ChannelHostStatus {
                role,
                pid,
                protocol_version,
                generation,
                connected_channels,
                last_seq,
            },
            HostResponse::Error { message } => return Err(ChannelError::Protocol(message)),
            _ => return Err(ChannelError::Protocol("unexpected response".into())),
        };
        let (tx, rx) = mpsc::unbounded_channel();
        let shared_status = Arc::new(Mutex::new(status));
        let reader_status = shared_status.clone();
        tokio::spawn(read_events(lines, reader_status, tx));
        Ok((
            Self {
                writer: Arc::new(Mutex::new(writer)),
                status: shared_status,
            },
            rx,
        ))
    }

    pub async fn status(&self) -> Result<ChannelHostStatus> {
        Ok(self.status.lock().await.clone())
    }

    pub async fn upsert_channel(&self, spec: ChannelRuntimeSpec) -> Result<()> {
        self.command(HostRequest::UpsertChannel(spec)).await
    }

    pub async fn remove_channel(&self, channel_id: ChannelId) -> Result<()> {
        self.command(HostRequest::RemoveChannel { channel_id })
            .await
    }

    pub async fn shutdown(&self) -> Result<()> {
        self.command(HostRequest::Shutdown).await
    }

    pub async fn pid(&self) -> u32 {
        self.status.lock().await.pid
    }

    pub async fn protocol_version(&self) -> u32 {
        self.status.lock().await.protocol_version
    }

    pub async fn last_seq(&self) -> u64 {
        self.status.lock().await.last_seq
    }

    pub async fn connected_channels(&self) -> usize {
        self.status.lock().await.connected_channels
    }

    async fn command(&self, request: HostRequest) -> Result<()> {
        let mut writer = self.writer.lock().await;
        write_json(&mut writer, &request).await
    }
}

pub struct DeliveryClient {
    io: Arc<
        Mutex<(
            tokio::io::Lines<BufReader<tokio::net::unix::OwnedReadHalf>>,
            OwnedWriteHalf,
        )>,
    >,
}

impl DeliveryClient {
    pub async fn connect(state_dir: &Path) -> Result<Self> {
        let socket = state_dir.join(HostRole::Delivery.socket_name());
        let auth = SessionAuth::from_state_dir(state_dir);
        Self::connect_with_auth(&socket, &auth).await
    }

    pub async fn connect_with_auth(socket_path: &Path, auth: &SessionAuth) -> Result<Self> {
        let pair = handshake(socket_path, auth, HostRole::Delivery).await?;
        Ok(Self {
            io: Arc::new(Mutex::new(pair)),
        })
    }

    pub async fn status(&self) -> Result<ChannelHostStatus> {
        match self.roundtrip(&DeliveryHostRequest::Status).await? {
            DeliveryHostResponse::Status { status } => Ok(status),
            DeliveryHostResponse::Error { message } => Err(ChannelError::Protocol(message)),
            _ => Err(ChannelError::Protocol("unexpected delivery status".into())),
        }
    }

    pub async fn execute(&self, command: DeliveryCommand) -> Result<DeliveryIntent> {
        match self
            .roundtrip(&DeliveryHostRequest::Execute { command })
            .await?
        {
            DeliveryHostResponse::Intent {
                intent: Some(intent),
            } => Ok(intent),
            DeliveryHostResponse::UnknownOutcome { intent_id, reason } => {
                Err(ChannelError::UnknownOutcome { intent_id, reason })
            }
            DeliveryHostResponse::Error { message } => Err(ChannelError::Protocol(message)),
            _ => Err(ChannelError::Protocol("unexpected delivery outcome".into())),
        }
    }

    pub async fn read(&self, command: ImReadCommand) -> Result<serde_json::Value> {
        match self
            .roundtrip(&DeliveryHostRequest::Read { command })
            .await?
        {
            DeliveryHostResponse::ReadResult { data } => Ok(data),
            DeliveryHostResponse::Error { message } => Err(ChannelError::Protocol(message)),
            _ => Err(ChannelError::Protocol("unexpected read response".into())),
        }
    }

    pub async fn inspect_intent(&self, idempotency_key: &str) -> Result<Option<DeliveryIntent>> {
        let req = DeliveryHostRequest::InspectIntent {
            idempotency_key: idempotency_key.into(),
        };
        match self.roundtrip(&req).await? {
            DeliveryHostResponse::Intent { intent } => Ok(intent),
            DeliveryHostResponse::Error { message } => Err(ChannelError::Protocol(message)),
            _ => Err(ChannelError::Protocol("unexpected inspect response".into())),
        }
    }

    pub async fn reconcile(
        &self,
        intent_id: &str,
        resolution: ReconcileAction,
    ) -> Result<DeliveryIntent> {
        let req = DeliveryHostRequest::Reconcile {
            intent_id: intent_id.into(),
            resolution,
        };
        match self.roundtrip(&req).await? {
            DeliveryHostResponse::Intent {
                intent: Some(intent),
            } => Ok(intent),
            DeliveryHostResponse::Error { message } => Err(ChannelError::Protocol(message)),
            _ => Err(ChannelError::Protocol(
                "unexpected reconcile response".into(),
            )),
        }
    }

    pub async fn shutdown(&self) -> Result<()> {
        match self.roundtrip(&DeliveryHostRequest::Shutdown).await? {
            DeliveryHostResponse::Ok => Ok(()),
            DeliveryHostResponse::Error { message } => Err(ChannelError::Protocol(message)),
            _ => Err(ChannelError::Protocol(
                "unexpected shutdown response".into(),
            )),
        }
    }

    async fn roundtrip(&self, req: &DeliveryHostRequest) -> Result<DeliveryHostResponse> {
        let mut guard = self.io.lock().await;
        write_json(&mut guard.1, req).await?;
        let line = guard
            .0
            .next_line()
            .await?
            .ok_or_else(|| ChannelError::Protocol("delivery host closed".into()))?;
        Ok(serde_json::from_str(&line)?)
    }
}

async fn handshake(
    socket_path: &Path,
    auth: &SessionAuth,
    expected_role: HostRole,
) -> Result<(
    tokio::io::Lines<BufReader<tokio::net::unix::OwnedReadHalf>>,
    OwnedWriteHalf,
)> {
    let stream = timeout(HANDSHAKE_TIMEOUT, UnixStream::connect(socket_path))
        .await
        .map_err(|_| timed_out("channel socket connect timed out"))??;
    let (read, mut writer) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    let challenge_line = timeout(HANDSHAKE_TIMEOUT, lines.next_line())
        .await
        .map_err(|_| timed_out("channel handshake challenge timed out"))??
        .ok_or_else(|| ChannelError::Auth("missing handshake challenge".into()))?;
    let challenge: HandshakeChallenge = serde_json::from_str(&challenge_line)?;
    if challenge.role != expected_role {
        return Err(ChannelError::Auth(format!(
            "unexpected host role {}, expected {}",
            challenge.role.as_str(),
            expected_role.as_str()
        )));
    }
    let proof = auth.prove(&challenge)?;
    timeout(HANDSHAKE_TIMEOUT, write_json(&mut writer, &proof))
        .await
        .map_err(|_| timed_out("channel handshake proof write timed out"))??;
    Ok((lines, writer))
}

async fn write_json<T: Serialize>(writer: &mut OwnedWriteHalf, value: &T) -> Result<()> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    writer.write_all(&bytes).await?;
    writer.flush().await?;
    Ok(())
}

async fn read_events(
    mut lines: tokio::io::Lines<BufReader<tokio::net::unix::OwnedReadHalf>>,
    status: Arc<Mutex<ChannelHostStatus>>,
    tx: mpsc::UnboundedSender<HostEnvelope>,
) {
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(event) = serde_json::from_str::<HostEnvelope>(&line) else {
            continue;
        };
        status.lock().await.last_seq = event.seq;
        let _ = tx.send(event);
    }
}
