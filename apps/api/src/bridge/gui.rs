use crate::*;
use std::collections::HashMap;
use tokio::{
    sync::{Mutex, mpsc, oneshot},
    time::{Duration, timeout},
};
use workshop_core::{
    GuiCommandRequest, GuiCommandResponse, GuiHello, GuiPeerInfo, GuiStatus, GuiWindow,
    normalize_platform,
};

fn matches_peer(connection: &Connection, session: &String, platform: &Option<String>) -> bool {
    connection.peer.session_id == *session
        && platform
            .as_ref()
            .is_none_or(|p| p == &connection.peer.platform)
}

struct Connection {
    id: u64,
    tx: mpsc::UnboundedSender<String>,
    close: oneshot::Sender<()>,
    peer: GuiPeerInfo,
}
fn find_peer<'a>(
    peers: &'a HashMap<(String, String), Connection>,
    session: &String,
    platform: &Option<String>,
) -> Option<&'a Connection> {
    peers.values().find(|v| matches_peer(v, session, platform))
}
fn command_error(response: GuiCommandResponse) -> String {
    response
        .error
        .unwrap_or_else(|| "gui command failed".into())
}
fn timeout_error() -> Failure {
    Failure(StatusCode::GATEWAY_TIMEOUT, "gui command timed out".into())
}
fn latest_peer<'a>(
    peers: &'a HashMap<(String, String), Connection>,
    platform: &Option<String>,
) -> Option<&'a Connection> {
    peers
        .values()
        .filter(|v| platform.as_ref().is_none_or(|p| p == &v.peer.platform))
        .max_by_key(|v| v.peer.connected_at)
}
#[derive(Default)]
struct State {
    next: u64,
    peers: HashMap<(String, String), Connection>,
    pending: HashMap<String, (u64, oneshot::Sender<GuiCommandResponse>)>,
}
#[derive(Default)]
pub struct Relay {
    inner: Mutex<State>,
}
impl Relay {
    pub async fn status(&self, platform: Option<String>) -> GuiStatus {
        let platform = platform.map(|v| normalize_platform(&v));
        let state = self.inner.lock().await;
        let peers = state
            .peers
            .values()
            .filter(|v| platform.as_ref().is_none_or(|p| p == &v.peer.platform))
            .map(|v| v.peer.clone())
            .collect::<Vec<_>>();
        GuiStatus {
            connected: !peers.is_empty(),
            platform,
            peers,
        }
    }
    pub async fn connect(
        &self,
        tx: mpsc::UnboundedSender<String>,
        hello: GuiHello,
    ) -> (u64, oneshot::Receiver<()>) {
        let (close, rx) = oneshot::channel();
        let mut state = self.inner.lock().await;
        state.next += 1;
        let id = state.next;
        let platform = normalize_platform(&hello.platform);
        let peer = GuiPeerInfo {
            session_id: hello.session_id.clone(),
            platform: platform.clone(),
            pid: hello.pid,
            app_version: hello.app_version,
            build_sha: hello.build_sha,
            capabilities: hello.capabilities,
            active_route: hello.active_route,
            windows: hello.windows,
            connected_at: Clock::now_utc(),
        };
        if let Some(old) = state
            .peers
            .remove(&(platform.clone(), hello.session_id.clone()))
        {
            let _ = old.close.send(());
            state.pending.retain(|_, (cid, _)| *cid != old.id);
        }
        state.peers.insert(
            (platform, hello.session_id),
            Connection {
                id,
                tx,
                close,
                peer,
            },
        );
        (id, rx)
    }
    pub async fn update(&self, id: u64, route: Option<String>, windows: Option<Vec<GuiWindow>>) {
        let mut state = self.inner.lock().await;
        if let Some(conn) = state.peers.values_mut().find(|v| v.id == id) {
            if route.is_some() {
                conn.peer.active_route = route;
            }
            if let Some(windows) = windows {
                conn.peer.windows = windows;
            }
        }
    }
    pub async fn disconnect(&self, id: u64) {
        let mut state = self.inner.lock().await;
        state.peers.retain(|_, v| v.id != id);
        state.pending.retain(|_, (cid, _)| *cid != id);
    }
    pub async fn complete(&self, response: GuiCommandResponse) {
        let mut state = self.inner.lock().await;
        if let Some((_, tx)) = state.pending.remove(&response.id) {
            let _ = tx.send(response);
        }
    }
    pub async fn execute(&self, request: GuiCommandRequest) -> Api<GuiCommandResponse> {
        if request.op == workshop_core::GuiCommandOp::Status {
            return Ok(GuiCommandResponse {
                id: String::new(),
                ok: true,
                data: Some(serde_json::to_value(self.status(request.platform).await).unwrap()),
                error: None,
            });
        }
        let platform = request.platform.as_deref().map(normalize_platform);
        let wait = request.timeout_ms.unwrap_or(5000).clamp(250, 30_000);
        let mut state = self.inner.lock().await;
        let connection = match request.session_id.as_ref() {
            Some(id) => find_peer(&state.peers, id, &platform),
            None => latest_peer(&state.peers, &platform),
        };
        let Some(connection) = connection else {
            return Err(Failure(StatusCode::SERVICE_UNAVAILABLE, serde_json::json!({"error":"gui_client_not_connected","platform":platform.unwrap_or_else(||"any".into()),"hint":"launch the native Workshop GUI client or run `workshop gui status`"}).to_string()));
        };
        let connection_id = connection.id;
        let sender = connection.tx.clone();
        let id = uuid::Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        state.pending.insert(id.clone(), (connection_id, tx));
        let mut payload = serde_json::to_value(request).unwrap();
        payload["id"] = serde_json::json!(id);
        if sender.send(payload.to_string()).is_err() {
            state.pending.remove(&id);
            return Err(StatusCode::SERVICE_UNAVAILABLE.into());
        }
        drop(state);
        let response = match timeout(Duration::from_millis(wait), rx).await {
            Ok(result) => result
                .map_err(|_| Failure(StatusCode::BAD_GATEWAY, "gui client disconnected".into()))?,
            Err(_) => {
                self.inner.lock().await.pending.remove(&id);
                return Err(timeout_error());
            }
        };
        if response.ok {
            Ok(response)
        } else {
            Err(Failure(
                StatusCode::UNPROCESSABLE_ENTITY,
                command_error(response),
            ))
        }
    }
}
#[derive(Debug)]
pub(crate) struct Incoming {
    pub(crate) kind: Option<String>,
    pub(crate) value: serde_json::Value,
}
pub(crate) fn decode(raw: &str) -> Option<Incoming> {
    let mut value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let kind = value.get("type").and_then(|v| v.as_str()).map(String::from);
    if let Some(object) = value.as_object_mut() {
        object.remove("type");
    }
    Some(Incoming { kind, value })
}
