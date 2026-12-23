use super::*;
pub mod browser;
pub mod gui;
use axum::{
    extract::ws::{Message, WebSocketUpgrade},
    response::sse::{Event, KeepAlive, Sse},
};
use futures_util::{Stream, StreamExt, stream::unfold};
use std::convert::Infallible;

struct Feed {
    app: App,
    mode: Mode,
    seq: i64,
    rx: broadcast::Receiver<EventEnvelope>,
    shutdown: tokio::sync::watch::Receiver<Option<crate::upgrade::Target>>,
    pending: std::vec::IntoIter<EventEnvelope>,
}
impl Feed {
    fn handle(
        &mut self,
        msg: std::result::Result<EventEnvelope, broadcast::error::RecvError>,
    ) -> Option<()> {
        match msg {
            Err(broadcast::error::RecvError::Closed) => None,
            Ok(e) if e.seq > self.seq => {
                self.pending = vec![e].into_iter();
                Some(())
            }
            _ => Some(()),
        }
    }
    async fn wait_next(&mut self) -> Option<()> {
        tokio::select! {
            _ = self.shutdown.changed() => None,
            msg = self.rx.recv() => self.handle(msg),
        }
    }
    async fn next(&mut self) -> Option<EventEnvelope> {
        loop {
            let db = self.app.db.lock().await;
            let scope = match &self.mode {
                Mode::Lease(_) => Some(self.mode.lease(&db).ok()??.group_id),
                Mode::Operator => None,
            };
            if self.pending.len() == 0 {
                self.pending = db.events_since(self.seq, 128).ok()?.into_iter();
            }
            drop(db);
            let Some(e) = self.pending.next() else {
                self.wait_next().await?;
                continue;
            };
            self.seq = e.seq;
            if let EventPayload::DaemonChanged(ref status) = e.payload
                && status.boot_id != self.app.upgrade.boot
            {
                continue;
            }
            if scope.is_none() || scope == e.group_id {
                return Some(e);
            }
        }
    }
}
fn feed(app: App, mode: Mode, q: Since) -> impl Stream<Item = EventEnvelope> {
    let state = Feed {
        rx: app.bus.subscribe(),
        shutdown: app.upgrade.subscribe_shutdown(),
        app,
        mode,
        seq: q.since_seq,
        pending: Vec::new().into_iter(),
    };
    unfold(state, |mut s| async move { Some((s.next().await?, s)) })
}
pub async fn stream(State(app): State<App>, mode: Mode, Query(q): Query<Since>) -> Response {
    let events = feed(app, mode, q)
        .map(|e| Ok::<_, Infallible>(Event::default().id(e.seq.to_string()).json_data(e).unwrap()));
    Sse::new(events)
        .keep_alive(KeepAlive::default())
        .into_response()
}
async fn serve_ws(mut socket: axum::extract::ws::WebSocket, app: App, mode: Mode, q: Since) {
    let mut shutdown = app.upgrade.subscribe_shutdown();
    let events = feed(app, mode, q);
    tokio::pin!(events);
    loop {
        let keep_open = tokio::select! {
            _ = shutdown.changed() => false,
            event = events.next() => match event {
                Some(e) => socket.send(Message::Text(json!(e).to_string().into())).await.is_ok(),
                None => false,
            },
            msg = socket.recv() => !matches!(msg, None | Some(Err(_) | Ok(Message::Close(_)))),
        };
        if !keep_open {
            break;
        }
    }
}
pub async fn events(
    State(app): State<App>,
    mode: Mode,
    Query(q): Query<Since>,
    ws: WebSocketUpgrade,
) -> Response {
    ws.on_upgrade(move |socket| serve_ws(socket, app, mode, q))
}
