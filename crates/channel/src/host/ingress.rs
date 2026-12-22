use super::{HostRequest, HostResponse, authenticate, bind_host, socket_replaced, write_json};
use crate::{
    CHANNEL_PROTOCOL_VERSION, ChannelError, ChannelHostStatus, HostEnvelope, HostEvent, Result,
    auth::SessionAuth, build_http_client, current_exe_identity, driver, host_log,
    vault::ChannelVault,
};
use std::{
    collections::{HashMap, VecDeque},
    path::Path,
    sync::Arc,
};
use tokio::{
    io::BufReader,
    net::{UnixStream, unix::OwnedWriteHalf},
    sync::{Mutex, mpsc, watch},
};
use workshop_core::{CapabilityScope, ChannelId, HostRole};

const LIMIT: usize = 4096;

struct IngressState {
    seq: u64,
    generation: u64,
    exe_path: Option<String>,
    exe_stamp: Option<String>,
    events: VecDeque<HostEnvelope>,
    clients: Vec<mpsc::UnboundedSender<HostEnvelope>>,
    channels: HashMap<ChannelId, tokio::task::JoinHandle<()>>,
    http: reqwest::Client,
    vault: ChannelVault,
}

impl IngressState {
    fn push(&mut self, event: HostEvent) {
        self.seq += 1;
        let envelope = HostEnvelope {
            seq: self.seq,
            event,
        };
        if self.events.len() == LIMIT {
            self.events.pop_front();
        }
        self.events.push_back(envelope.clone());
        self.clients.retain(|tx| tx.send(envelope.clone()).is_ok());
    }

    fn status(&self) -> ChannelHostStatus {
        ChannelHostStatus {
            role: HostRole::Ingress,
            pid: std::process::id(),
            protocol_version: CHANNEL_PROTOCOL_VERSION,
            generation: self.generation,
            connected_channels: self.channels.len(),
            last_seq: self.seq,
            exe_path: self.exe_path.clone(),
            exe_stamp: self.exe_stamp.clone(),
        }
    }
}

struct IngressConn {
    state: Arc<Mutex<IngressState>>,
    events: mpsc::UnboundedSender<HostEvent>,
    auth: SessionAuth,
    stop: watch::Sender<bool>,
    expected_uid: u32,
    generation: u64,
}

pub async fn serve_host(state_dir: &Path) -> Result<()> {
    serve_ingress_host(state_dir).await
}

pub async fn serve_ingress_host(state_dir: &Path) -> Result<()> {
    let vault = ChannelVault::from_state_dir(state_dir);
    let auth = SessionAuth::from_state_dir(state_dir);
    serve_ingress_host_with(state_dir, vault, auth, 1).await
}

pub async fn serve_ingress_host_with(
    state_dir: &Path,
    vault: ChannelVault,
    auth: SessionAuth,
    generation: u64,
) -> Result<()> {
    let binding = bind_host(state_dir, HostRole::Ingress)?;
    let http = build_http_client()?;
    let (exe_path, exe_stamp) = current_exe_identity();
    host_log(
        "ingress",
        &format!(
            "started pid={} proto={} gen={} exe={} stamp={} socket={}",
            std::process::id(),
            CHANNEL_PROTOCOL_VERSION,
            generation,
            exe_path.as_deref().unwrap_or("unknown"),
            exe_stamp.as_deref().unwrap_or("unknown"),
            binding.socket.display()
        ),
    );
    let state = Arc::new(Mutex::new(IngressState {
        seq: 0,
        generation,
        exe_path,
        exe_stamp,
        events: VecDeque::new(),
        clients: Vec::new(),
        channels: HashMap::new(),
        http,
        vault,
    }));
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let (stop_tx, mut stop_rx) = watch::channel(false);
    let collector = {
        let state = state.clone();
        tokio::spawn(async move {
            while let Some(event) = events_rx.recv().await {
                state.lock().await.push(event);
            }
        })
    };
    let exit = loop {
        tokio::select! {
            _ = stop_rx.changed() => if *stop_rx.borrow() { break "shutdown"; },
            accepted = binding.listener.accept() => {
                let (stream, _) = accepted?;
                spawn_ingress_conn(stream, &state, &events_tx, &auth, &stop_tx, binding.uid, generation);
            }
            _ = tokio::time::sleep(std::time::Duration::from_secs(1)) => {
                if socket_replaced(&binding.socket, binding.inode) { break "socket replaced"; }
            }
        }
    };
    host_log("ingress", &format!("stopping reason={exit}"));
    collector.abort();
    Ok(())
}

fn spawn_ingress_conn(
    stream: UnixStream,
    state: &Arc<Mutex<IngressState>>,
    events: &mpsc::UnboundedSender<HostEvent>,
    auth: &SessionAuth,
    stop: &watch::Sender<bool>,
    expected_uid: u32,
    generation: u64,
) {
    let ctx = IngressConn {
        state: state.clone(),
        events: events.clone(),
        auth: auth.clone(),
        stop: stop.clone(),
        expected_uid,
        generation,
    };
    tokio::spawn(async move {
        if let Err(err) = handle_ingress_conn(stream, ctx).await {
            host_log("ingress", &format!("connection error: {err}"));
        }
    });
}

async fn handle_ingress_conn(stream: UnixStream, ctx: IngressConn) -> Result<()> {
    let (mut lines, mut write) = authenticate(
        stream,
        ctx.expected_uid,
        &ctx.auth,
        HostRole::Ingress,
        ctx.generation,
    )
    .await?;
    let first = lines
        .next_line()
        .await?
        .ok_or_else(|| ChannelError::Protocol("missing request".into()))?;
    let request: HostRequest = serde_json::from_str(&first)?;
    match request {
        HostRequest::Attach { since_seq } => run_attached_loop(lines, write, since_seq, ctx).await,
        other => process_ingress(other, &ctx, &mut write).await,
    }
}

async fn run_attached_loop(
    mut lines: tokio::io::Lines<BufReader<tokio::net::unix::OwnedReadHalf>>,
    mut write: OwnedWriteHalf,
    since_seq: u64,
    ctx: IngressConn,
) -> Result<()> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let status = {
        let mut s = ctx.state.lock().await;
        let status = s.status();
        replay(&s, since_seq, &tx);
        s.clients.push(tx);
        status
    };
    send_attached(&mut write, &status).await?;
    loop {
        tokio::select! {
            event = rx.recv() => {
                let Some(event) = event else { break };
                write_json(&mut write, &event).await?;
            }
            line = lines.next_line() => {
                let Some(line) = line? else { break };
                handle_attached_line(&line, &ctx, &mut write).await?;
            }
        }
    }
    Ok(())
}

async fn handle_attached_line(
    line: &str,
    ctx: &IngressConn,
    write: &mut OwnedWriteHalf,
) -> Result<()> {
    let req = match serde_json::from_str::<HostRequest>(line) {
        Ok(req) => req,
        Err(err) => {
            host_log("ingress", &format!("invalid request: {err}"));
            let resp = HostResponse::Error {
                message: format!("invalid request: {err}"),
            };
            return write_json(write, &resp).await;
        }
    };
    process_ingress(req, ctx, write).await
}

async fn process_ingress(
    request: HostRequest,
    ctx: &IngressConn,
    write: &mut OwnedWriteHalf,
) -> Result<()> {
    match request {
        HostRequest::Status => {
            let status = ctx.state.lock().await.status();
            send_status(write, &status).await?;
        }
        HostRequest::UpsertChannel(spec) => upsert_channel(spec, ctx, write).await?,
        HostRequest::RemoveChannel { channel_id } => {
            let removed = ctx.state.lock().await.channels.remove(&channel_id);
            if let Some(task) = removed {
                task.abort();
            }
            host_log("ingress", &format!("removed channel={channel_id}"));
            write_json(write, &HostResponse::Ok).await?;
        }
        HostRequest::Shutdown => {
            host_log("ingress", "shutdown requested");
            let _ = ctx.stop.send(true);
            write_json(write, &HostResponse::Ok).await?;
        }
        HostRequest::Attach { .. } => {}
    }
    Ok(())
}

async fn upsert_channel(
    spec: crate::ChannelRuntimeSpec,
    ctx: &IngressConn,
    write: &mut OwnedWriteHalf,
) -> Result<()> {
    let mut s = ctx.state.lock().await;
    if let Err(err) = s.vault.verify_handle(
        HostRole::Ingress,
        &spec.credential,
        CapabilityScope::Ingress,
    ) {
        host_log(
            "ingress",
            &format!("upsert rejected channel={}: {err}", spec.channel_id),
        );
        let resp = HostResponse::Error {
            message: err.to_string(),
        };
        return write_json(write, &resp).await;
    }
    if let Some(task) = s.channels.remove(&spec.channel_id) {
        task.abort();
    }
    if spec.enabled {
        let http = s.http.clone();
        let vault = s.vault.clone();
        let task = tokio::spawn(driver::run(spec.clone(), http, vault, ctx.events.clone()));
        s.channels.insert(spec.channel_id, task);
        host_log(
            "ingress",
            &format!(
                "upsert started channel={} kind={:?}",
                spec.channel_id, spec.kind
            ),
        );
    } else {
        host_log(
            "ingress",
            &format!("upsert disabled channel={}", spec.channel_id),
        );
    }
    write_json(write, &HostResponse::Ok).await
}

fn replay(state: &IngressState, since_seq: u64, tx: &mpsc::UnboundedSender<HostEnvelope>) {
    for event in state.events.iter().filter(|e| e.seq > since_seq) {
        let _ = tx.send(event.clone());
    }
}

async fn send_attached(write: &mut OwnedWriteHalf, status: &ChannelHostStatus) -> Result<()> {
    write_json(
        write,
        &HostResponse::Attached {
            role: status.role,
            pid: status.pid,
            protocol_version: status.protocol_version,
            generation: status.generation,
            connected_channels: status.connected_channels,
            last_seq: status.last_seq,
            exe_path: status.exe_path.clone(),
            exe_stamp: status.exe_stamp.clone(),
        },
    )
    .await
}

async fn send_status(write: &mut OwnedWriteHalf, status: &ChannelHostStatus) -> Result<()> {
    write_json(
        write,
        &HostResponse::Status {
            role: status.role,
            pid: status.pid,
            protocol_version: status.protocol_version,
            generation: status.generation,
            connected_channels: status.connected_channels,
            last_seq: status.last_seq,
            exe_path: status.exe_path.clone(),
            exe_stamp: status.exe_stamp.clone(),
        },
    )
    .await
}
