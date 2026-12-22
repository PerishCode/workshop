use super::{
    DeliveryHostRequest, DeliveryHostResponse, authenticate, bind_host, socket_replaced, write_json,
};
use crate::{
    CHANNEL_PROTOCOL_VERSION, ChannelError, ChannelHostStatus, Result,
    auth::SessionAuth,
    build_http_client,
    delivery::{
        DeliveryEngine, DeliveryJournal, DeliveryTransport, FeishuDelivery, ImReader,
        TenantTokenCache,
    },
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
    let (stop_tx, mut stop_rx) = watch::channel(false);
    loop {
        tokio::select! {
            _ = stop_rx.changed() => if *stop_rx.borrow() { break; },
            accepted = binding.listener.accept() => {
                let (stream, _) = accepted?;
                spawn_delivery_conn(stream, &engine, &auth, &stop_tx, binding.uid, generation);
            }
            _ = tokio::time::sleep(std::time::Duration::from_secs(1)) => {
                if socket_replaced(&binding.socket, binding.inode) { break; }
            }
        }
    }
    Ok(())
}

fn spawn_delivery_conn(
    stream: UnixStream,
    engine: &DeliveryEngine,
    auth: &SessionAuth,
    stop: &watch::Sender<bool>,
    expected_uid: u32,
    generation: u64,
) {
    let ctx = DeliveryConn {
        engine: engine.clone(),
        auth: auth.clone(),
        stop: stop.clone(),
        expected_uid,
        generation,
    };
    tokio::spawn(async move {
        let _ = handle_delivery_conn(stream, ctx).await;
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
        DeliveryHostRequest::Status => delivery_status(ctx.generation),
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
            let _ = ctx.stop.send(true);
            DeliveryHostResponse::Ok
        }
    }
}

fn delivery_status(generation: u64) -> DeliveryHostResponse {
    DeliveryHostResponse::Status {
        status: ChannelHostStatus {
            role: HostRole::Delivery,
            pid: std::process::id(),
            protocol_version: CHANNEL_PROTOCOL_VERSION,
            generation,
            connected_channels: 0,
            last_seq: 0,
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
