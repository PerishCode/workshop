use super::{
    DeliveryHostRequest, DeliveryHostResponse, authenticate, bind_host, socket_replaced, write_json,
};
use crate::{
    CHANNEL_PROTOCOL_VERSION, ChannelError, ChannelHostStatus, Result,
    auth::SessionAuth,
    build_http_client, current_exe_identity,
    delivery::{
        DeliveryEngine, DeliveryJournal, DeliveryTransport, FeishuDelivery, ImReader,
        TenantTokenCache,
    },
    host_log,
    vault::ChannelVault,
};
use std::{path::Path, sync::Arc};
use tokio::{net::UnixStream, sync::watch};
use workshop_core::HostRole;

struct DeliveryConn {
    engine: DeliveryEngine,
    auth: SessionAuth,
    stop: watch::Sender<bool>,
    expected_uid: u32,
    generation: u64,
    exe_path: Option<String>,
    exe_stamp: Option<String>,
}

pub async fn serve_delivery_host(state_dir: &Path) -> Result<()> {
    let vault = ChannelVault::from_state_dir(state_dir);
    let auth = SessionAuth::from_state_dir(state_dir);
    let http = build_http_client()?;
    let tokens = TenantTokenCache::new(http);
    let transport: Arc<dyn DeliveryTransport> = Arc::new(FeishuDelivery::new(vault, tokens));
    let engine = DeliveryEngine::new(DeliveryJournal::from_state_dir(state_dir), transport)
        .with_reader(ImReader::new(
            ChannelVault::from_state_dir(state_dir),
            TenantTokenCache::new(build_http_client()?),
        ));
    serve_delivery_host_with(state_dir, engine, auth, 1).await
}

pub async fn serve_delivery_host_with(
    state_dir: &Path,
    engine: DeliveryEngine,
    auth: SessionAuth,
    generation: u64,
) -> Result<()> {
    let binding = bind_host(state_dir, HostRole::Delivery)?;
    let (exe_path, exe_stamp) = current_exe_identity();
    host_log(
        "delivery",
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
    let (stop_tx, mut stop_rx) = watch::channel(false);
    let meta = (binding.uid, generation, exe_path, exe_stamp);
    let exit = loop {
        tokio::select! {
            _ = stop_rx.changed() => if *stop_rx.borrow() { break "shutdown"; },
            accepted = binding.listener.accept() => {
                let (stream, _) = accepted?;
                spawn_delivery_conn(stream, &engine, &auth, &stop_tx, &meta);
            }
            _ = tokio::time::sleep(std::time::Duration::from_secs(1)) => {
                if socket_replaced(&binding.socket, binding.inode) { break "socket replaced"; }
            }
        }
    };
    host_log("delivery", &format!("stopping reason={exit}"));
    Ok(())
}

fn spawn_delivery_conn(
    stream: UnixStream,
    engine: &DeliveryEngine,
    auth: &SessionAuth,
    stop: &watch::Sender<bool>,
    meta: &(u32, u64, Option<String>, Option<String>),
) {
    let ctx = DeliveryConn {
        engine: engine.clone(),
        auth: auth.clone(),
        stop: stop.clone(),
        expected_uid: meta.0,
        generation: meta.1,
        exe_path: meta.2.clone(),
        exe_stamp: meta.3.clone(),
    };
    tokio::spawn(async move {
        if let Err(err) = handle_delivery_conn(stream, ctx).await {
            host_log("delivery", &format!("connection error: {err}"));
        }
    });
}

async fn handle_delivery_conn(stream: UnixStream, ctx: DeliveryConn) -> Result<()> {
    let (mut lines, mut write) = authenticate(
        stream,
        ctx.expected_uid,
        &ctx.auth,
        HostRole::Delivery,
        ctx.generation,
    )
    .await?;
    while let Some(line) = lines.next_line().await? {
        let resp = handle_delivery_line(&line, &ctx).await;
        write_json(&mut write, &resp).await?;
    }
    Ok(())
}

async fn handle_delivery_line(line: &str, ctx: &DeliveryConn) -> DeliveryHostResponse {
    match serde_json::from_str::<DeliveryHostRequest>(line) {
        Ok(req) => process_delivery(req, ctx).await,
        Err(err) => DeliveryHostResponse::Error {
            message: err.to_string(),
        },
    }
}

async fn process_delivery(req: DeliveryHostRequest, ctx: &DeliveryConn) -> DeliveryHostResponse {
    match req {
        DeliveryHostRequest::Status => delivery_status(ctx),
        DeliveryHostRequest::Execute { command } => {
            map_execute(ctx.engine.dispatch(&command).await)
        }
        DeliveryHostRequest::Read { command } => match ctx.engine.read(command).await {
            Ok(data) => DeliveryHostResponse::ReadResult { data },
            Err(err) => DeliveryHostResponse::Error {
                message: err.to_string(),
            },
        },
        DeliveryHostRequest::InspectIntent { idempotency_key } => {
            map_intent(ctx.engine.inspect(&idempotency_key).await)
        }
        DeliveryHostRequest::Reconcile {
            intent_id,
            resolution,
        } => map_intent(ctx.engine.reconcile(&intent_id, resolution).await.map(Some)),
        DeliveryHostRequest::Shutdown => {
            host_log("delivery", "shutdown requested");
            let _ = ctx.stop.send(true);
            DeliveryHostResponse::Ok
        }
    }
}

fn delivery_status(ctx: &DeliveryConn) -> DeliveryHostResponse {
    DeliveryHostResponse::Status {
        status: ChannelHostStatus {
            role: HostRole::Delivery,
            pid: std::process::id(),
            protocol_version: CHANNEL_PROTOCOL_VERSION,
            generation: ctx.generation,
            connected_channels: 0,
            last_seq: 0,
            exe_path: ctx.exe_path.clone(),
            exe_stamp: ctx.exe_stamp.clone(),
        },
    }
}

fn map_execute(res: Result<workshop_core::DeliveryIntent>) -> DeliveryHostResponse {
    match res {
        Ok(intent) => DeliveryHostResponse::Intent {
            intent: Some(intent),
        },
        Err(ChannelError::UnknownOutcome { intent_id, reason }) => {
            DeliveryHostResponse::UnknownOutcome { intent_id, reason }
        }
        Err(err) => DeliveryHostResponse::Error {
            message: err.to_string(),
        },
    }
}

fn map_intent(res: Result<Option<workshop_core::DeliveryIntent>>) -> DeliveryHostResponse {
    match res {
        Ok(intent) => DeliveryHostResponse::Intent { intent },
        Err(err) => DeliveryHostResponse::Error {
            message: err.to_string(),
        },
    }
}
