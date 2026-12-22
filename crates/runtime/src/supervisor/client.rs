use super::protocol::{
    Frame, PROTOCOL_VERSION, ReplyPayload, Request, decode_kind, read_frame, write_frame,
};
use crate::{AgentSessionInfo, Result, RuntimeEvent, SpawnSpec};
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::BufReader,
    net::{
        UnixStream,
        unix::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::{broadcast, mpsc, oneshot},
    task::JoinHandle,
    time::timeout,
};
use workshop_core::{AgentId, LeaseId};
type StreamPair = (BufReader<OwnedReadHalf>, OwnedWriteHalf);
type HandshakeResult = (BufReader<OwnedReadHalf>, OwnedWriteHalf, WelcomeInfo);
const RECONNECT_BACKOFFS: [Duration; 4] = [
    Duration::from_millis(200),
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
];
struct WelcomeInfo {
    protocol_version: u32,
    host_pid: u32,
    last_seq: u64,
    active_agents: Vec<AgentSessionInfo>,
    capabilities: Vec<String>,
}
struct DriverContext {
    socket_path: PathBuf,
    shutting_down: AtomicBool,
    host_pid: AtomicU32,
    protocol_version: AtomicU32,
    tx: Mutex<Option<mpsc::UnboundedSender<Frame>>>,
    pending: Mutex<HashMap<u64, oneshot::Sender<ReplyPayload>>>,
    last_seq: AtomicU64,
    known_agents: Mutex<HashMap<LeaseId, AgentId>>,
    events: broadcast::Sender<RuntimeEvent>,
    capabilities: Mutex<Vec<String>>,
}
pub struct HostClient {
    ctx: Arc<DriverContext>,
    initial_rx: Mutex<Option<broadcast::Receiver<RuntimeEvent>>>,
    next_id: AtomicU64,
    initial_agents: Vec<AgentSessionInfo>,
    driver: JoinHandle<()>,
}
impl Drop for HostClient {
    fn drop(&mut self) {
        self.driver.abort();
    }
}
impl HostClient {
    pub async fn connect(socket_path: &Path, since_seq: u64) -> Result<Self> {
        let (reader, write_half, welcome) = handshake_socket(socket_path, since_seq).await?;
        let (events, initial_rx) = broadcast::channel(4096);
        let (tx, rx) = mpsc::unbounded_channel();
        let initial_agents = welcome.active_agents;
        let ctx = Arc::new(DriverContext {
            socket_path: socket_path.to_path_buf(),
            shutting_down: AtomicBool::new(false),
            host_pid: AtomicU32::new(welcome.host_pid),
            protocol_version: AtomicU32::new(welcome.protocol_version),
            tx: Mutex::new(Some(tx)),
            pending: Mutex::new(HashMap::new()),
            last_seq: AtomicU64::new(since_seq.min(welcome.last_seq)),
            known_agents: Mutex::new(collect_known(&initial_agents)),
            events,
            capabilities: Mutex::new(welcome.capabilities),
        });
        let driver = tokio::spawn(drive_connection(ctx.clone(), reader, write_half, rx));

        Ok(Self {
            ctx,
            initial_rx: Mutex::new(Some(initial_rx)),
            next_id: AtomicU64::new(1),
            initial_agents,
            driver,
        })
    }

    pub fn is_connected(&self) -> bool {
        self.ctx.tx.lock().unwrap().is_some()
    }

    pub fn host_pid(&self) -> u32 {
        self.ctx.host_pid.load(Ordering::Acquire)
    }

    pub fn capabilities(&self) -> Vec<String> {
        self.ctx.capabilities.lock().unwrap().clone()
    }

    pub async fn drain(&self) -> Result<()> {
        let reply = self
            .request_with_timeout(Request::Drain, Duration::from_secs(15))
            .await?;
        expect_ok(reply)
    }

    pub fn protocol_version(&self) -> u32 {
        self.ctx.protocol_version.load(Ordering::Acquire)
    }

    pub fn last_seq(&self) -> u64 {
        self.ctx.last_seq.load(Ordering::Acquire)
    }

    pub fn initial_agents(&self) -> &[AgentSessionInfo] {
        &self.initial_agents
    }

    pub fn registered(&self) -> Vec<AgentId> {
        let known = self.ctx.known_agents.lock().unwrap();
        known.values().copied().collect()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<RuntimeEvent> {
        if let Some(rx) = self.initial_rx.lock().unwrap().take() {
            return rx;
        }
        self.ctx.events.subscribe()
    }

    async fn request_with_timeout(
        &self,
        payload: Request,
        limit: Duration,
    ) -> Result<ReplyPayload> {
        self.enqueue_and_wait(payload, limit, false).await
    }

    async fn enqueue_and_wait(
        &self,
        payload: Request,
        limit: Duration,
        mark_shutdown: bool,
    ) -> Result<ReplyPayload> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (reply_tx, reply_rx) = oneshot::channel();
        self.send_request(id, payload, reply_tx, mark_shutdown)?;
        let Ok(result) = timeout(limit, reply_rx).await else {
            self.ctx.pending.lock().unwrap().remove(&id);
            return Err(timed_out());
        };
        result.map_err(|_| disconnected())
    }

    fn send_request(
        &self,
        id: u64,
        payload: Request,
        reply_tx: oneshot::Sender<ReplyPayload>,
        mark_shutdown: bool,
    ) -> Result<()> {
        let guard = self.ctx.tx.lock().unwrap();
        let Some(sender) = guard.as_ref() else {
            return Err(disconnected());
        };
        if mark_shutdown {
            self.ctx.shutting_down.store(true, Ordering::Release);
        }
        self.ctx.pending.lock().unwrap().insert(id, reply_tx);
        if sender.send(Frame::Request { id, payload }).is_err() {
            if mark_shutdown {
                self.ctx.shutting_down.store(false, Ordering::Release);
            }
            self.ctx.pending.lock().unwrap().remove(&id);
            return Err(disconnected());
        }
        Ok(())
    }

    pub async fn active_agents(&self) -> Vec<AgentSessionInfo> {
        let Ok(ReplyPayload::Agents { agents }) = self
            .request_with_timeout(Request::ActiveAgents, Duration::from_secs(5))
            .await
        else {
            return Vec::new();
        };
        *self.ctx.known_agents.lock().unwrap() = collect_known(&agents);
        agents
    }

    pub async fn spawn_agent(&self, spec: SpawnSpec) -> Result<AgentSessionInfo> {
        let request = Request::SpawnAgent {
            spec: Box::new(spec),
        };
        let reply = self
            .request_with_timeout(request, Duration::from_secs(75))
            .await?;
        let ReplyPayload::Session { info } = reply else {
            return Err(reply_error(reply));
        };
        let mut known = self.ctx.known_agents.lock().unwrap();
        known.insert(info.lease_id, info.agent_id);
        Ok(info)
    }

    pub async fn prompt(
        &self,
        agent_id: AgentId,
        text: impl Into<String>,
        steer: bool,
    ) -> Result<()> {
        let request = Request::Prompt {
            agent_id,
            text: text.into(),
            steer,
        };
        let reply = self
            .request_with_timeout(request, Duration::from_secs(15))
            .await?;
        expect_ok(reply)
    }

    pub async fn cancel(&self, agent_id: AgentId) -> Result<()> {
        expect_ok(
            self.request_with_timeout(Request::Cancel { agent_id }, Duration::from_secs(15))
                .await?,
        )
    }

    pub async fn stop_agent(&self, agent_id: AgentId) -> Result<()> {
        let result = expect_ok(
            self.request_with_timeout(Request::StopAgent { agent_id }, Duration::from_secs(15))
                .await?,
        );
        if result.is_ok() {
            self.ctx
                .known_agents
                .lock()
                .unwrap()
                .retain(|_, known_id| *known_id != agent_id);
        }
        result
    }

    pub async fn shutdown_host(&self) -> Result<()> {
        let reply = self
            .enqueue_and_wait(Request::ShutdownHost, Duration::from_secs(40), true)
            .await?;
        expect_ok(reply)
    }
}

fn collect_known(agents: &[AgentSessionInfo]) -> HashMap<LeaseId, AgentId> {
    agents
        .iter()
        .map(|agent| (agent.lease_id, agent.agent_id))
        .collect()
}

fn disconnected() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "runtime host disconnected")
}

fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "runtime host request timed out")
}

fn unexpected_reply() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "unexpected reply")
}

async fn handshake_socket(socket_path: &Path, since_seq: u64) -> Result<HandshakeResult> {
    let stream = UnixStream::connect(socket_path).await?;
    let (read_half, mut write_half) = stream.into_split();
    write_frame(
        &mut write_half,
        &Frame::Hello {
            protocol_version: PROTOCOL_VERSION,
            since_seq,
            capabilities: vec!["drain".into(), "capabilities".into()],
        },
    )
    .await?;

    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    let welcome = timeout(Duration::from_secs(5), read_frame(&mut reader, &mut line))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "host handshake timed out"))??;
    let info = parse_welcome(welcome)?;
    Ok((reader, write_half, info))
}

fn parse_welcome(frame: Option<Frame>) -> Result<WelcomeInfo> {
    match frame {
        Some(Frame::Welcome {
            protocol_version,
            host_pid,
            last_seq,
            active_agents,
            capabilities,
        }) if protocol_version == PROTOCOL_VERSION => Ok(WelcomeInfo {
            protocol_version,
            host_pid,
            last_seq,
            active_agents,
            capabilities,
        }),
        Some(Frame::Welcome {
            protocol_version, ..
        }) => {
            let msg = format!(
                "protocol_version_mismatch: client={} host={}",
                PROTOCOL_VERSION, protocol_version
            );
            Err(io::Error::new(io::ErrorKind::InvalidData, msg))
        }
        Some(Frame::Reply {
            result: ReplyPayload::Error { kind, message },
            ..
        }) => Err(io::Error::new(decode_kind(&kind), message)),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected welcome",
        )),
    }
}

fn reply_error(reply: ReplyPayload) -> io::Error {
    match reply {
        ReplyPayload::Error { kind, message } => io::Error::new(decode_kind(&kind), message),
        _ => unexpected_reply(),
    }
}

fn expect_ok(reply: ReplyPayload) -> Result<()> {
    match reply {
        ReplyPayload::Ok => Ok(()),
        other => Err(reply_error(other)),
    }
}

async fn drive_connection(
    ctx: Arc<DriverContext>,
    mut reader: BufReader<OwnedReadHalf>,
    mut write_half: OwnedWriteHalf,
    mut rx: mpsc::UnboundedReceiver<Frame>,
) {
    loop {
        run_stream(&ctx, &mut reader, write_half, rx).await;
        *ctx.tx.lock().unwrap() = None;
        drain_pending(&ctx);
        if ctx.shutting_down.load(Ordering::Acquire) {
            break;
        }
        let Some(((next_reader, next_write), next_rx)) = reconnect_loop(&ctx).await else {
            break;
        };
        reader = next_reader;
        write_half = next_write;
        rx = next_rx;
    }
}

async fn run_stream(
    ctx: &DriverContext,
    reader: &mut BufReader<OwnedReadHalf>,
    write_half: OwnedWriteHalf,
    rx: mpsc::UnboundedReceiver<Frame>,
) {
    tokio::select! {
        _ = write_loop(write_half, rx) => {}
        _ = read_loop(ctx, reader) => {}
    }
}

async fn reconnect_loop(
    ctx: &DriverContext,
) -> Option<(StreamPair, mpsc::UnboundedReceiver<Frame>)> {
    let mut attempt = 0usize;
    let mut last_err: Option<String> = None;
    loop {
        let delay = RECONNECT_BACKOFFS[attempt.min(RECONNECT_BACKOFFS.len() - 1)];
        tokio::time::sleep(delay).await;
        if ctx.shutting_down.load(Ordering::Acquire) {
            return None;
        }
        let since_seq = ctx.last_seq.load(Ordering::Acquire);
        let connected = handshake_socket(&ctx.socket_path, since_seq).await;
        let Ok((reader, write_half, welcome)) = connected else {
            record_reconnect_error(&mut last_err, connected.err().unwrap());
            attempt += 1;
            continue;
        };
        let (new_tx, new_rx) = mpsc::unbounded_channel();
        if !apply_reconnect(ctx, welcome, new_tx) {
            return None;
        }
        return Some(((reader, write_half), new_rx));
    }
}

fn record_reconnect_error(last_err: &mut Option<String>, err: io::Error) {
    let msg = err.to_string();
    if last_err.as_deref() != Some(msg.as_str()) {
        eprintln!("runtime host reconnect failed: {msg}");
        *last_err = Some(msg);
    }
}

fn apply_reconnect(
    ctx: &DriverContext,
    welcome: WelcomeInfo,
    new_tx: mpsc::UnboundedSender<Frame>,
) -> bool {
    let mut tx_guard = ctx.tx.lock().unwrap();
    if ctx.shutting_down.load(Ordering::Acquire) {
        return false;
    }
    let prev_pid = ctx.host_pid.swap(welcome.host_pid, Ordering::AcqRel);
    ctx.protocol_version
        .store(welcome.protocol_version, Ordering::Release);
    let prev_seq = ctx.last_seq.load(Ordering::Acquire);
    if welcome.host_pid != prev_pid || welcome.last_seq < prev_seq {
        ctx.last_seq.store(welcome.last_seq, Ordering::Release);
    }
    retire_missing_agents(ctx, &welcome.active_agents);
    *tx_guard = Some(new_tx);
    true
}

fn retire_missing_agents(ctx: &DriverContext, active_agents: &[AgentSessionInfo]) {
    let next_known = collect_known(active_agents);
    let prev_known = {
        let mut known = ctx.known_agents.lock().unwrap();
        std::mem::replace(&mut *known, next_known.clone())
    };
    for (lease_id, agent_id) in prev_known {
        if !next_known.contains_key(&lease_id) {
            let _ = ctx.events.send(RuntimeEvent::Exited {
                agent_id,
                lease_id,
                stderr: "runtime host restarted".into(),
            });
        }
    }
}

fn drain_pending(ctx: &DriverContext) {
    let drained: Vec<_> = {
        let mut pending = ctx.pending.lock().unwrap();
        pending.drain().map(|(_, tx)| tx).collect()
    };
    for tx in drained {
        let _ = tx.send(ReplyPayload::Error {
            kind: "broken_pipe".into(),
            message: "runtime host disconnected".into(),
        });
    }
}

async fn write_loop(mut writer: OwnedWriteHalf, mut rx: mpsc::UnboundedReceiver<Frame>) {
    while let Some(frame) = rx.recv().await {
        if write_frame(&mut writer, &frame).await.is_err() {
            break;
        }
    }
}

async fn read_loop(ctx: &DriverContext, reader: &mut BufReader<OwnedReadHalf>) {
    let mut line = String::new();
    while let Ok(Some(frame)) = read_frame(reader, &mut line).await {
        dispatch_frame(ctx, frame);
    }
}

fn dispatch_frame(ctx: &DriverContext, frame: Frame) {
    match frame {
        Frame::Reply { id, result } => {
            if let Some(tx) = ctx.pending.lock().unwrap().remove(&id) {
                let _ = tx.send(result);
            }
        }
        Frame::Event { seq, event } => {
            if let RuntimeEvent::Exited { lease_id, .. } = &event {
                ctx.known_agents.lock().unwrap().remove(lease_id);
            }
            let _ = ctx.events.send(event);
            ctx.last_seq.fetch_max(seq, Ordering::AcqRel);
        }
        Frame::Hello { .. } | Frame::Welcome { .. } | Frame::Request { .. } => {}
    }
}
