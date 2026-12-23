use super::*;
use axum::extract::{
    Query,
    ws::{Message, WebSocket, WebSocketUpgrade},
};
use serde::Deserialize;
use tokio::sync::{mpsc, oneshot};
use workshop_core::{GuiCommandResponse, GuiHello};

#[derive(Default, Deserialize)]
pub struct Filter {
    pub platform: Option<String>,
}

fn route(value: &serde_json::Value) -> Option<String> {
    value
        .get("active_route")
        .and_then(|v| v.as_str())
        .map(String::from)
}

fn windows(value: &serde_json::Value) -> Option<Vec<workshop_core::GuiWindow>> {
    value
        .get("windows")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
}
async fn complete(app: &App, value: serde_json::Value) {
    if let Ok(response) = serde_json::from_value::<GuiCommandResponse>(value) {
        app.gui.complete(response).await;
    }
}

async fn handle_text(
    app: &App,
    raw: &str,
    tx: &mpsc::UnboundedSender<String>,
    id: &mut Option<u64>,
    close: &mut Option<oneshot::Receiver<()>>,
) {
    let Some(value) = crate::bridge::gui::decode(raw) else {
        return;
    };
    match value.kind.as_deref().unwrap_or("") {
        "hello" => {
            let Ok(hello) = serde_json::from_value::<GuiHello>(value.value) else {
                return;
            };
            if let Some(old) = id.take() {
                app.gui.disconnect(old).await;
            }
            let (new_id, receiver) = app.gui.connect(tx.clone(), hello.clone()).await;
            *id = Some(new_id);
            *close = Some(receiver);
            let _ = tx
                .send(serde_json::json!({"type":"ack","session_id":hello.session_id}).to_string());
        }
        "update" | "heartbeat" | "windows" => {
            if let Some(current) = *id {
                let route = route(&value.value);
                let windows = windows(&value.value);
                app.gui.update(current, route, windows).await;
            }
        }
        "ping" => {
            let _ = tx.send(serde_json::json!({"type":"pong"}).to_string());
        }
        "response" => {
            if let Ok(response) = serde_json::from_value::<GuiCommandResponse>(value.value) {
                app.gui.complete(response).await;
            }
        }
        _ => {
            if value.value.get("id").is_some() {
                complete(app, value.value).await;
            }
        }
    }
}

async fn handle_message(
    app: &App,
    message: Message,
    tx: &mpsc::UnboundedSender<String>,
    id: &mut Option<u64>,
    close: &mut Option<oneshot::Receiver<()>>,
) -> bool {
    match message {
        Message::Text(raw) => {
            handle_text(app, &raw, tx, id, close).await;
            true
        }
        Message::Ping(payload) => {
            let _ = tx.send(serde_json::json!({"type":"pong"}).to_string());
            let _ = payload;
            true
        }
        Message::Pong(_) | Message::Binary(_) => true,
        Message::Close(_) => false,
    }
}

async fn wait_close(close: &mut Option<oneshot::Receiver<()>>) {
    match close {
        Some(receiver) => {
            let _ = receiver.await;
        }
        None => std::future::pending().await,
    }
}

async fn serve(mut socket: WebSocket, app: App) {
    let mut shutdown = app.upgrade.subscribe_shutdown();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let mut id = None;
    let mut close = None;
    loop {
        let keep = tokio::select! {
            _ = shutdown.changed() => false,
            _ = wait_close(&mut close) => false,
            outbound = rx.recv() => match outbound { Some(text) => socket.send(Message::Text(text.into())).await.is_ok(), None => false },
            incoming = socket.recv() => match incoming { Some(Ok(message)) => handle_message(&app, message, &tx, &mut id, &mut close).await, _ => false },
        };
        if !keep {
            break;
        }
    }
    if let Some(current) = id {
        app.gui.disconnect(current).await;
    }
    let _ = socket.send(Message::Close(None)).await;
}

pub async fn stream(State(app): State<App>, mode: Mode, ws: WebSocketUpgrade) -> Api<Response> {
    mode.operator()?;
    Ok(ws.on_upgrade(move |socket| serve(socket, app)))
}
pub async fn status(State(app): State<App>, mode: Mode, Query(query): Query<Filter>) -> Api {
    if matches!(mode, Mode::Lease(_)) {
        let db = app.db.lock().await;
        mode.lease(&db)?;
    }
    Ok(Json(
        serde_json::to_value(app.gui.status(query.platform).await).unwrap(),
    ))
}
pub async fn command(
    State(app): State<App>,
    mode: Mode,
    Json(request): Json<workshop_core::GuiCommandRequest>,
) -> Api {
    if matches!(mode, Mode::Lease(_)) {
        let db = app.db.lock().await;
        mode.lease(&db)?;
    }
    app.gui
        .execute(request)
        .await
        .map(|v| Json(serde_json::to_value(v).unwrap()))
}
