use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tokio::{
    sync::{Mutex, mpsc, oneshot},
    time::{Duration, timeout},
};

const DISCONNECTED: &str =
    "chrome extension not connected; load ~/.local/state/workshop/embeds/chrome";
const COMMANDS: &[&str] = &[
    "tabs",
    "dom",
    "console",
    "network",
    "screenshot",
    "navigate",
    "reload",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Tab {
    pub id: i64,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub connected: bool,
    pub extension_version: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub connected_at: Option<Clock>,
    pub tabs: Vec<Tab>,
}

#[derive(Debug, Deserialize)]
pub struct CommandRequest {
    pub command: String,
    pub tab_id: Option<i64>,
    pub url: Option<String>,
    pub selector: Option<String>,
    pub max_chars: Option<usize>,
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub hijack_operator_browser: bool,
}

#[derive(Debug, Serialize)]
struct WireRequest {
    id: String,
    command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    tab_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    selector: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_chars: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct WireResponse {
    pub id: String,
    pub ok: bool,
    #[serde(default)]
    pub data: Option<Value>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct HelloPayload {
    #[serde(default)]
    extension_id: Option<String>,
    version: String,
    #[serde(default)]
    tabs: Vec<Tab>,
}

pub enum Incoming {
    Hello {
        extension_id: Option<String>,
        version: String,
        tabs: Vec<Tab>,
    },
    Tabs(Vec<Tab>),
    Ping,
    Response(WireResponse),
    Ignore,
}

fn extract_tabs(value: &Value) -> Option<Vec<Tab>> {
    if let Some(arr) = value.as_array() {
        return serde_json::from_value(Value::Array(arr.clone())).ok();
    }
    let arr = value.get("tabs")?.as_array()?;
    serde_json::from_value(Value::Array(arr.clone())).ok()
}

fn decode_hello(payload: &Value) -> std::result::Result<Incoming, String> {
    let hello: HelloPayload = serde_json::from_value(payload.clone()).map_err(|e| e.to_string())?;
    Ok(Incoming::Hello {
        extension_id: hello.extension_id,
        version: hello.version,
        tabs: hello.tabs,
    })
}

fn decode_typed(kind: &str, payload: &Value) -> std::result::Result<Incoming, String> {
    match kind {
        "hello" => decode_hello(payload),
        "tabs" | "heartbeat" => Ok(extract_tabs(payload)
            .map(Incoming::Tabs)
            .unwrap_or(Incoming::Ignore)),
        "ping" => Ok(Incoming::Ping),
        "pong" => Ok(Incoming::Ignore),
        "response" => {
            let res: WireResponse =
                serde_json::from_value(payload.clone()).map_err(|e| e.to_string())?;
            Ok(Incoming::Response(res))
        }
        _ => Ok(Incoming::Ignore),
    }
}

pub fn decode_incoming(raw: &str) -> std::result::Result<Incoming, String> {
    let value: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    if let Some(kind) = value.get("type").and_then(Value::as_str) {
        if kind == "response" && value.get("id").is_some() && value.get("ok").is_some() {
            return decode_typed(kind, &value);
        }
        let payload = value.get("data").unwrap_or(&value);
        return decode_typed(kind, payload);
    }
    if let Some(hello) = value.get("hello") {
        return decode_hello(hello);
    }
    if let Some(resp) = value.get("response") {
        let res: WireResponse = serde_json::from_value(resp.clone()).map_err(|e| e.to_string())?;
        return Ok(Incoming::Response(res));
    }
    if value.get("ping").is_some() {
        return Ok(Incoming::Ping);
    }
    if value.get("id").is_some() && value.get("ok").is_some() {
        let res: WireResponse = serde_json::from_value(value).map_err(|e| e.to_string())?;
        return Ok(Incoming::Response(res));
    }
    if let Some(tabs) = extract_tabs(&value) {
        return Ok(Incoming::Tabs(tabs));
    }
    Ok(Incoming::Ignore)
}

fn validate(req: &CommandRequest) -> Api<u64> {
    if !COMMANDS.contains(&req.command.as_str()) {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            format!("unsupported browser command: {}", req.command),
        ));
    }
    if req.command == "navigate" && req.url.as_deref().is_none_or(|u| u.trim().is_empty()) {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "navigate command requires url".into(),
        ));
    }
    let Some(ms) = req.timeout_ms else {
        return Ok(15_000);
    };
    if ms == 0 {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "timeout_ms must be greater than 0".into(),
        ));
    }
    Ok(ms.min(120_000))
}

struct Connection {
    conn_id: u64,
    tx: mpsc::UnboundedSender<String>,
    close: oneshot::Sender<()>,
    version: String,
    connected_at: Clock,
    tabs: Vec<Tab>,
}

#[derive(Default)]
struct State {
    next_conn: u64,
    active: Option<Connection>,
    pending: HashMap<String, (u64, oneshot::Sender<WireResponse>)>,
}

#[derive(Default)]
pub struct Relay {
    inner: Mutex<State>,
}

impl Relay {
    pub async fn status(&self) -> Status {
        let state = self.inner.lock().await;
        let Some(conn) = &state.active else {
            return Status {
                connected: false,
                extension_version: None,
                connected_at: None,
                tabs: Vec::new(),
            };
        };
        Status {
            connected: true,
            extension_version: Some(conn.version.clone()),
            connected_at: Some(conn.connected_at),
            tabs: conn.tabs.clone(),
        }
    }

    pub async fn connect(
        &self,
        tx: mpsc::UnboundedSender<String>,
        extension_id: Option<String>,
        version: String,
        tabs: Vec<Tab>,
    ) -> (u64, oneshot::Receiver<()>) {
        let _ = extension_id;
        let (close, close_rx) = oneshot::channel();
        let mut state = self.inner.lock().await;
        state.next_conn += 1;
        let conn_id = state.next_conn;
        if let Some(prev) = state.active.take() {
            state.pending.retain(|_, (cid, _)| *cid != prev.conn_id);
            let _ = prev.close.send(());
        }
        state.active = Some(Connection {
            conn_id,
            tx,
            close,
            version,
            connected_at: Clock::now_utc(),
            tabs,
        });
        (conn_id, close_rx)
    }

    pub async fn update_tabs(&self, conn_id: u64, tabs: Vec<Tab>) {
        let mut state = self.inner.lock().await;
        if let Some(conn) = &mut state.active
            && conn.conn_id == conn_id
        {
            conn.tabs = tabs;
        }
    }

    pub async fn complete(&self, response: WireResponse) {
        let mut state = self.inner.lock().await;
        if let Some((_, sender)) = state.pending.remove(&response.id) {
            let _ = sender.send(response);
        }
    }

    pub async fn disconnect(&self, conn_id: u64) {
        let mut state = self.inner.lock().await;
        let matches = state
            .active
            .as_ref()
            .is_some_and(|conn| conn.conn_id == conn_id);
        if matches {
            state.active = None;
        }
        state.pending.retain(|_, (cid, _)| *cid != conn_id);
    }

    async fn dispatch(
        &self,
        id: &str,
        wire: &WireRequest,
        resp_tx: oneshot::Sender<WireResponse>,
    ) -> Api<u64> {
        let mut state = self.inner.lock().await;
        let Some(conn) = &state.active else {
            return Err(Failure(
                StatusCode::SERVICE_UNAVAILABLE,
                DISCONNECTED.into(),
            ));
        };
        let conn_id = conn.conn_id;
        let tx = conn.tx.clone();
        state.pending.insert(id.to_string(), (conn_id, resp_tx));
        drop(state);
        let frame = json!({"type": "request", "data": wire}).to_string();
        if tx.send(frame).is_err() {
            self.inner.lock().await.pending.remove(id);
            return Err(Failure(
                StatusCode::SERVICE_UNAVAILABLE,
                DISCONNECTED.into(),
            ));
        }
        Ok(conn_id)
    }

    async fn await_reply(
        &self,
        id: &str,
        command: &str,
        wait_ms: u64,
        resp_rx: oneshot::Receiver<WireResponse>,
    ) -> Api<WireResponse> {
        match timeout(Duration::from_millis(wait_ms), resp_rx).await {
            Err(_) => {
                self.inner.lock().await.pending.remove(id);
                let msg = format!("browser command '{command}' timed out after {wait_ms}ms");
                Err(Failure(StatusCode::GATEWAY_TIMEOUT, msg))
            }
            Ok(Err(_)) => Err(Failure(
                StatusCode::SERVICE_UNAVAILABLE,
                DISCONNECTED.into(),
            )),
            Ok(Ok(reply)) => Ok(reply),
        }
    }

    pub async fn execute(&self, req: CommandRequest) -> Api<Value> {
        let wait_ms = validate(&req)?;
        let id = uuid::Uuid::now_v7().to_string();
        let (resp_tx, resp_rx) = oneshot::channel();
        let wire = WireRequest {
            id: id.clone(),
            command: req.command.clone(),
            tab_id: req.tab_id,
            url: req.url,
            selector: req.selector,
            max_chars: req.max_chars,
        };
        let conn_id = self.dispatch(&id, &wire, resp_tx).await?;
        let reply = self
            .await_reply(&id, &req.command, wait_ms, resp_rx)
            .await?;
        if !reply.ok {
            let msg = reply
                .error
                .unwrap_or_else(|| "browser command failed".into());
            return Err(Failure(StatusCode::BAD_GATEWAY, msg));
        }
        let data = reply.data.unwrap_or(Value::Null);
        if req.command == "tabs"
            && let Some(tabs) = extract_tabs(&data)
        {
            self.update_tabs(conn_id, tabs).await;
        }
        Ok(json!({ "ok": true, "data": data }))
    }
}
