use super::*;
use crate::bridge::browser::{CommandRequest, Incoming, decode_incoming};
use axum::{
    Json,
    extract::ws::{Message, WebSocket, WebSocketUpgrade},
    http::StatusCode,
};
use tokio::sync::{mpsc, oneshot};

async fn authorize_reader(app: &App, mode: &Mode) -> Api<()> {
    if matches!(mode, Mode::Lease(_)) {
        let db = app.db.lock().await;
        mode.lease(&db)?;
    }
    Ok(())
}

async fn handle_text(
    app: &App,
    raw: &str,
    tx: &mpsc::UnboundedSender<String>,
    conn_id: &mut Option<u64>,
    close_rx: &mut Option<oneshot::Receiver<()>>,
) {
    let Ok(msg) = decode_incoming(raw) else {
        return;
    };
    match msg {
        Incoming::Hello {
            extension_id,
            version,
            tabs,
        } => {
            if let Some(old) = conn_id.take() {
                app.browser.disconnect(old).await;
            }
            let (cid, rx) = app
                .browser
                .connect(tx.clone(), extension_id, version, tabs)
                .await;
            *conn_id = Some(cid);
            *close_rx = Some(rx);
        }
        Incoming::Tabs(tabs) => {
            if let Some(cid) = *conn_id {
                app.browser.update_tabs(cid, tabs).await;
            }
        }
        Incoming::Ping => {
            let _ = tx.send(json!({"type": "pong"}).to_string());
        }
        Incoming::Response(res) => app.browser.complete(res).await,
        Incoming::Ignore => {}
    }
}

async fn handle_ws(
    app: &App,
    msg: Message,
    tx: &mpsc::UnboundedSender<String>,
    conn_id: &mut Option<u64>,
    close_rx: &mut Option<oneshot::Receiver<()>>,
) -> bool {
    match msg {
        Message::Text(raw) => {
            handle_text(app, &raw, tx, conn_id, close_rx).await;
            true
        }
        Message::Close(_) => false,
        Message::Ping(_) | Message::Pong(_) | Message::Binary(_) => true,
    }
}

async fn send_outbound(socket: &mut WebSocket, outbound: Option<String>) -> bool {
    let Some(text) = outbound else {
        return false;
    };
    socket.send(Message::Text(text.into())).await.is_ok()
}

async fn recv_inbound(
    app: &App,
    incoming: Option<std::result::Result<Message, axum::Error>>,
    tx: &mpsc::UnboundedSender<String>,
    conn_id: &mut Option<u64>,
    close_rx: &mut Option<oneshot::Receiver<()>>,
) -> bool {
    let Some(Ok(msg)) = incoming else {
        return false;
    };
    handle_ws(app, msg, tx, conn_id, close_rx).await
}

async fn wait_close(rx: &mut Option<oneshot::Receiver<()>>) {
    match rx {
        Some(receiver) => {
            let _ = receiver.await;
        }
        None => std::future::pending().await,
    }
}

async fn serve(mut socket: WebSocket, app: App) {
    let mut shutdown = app.upgrade.subscribe_shutdown();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let mut conn_id: Option<u64> = None;
    let mut close_rx: Option<oneshot::Receiver<()>> = None;
    loop {
        let keep = tokio::select! {
            _ = shutdown.changed() => false,
            _ = wait_close(&mut close_rx) => false,
            outbound = rx.recv() => send_outbound(&mut socket, outbound).await,
            incoming = socket.recv() => recv_inbound(&app, incoming, &tx, &mut conn_id, &mut close_rx).await,
        };
        if !keep {
            break;
        }
    }
    let _ = socket.send(Message::Close(None)).await;
    if let Some(cid) = conn_id {
        app.browser.disconnect(cid).await;
    }
}

pub async fn stream(State(app): State<App>, mode: Mode, ws: WebSocketUpgrade) -> Api<Response> {
    mode.operator()?;
    Ok(ws.on_upgrade(move |socket| serve(socket, app)))
}

pub async fn status(State(app): State<App>, mode: Mode) -> Api {
    authorize_reader(&app, &mode).await?;
    let status = app.browser.status().await;
    Ok(Json(serde_json::to_value(status).unwrap()))
}

pub async fn command(State(app): State<App>, mode: Mode, Json(input): Json<CommandRequest>) -> Api {
    authorize_reader(&app, &mode).await?;
    let mutating = matches!(input.command.as_str(), "navigate" | "reload" | "act");
    let shared = input
        .profile
        .as_deref()
        .is_none_or(|profile| profile.trim().is_empty());
    if !matches!(mode, Mode::Operator) && mutating && shared && !input.hijack_operator_browser {
        return Err(Failure(
            StatusCode::FORBIDDEN,
            json!({
                "error": "operator_browser_hijack_blocked",
                "message": "Refused: agent processes cannot mutate the operator's shared browser (navigate/reload/act). Use an isolated Playwright instance or a managed profile via 'workshop browser profile' / '--profile <name>'. Pass --hijack-operator-browser only for explicit operator-approved debugging."
            }).to_string(),
        ));
    }
    app.browser.execute(input).await.map(Json)
}
