use super::protocol::{
    Decoded, Frame, PROTOCOL_VERSION, ReplyPayload, Request, error_reply, read_decoded, read_frame,
    write_frame,
};
use super::watchdog::{SocketGuard, Watchdog, capture_socket, shutdown_signal};
use super::{LocalSupervisor, SupervisorMode};
use crate::{AgentSessionInfo, Result, RuntimeEvent};
use fs2::FileExt;
use std::{
    collections::VecDeque,
    fs::File,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::BufReader,
    net::{UnixListener, UnixStream},
    sync::{broadcast, mpsc, oneshot},
    task::JoinSet,
    time::timeout,
};
const BUFFER_LIMIT: usize = 4096;
struct ClientHandle {
    id: u64,
    tx: mpsc::UnboundedSender<Frame>,
}
struct HubState {
    next_conn_id: u64,
    last_seq: u64,
    buffer: VecDeque<(u64, RuntimeEvent)>,
    client: Option<ClientHandle>,
    draining: bool,
}
struct Hub {
    state: Mutex<HubState>,
}
impl Hub {
    fn new() -> Self {
        Self {
            state: Mutex::new(HubState {
                next_conn_id: 0,
                last_seq: 0,
                buffer: VecDeque::with_capacity(BUFFER_LIMIT),
                client: None,
                draining: false,
            }),
        }
    }
    fn push_event(&self, event: RuntimeEvent) {
        let mut state = self.state.lock().unwrap();
        state.last_seq += 1;
        let seq = state.last_seq;
        if state.buffer.len() >= BUFFER_LIMIT {
            state.buffer.pop_front();
        }
        state.buffer.push_back((seq, event.clone()));
        if let Some(client) = &state.client {
            let _ = client.tx.send(Frame::Event { seq, event });
        }
    }
    fn attach(
        &self,
        since_seq: u64,
        active_agents: Vec<AgentSessionInfo>,
        tx: mpsc::UnboundedSender<Frame>,
    ) -> u64 {
        let mut state = self.state.lock().unwrap();
        state.next_conn_id += 1;
        let conn_id = state.next_conn_id;
        let _ = tx.send(Frame::Welcome {
            protocol_version: PROTOCOL_VERSION,
            host_pid: std::process::id(),
            last_seq: state.last_seq,
            active_agents,
            capabilities: vec!["drain".into(), "capabilities".into()],
        });
        for (seq, event) in state.buffer.iter().filter(|(seq, _)| *seq > since_seq) {
            let _ = tx.send(Frame::Event {
                seq: *seq,
                event: event.clone(),
            });
        }
        state.client = Some(ClientHandle { id: conn_id, tx });
        conn_id
    }
    fn detach(&self, conn_id: u64) {
        let mut state = self.state.lock().unwrap();
        if state.client.as_ref().is_some_and(|c| c.id == conn_id) {
            state.client = None;
        }
    }

    fn begin_drain(&self) {
        self.state.lock().unwrap().draining = true;
    }

    fn has_client(&self) -> bool {
        self.state.lock().unwrap().client.is_some()
    }
}

pub async fn run_host(socket_path: PathBuf, pid_path: PathBuf, mode: SupervisorMode) -> Result<()> {
    run_host_with_ready(socket_path, pid_path, mode, None).await
}

pub async fn run_host_with_ready(
    socket_path: PathBuf,
    pid_path: PathBuf,
    mode: SupervisorMode,
    ready: Option<oneshot::Sender<()>>,
) -> Result<()> {
    let lock = acquire_lock(&socket_path)?;
    if socket_path.exists() {
        let _ = std::fs::remove_file(&socket_path);
    }
    if let Some(parent) = pid_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let listener = UnixListener::bind(&socket_path)?;
    set_private_mode(&socket_path)?;
    let socket_id = capture_socket(&socket_path)?;
    std::fs::write(&pid_path, format!("{}\n", std::process::id()))?;
    set_private_mode(&pid_path)?;
    let _guard = SocketGuard {
        socket_path: socket_path.clone(),
        socket_id,
        pid_path,
        _lock: lock,
    };

    ignore_sighup();
    let supervisor = LocalSupervisor::with_mode(mode);
    let hub = Arc::new(Hub::new());
    let (flush_tx, flush_rx) = mpsc::unbounded_channel();
    let collector = tokio::spawn(collect_events(
        supervisor.subscribe(),
        hub.clone(),
        flush_rx,
    ));
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let watcher = Watchdog::from_env(socket_path, socket_id);
    if let Some(tx) = ready {
        let _ = tx.send(());
    }

    let mut connections = accept_loop(
        listener,
        supervisor.clone(),
        hub,
        flush_tx.clone(),
        shutdown_tx,
        shutdown_rx,
        watcher,
    )
    .await;
    drain_agents(&supervisor, &flush_tx).await;
    collector.abort();
    connections.shutdown().await;
    Ok(())
}

fn acquire_lock(socket_path: &Path) -> Result<File> {
    if let Some(parent) = socket_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let lock_path = socket_path.with_extension("lock");
    let lock_file = File::options()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)?;
    set_private_mode(&lock_path)?;
    lock_file.try_lock_exclusive().map_err(|_| {
        io::Error::new(io::ErrorKind::AlreadyExists, "runtime host already running")
    })?;
    Ok(lock_file)
}

#[cfg(unix)]
fn set_private_mode(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn set_private_mode(_: &Path) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn ignore_sighup() {
    if let Ok(mut sighup) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()) {
        tokio::spawn(async move { while sighup.recv().await.is_some() {} });
    }
}

#[cfg(not(unix))]
fn ignore_sighup() {}

async fn collect_events(
    mut rx: broadcast::Receiver<RuntimeEvent>,
    hub: Arc<Hub>,
    mut flush_rx: mpsc::UnboundedReceiver<oneshot::Sender<()>>,
) {
    loop {
        tokio::select! {
            biased;
            received = rx.recv() => if !handle_recv(received, &hub) { break; },
            ack = flush_rx.recv() => match ack {
                Some(ack) => flush_now(&mut rx, &hub, ack),
                None => break,
            },
        }
    }
}

fn flush_now(rx: &mut broadcast::Receiver<RuntimeEvent>, hub: &Hub, ack: oneshot::Sender<()>) {
    while let Ok(event) = rx.try_recv() {
        hub.push_event(event);
    }
    let _ = ack.send(());
}

fn handle_recv(
    received: std::result::Result<RuntimeEvent, broadcast::error::RecvError>,
    hub: &Hub,
) -> bool {
    match received {
        Ok(event) => {
            hub.push_event(event);
            true
        }
        Err(broadcast::error::RecvError::Lagged(_)) => true,
        Err(broadcast::error::RecvError::Closed) => false,
    }
}

async fn flush_events(flush_tx: &mpsc::UnboundedSender<oneshot::Sender<()>>) {
    let (tx, rx) = oneshot::channel();
    if flush_tx.send(tx).is_ok() {
        let _ = timeout(Duration::from_secs(2), rx).await;
    }
}

async fn drain_agents(
    supervisor: &LocalSupervisor,
    flush_tx: &mpsc::UnboundedSender<oneshot::Sender<()>>,
) {
    let mut stops = JoinSet::new();
    for agent_id in supervisor.registered() {
        let supervisor = supervisor.clone();
        stops.spawn(async move {
            let _ = supervisor.stop_agent(agent_id).await;
        });
    }
    while stops.join_next().await.is_some() {}
    flush_events(flush_tx).await;
}

async fn accept_loop(
    listener: UnixListener,
    supervisor: LocalSupervisor,
    hub: Arc<Hub>,
    flush_tx: mpsc::UnboundedSender<oneshot::Sender<()>>,
    shutdown_tx: oneshot::Sender<()>,
    mut shutdown_rx: oneshot::Receiver<()>,
    mut watcher: Watchdog,
) -> JoinSet<()> {
    let shutdown_tx = Arc::new(Mutex::new(Some(shutdown_tx)));
    let mut connections = JoinSet::new();
    let signal = shutdown_signal();
    let mut tick = watcher.interval();
    tokio::pin!(signal);
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let Ok((stream, _)) = accepted else { break };
                while connections.try_join_next().is_some() {}
                spawn_connection(&mut connections, stream, &supervisor, &hub, &flush_tx, &shutdown_tx);
            }
            _ = tick.tick() => if (hub.state.lock().unwrap().draining && supervisor.registered().is_empty())
                || watcher.should_exit(hub.has_client(), !supervisor.registered().is_empty()) {
                break;
            },
            _ = &mut shutdown_rx => break,
            _ = &mut signal => break,
        }
    }
    connections
}

fn spawn_connection(
    connections: &mut JoinSet<()>,
    stream: UnixStream,
    supervisor: &LocalSupervisor,
    hub: &Arc<Hub>,
    flush_tx: &mpsc::UnboundedSender<oneshot::Sender<()>>,
    shutdown_tx: &Arc<Mutex<Option<oneshot::Sender<()>>>>,
) {
    let supervisor = supervisor.clone();
    let hub = hub.clone();
    let flush_tx = flush_tx.clone();
    let shutdown_tx = shutdown_tx.clone();
    connections.spawn(async move {
        let _ = serve_connection(stream, supervisor, hub, flush_tx, shutdown_tx).await;
    });
}

async fn serve_connection(
    stream: UnixStream,
    supervisor: LocalSupervisor,
    hub: Arc<Hub>,
    flush_tx: mpsc::UnboundedSender<oneshot::Sender<()>>,
    shutdown_tx: Arc<Mutex<Option<oneshot::Sender<()>>>>,
) -> Result<()> {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    let hello = timeout(Duration::from_secs(5), read_frame(&mut reader, &mut line))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "handshake timeout"))??;
    let Some(Frame::Hello {
        protocol_version,
        since_seq,
        capabilities: _,
    }) = hello
    else {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "expected hello"));
    };
    if protocol_version != PROTOCOL_VERSION {
        let message = format!(
            "protocol_version_mismatch: client={} host={}",
            protocol_version, PROTOCOL_VERSION
        );
        let reply = Frame::Reply {
            id: 0,
            result: ReplyPayload::Error {
                kind: "invalid_input".into(),
                message,
            },
        };
        let _ = write_frame(&mut write_half, &reply).await;
        return Ok(());
    }

    let active_agents = supervisor.active_agents().await;
    let (tx, rx) = mpsc::unbounded_channel();
    let conn_id = hub.attach(since_seq, active_agents, tx.clone());
    let mut writer = AbortGuard(tokio::spawn(write_loop(write_half, rx)));
    let trigger_shutdown =
        run_reader(&mut reader, &mut line, &supervisor, &flush_tx, &tx, &hub).await;

    hub.detach(conn_id);
    drop(tx);
    let _ = timeout(Duration::from_secs(2), &mut writer.0).await;
    if trigger_shutdown {
        if let Some(done) = shutdown_tx.lock().unwrap().take() {
            let _ = done.send(());
        }
    }
    Ok(())
}

struct AbortGuard(tokio::task::JoinHandle<()>);

impl Drop for AbortGuard {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn write_loop(
    mut writer: tokio::net::unix::OwnedWriteHalf,
    mut rx: mpsc::UnboundedReceiver<Frame>,
) {
    while let Some(frame) = rx.recv().await {
        if write_frame(&mut writer, &frame).await.is_err() {
            break;
        }
    }
}

async fn run_reader(
    reader: &mut BufReader<tokio::net::unix::OwnedReadHalf>,
    line: &mut String,
    supervisor: &LocalSupervisor,
    flush_tx: &mpsc::UnboundedSender<oneshot::Sender<()>>,
    tx: &mpsc::UnboundedSender<Frame>,
    hub: &Arc<Hub>,
) -> bool {
    loop {
        let Ok(Some(decoded)) = read_decoded(reader, line).await else {
            return false;
        };
        let done = match decoded {
            Decoded::Frame(Frame::Request { id, payload }) => {
                handle_request(id, payload, supervisor, flush_tx, tx, hub).await
            }
            Decoded::Frame(_) => None,
            Decoded::Invalid { id, message } => send_invalid_reply(id, message, tx),
        };
        if let Some(done) = done {
            return done;
        }
    }
}

async fn handle_request(
    id: u64,
    payload: Request,
    supervisor: &LocalSupervisor,
    flush_tx: &mpsc::UnboundedSender<oneshot::Sender<()>>,
    tx: &mpsc::UnboundedSender<Frame>,
    hub: &Arc<Hub>,
) -> Option<bool> {
    if matches!(payload, Request::Drain) {
        hub.begin_drain();
        let _ = tx.send(Frame::Reply {
            id,
            result: ReplyPayload::Ok,
        });
        if supervisor.registered().is_empty() {
            return Some(true);
        }
        return None;
    }
    if matches!(payload, Request::ShutdownHost) {
        drain_agents(supervisor, flush_tx).await;
        let _ = tx.send(Frame::Reply {
            id,
            result: ReplyPayload::Ok,
        });
        return Some(true);
    }
    if hub.state.lock().unwrap().draining && matches!(payload, Request::SpawnAgent { .. }) {
        let _ = tx.send(Frame::Reply {
            id,
            result: ReplyPayload::Error {
                kind: "invalid_input".into(),
                message: "runtime host is draining".into(),
            },
        });
        return None;
    }
    let supervisor = supervisor.clone();
    let tx = tx.clone();
    tokio::spawn(async move {
        let result = execute_request(&supervisor, payload).await;
        let _ = tx.send(Frame::Reply { id, result });
    });
    None
}

fn send_invalid_reply(
    id: Option<u64>,
    message: String,
    tx: &mpsc::UnboundedSender<Frame>,
) -> Option<bool> {
    let id = id?;
    let reply = Frame::Reply {
        id,
        result: ReplyPayload::Error {
            kind: "invalid_input".into(),
            message,
        },
    };
    if tx.send(reply).is_err() {
        return Some(false);
    }
    None
}

fn unit_reply(res: Result<()>) -> ReplyPayload {
    res.map_or_else(|err| error_reply(&err), |_| ReplyPayload::Ok)
}

async fn execute_request(supervisor: &LocalSupervisor, payload: Request) -> ReplyPayload {
    match payload {
        Request::SpawnAgent { spec } => match supervisor.spawn_agent(*spec).await {
            Ok(info) => ReplyPayload::Session { info },
            Err(err) => error_reply(&err),
        },
        Request::Prompt {
            agent_id,
            text,
            steer,
        } => unit_reply(supervisor.prompt(agent_id, text, steer).await),
        Request::Cancel { agent_id } => unit_reply(supervisor.cancel(agent_id).await),
        Request::StopAgent { agent_id } => unit_reply(supervisor.stop_agent(agent_id).await),
        Request::ActiveAgents => ReplyPayload::Agents {
            agents: supervisor.active_agents().await,
        },
        Request::ShutdownHost => ReplyPayload::Ok,
        Request::Drain => ReplyPayload::Ok,
    }
}
