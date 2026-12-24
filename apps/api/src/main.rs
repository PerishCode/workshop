mod auth;
mod bridge;
mod config;
mod inbox;
mod pump;
mod routes;
mod server;
mod upgrade;
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc, time::Duration};
use time::OffsetDateTime as Clock;
use tokio::sync::{Mutex, OwnedMutexGuard, broadcast};
use workshop_core::*;
use workshop_store::Store;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
type App = Arc<Context>;
struct Context {
    config: config::Config,
    db: Mutex<Store>,
    prompts: Mutex<HashMap<LeaseId, Arc<Mutex<()>>>>,
    operations: Mutex<HashMap<AgentId, Arc<Mutex<()>>>>,
    inbox: inbox::Inbox,
    bus: broadcast::Sender<EventEnvelope>,
    bridge: bridge::Runtime,
    browser: bridge::browser::Relay,
    gui: bridge::gui::Relay,
    upgrade: upgrade::Upgrade,
    quota: Arc<routes::dashboard::quota::QuotaCache>,
    read_limit: Arc<routes::channel::im::ReadLimiter>,
}
impl Context {
    async fn prompt_lock(&self, id: LeaseId) -> OwnedMutexGuard<()> {
        let lock = {
            let mut prompts = self.prompts.lock().await;
            prompts.retain(|_, v| Arc::strong_count(v) > 1);
            prompts.entry(id).or_default().clone()
        };
        lock.lock_owned().await
    }
    async fn operation(&self, id: AgentId) -> Api<OwnedMutexGuard<()>> {
        let lock = {
            let mut operations = self.operations.lock().await;
            operations.retain(|_, lock| Arc::strong_count(lock) > 1);
            operations.entry(id).or_default().clone()
        };
        let Ok(guard) = tokio::time::timeout(Duration::from_millis(1500), lock.lock_owned()).await
        else {
            return Err(Failure(
                StatusCode::CONFLICT,
                "agent operation already in progress".into(),
            ));
        };
        Ok(guard)
    }
    fn emit(&self, db: &Store, id: Option<GroupId>, payload: EventPayload) -> Api<()> {
        let _ = self.bus.send(db.append_event(id, payload)?);
        Ok(())
    }
}
type Api<T = Json<Value>> = std::result::Result<T, Failure>;
#[derive(Debug)]
pub struct Failure(StatusCode, String);
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let body =
            serde_json::from_str::<Value>(&self.1).unwrap_or_else(|_| json!({"error": self.1}));
        let mut response = (self.0, Json(body.clone())).into_response();
        if self.0 == StatusCode::TOO_MANY_REQUESTS
            && let Some(secs) = body.get("retry_after_secs").and_then(Value::as_u64)
            && let Ok(val) = axum::http::HeaderValue::from_str(&secs.to_string())
        {
            response
                .headers_mut()
                .insert(axum::http::header::RETRY_AFTER, val);
        }
        response
    }
}
impl From<StatusCode> for Failure {
    fn from(s: StatusCode) -> Self {
        Self(s, s.to_string())
    }
}
impl From<workshop_store::Error> for Failure {
    fn from(e: workshop_store::Error) -> Self {
        match e {
            workshop_store::Error::Domain(_) | workshop_store::Error::Conflict => {
                Self(StatusCode::CONFLICT, e.to_string())
            }
            _ => Self::store(e),
        }
    }
}
impl Failure {
    fn store(e: workshop_store::Error) -> Self {
        eprintln!("[api] 500 store error: {e}");
        Self(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("store error: {e}"),
        )
    }
}
fn run_host_cli() -> Result<()> {
    let mut dir = std::env::var_os("WORKSHOP_STATE_DIR").map(std::path::PathBuf::from);
    let mut mode = std::env::var("WORKSHOP_RUNTIME_MODE").unwrap_or_else(|_| "live".into());
    let mut socket = None;
    let mut pid = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--runtime-host" {
            continue;
        }
        let (key, value) = match arg.split_once('=') {
            Some((k, v)) => (k, v.to_owned()),
            None => (arg.as_str(), args.next().ok_or("missing argument")?),
        };
        match key {
            "--state-dir" => dir = Some(value.into()),
            "--runtime-mode" => mode = value,
            "--socket" | "--socket-path" => socket = Some(std::path::PathBuf::from(value)),
            "--pid" | "--pid-path" => pid = Some(std::path::PathBuf::from(value)),
            _ => return Err(format!("unknown host argument {key}").into()),
        }
    }
    let dir = dir
        .or_else(|| std::env::home_dir().map(|h| h.join(".local/state/workshop")))
        .ok_or("missing state directory")?;
    let sock = socket.unwrap_or_else(|| dir.join("runtime.sock"));
    let pid_file = pid.unwrap_or_else(|| sock.with_extension("pid"));
    let sup_mode = match mode.as_str() {
        "live" => workshop_runtime::SupervisorMode::Live,
        "stub" => workshop_runtime::SupervisorMode::Stub,
        _ => return Err("invalid runtime mode".into()),
    };
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(workshop_runtime::supervisor::host::run_host(
        sock, pid_file, sup_mode,
    ))?;
    Ok(())
}
fn main() -> Result<()> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if raw_args.iter().any(|arg| arg == "--print-protocol-version") {
        println!("{}", workshop_runtime::PROTOCOL_VERSION);
        return Ok(());
    }
    if raw_args.iter().any(|arg| arg == "--channel-host") {
        return bridge::channel::run_host_cli();
    }
    if raw_args.iter().any(|arg| arg == "--runtime-host") {
        return run_host_cli();
    }
    let runtime = tokio::runtime::Runtime::new()?;
    let outcome = runtime.block_on(async { server::run(config::Config::parse()?).await })?;
    #[cfg(unix)]
    if let server::RunOutcome::Upgrade(target) = outcome {
        use std::os::unix::process::CommandExt;
        let error = std::process::Command::new(&target.exe)
            .args(std::env::args_os().skip(1))
            .exec();
        return Err(error.into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::RuntimeBridge;
    use axum::extract::{Path, State};
    use std::{fs, net::SocketAddrV4, os::unix::fs::PermissionsExt, path::PathBuf};
    fn test_app(dir: &std::path::Path, codex: Option<PathBuf>) -> App {
        let runtime = codex.map(|bin| config::Settings {
            codex: bin.clone(),
            agy: bin.clone(),
            pi: bin.clone(),
            workshop: bin,
            url: Some("https://127.0.0.1:1".into()),
        });
        let mut cfg = config::Config {
            runtime,
            dir: dir.to_path_buf(),
            bind: "127.0.0.1:0".parse::<SocketAddrV4>().unwrap(),
            host: "localhost".into(),
            web: None,
            inbox_timeout: Duration::from_secs(60),
        };
        let bridge = bridge::Runtime::new(&mut cfg);
        let upgrade = upgrade::Upgrade::new(&cfg);
        Arc::new(Context {
            config: cfg,
            db: Mutex::new(Store::open(dir.join("state")).unwrap()),
            prompts: Default::default(),
            operations: Default::default(),
            inbox: Default::default(),
            bus: broadcast::channel(64).0,
            bridge,
            browser: Default::default(),
            gui: Default::default(),
            upgrade,
            quota: Default::default(),
            read_limit: Default::default(),
        })
    }
    fn seed_agent(db: &mut Store, with_lease: bool) -> (GroupId, Agent, Option<LeaseId>) {
        let now = "2026-01-01T00:00:00Z";
        let gid = GroupId::new();
        let group: Group = serde_json::from_value(json!({
            "id": gid, "title": "Test", "status": "active",
            "created_at": now, "updated_at": now
        }))
        .unwrap();
        db.create_group(&group).unwrap();
        let mut agent: Agent = serde_json::from_value(json!({
            "id": AgentId::new(), "group_id": gid, "name": "Worker",
            "tags": [SYSTEM_WORKER], "harness": "codex", "tier": "standard",
            "model": "mock", "effort": "medium", "turn_state": "queued",
            "created_at": now
        }))
        .unwrap();
        db.create_agent(&agent).unwrap();
        if !with_lease {
            return (gid, agent, None);
        }
        let lid = LeaseId::new();
        let lease: Lease = serde_json::from_value(json!({
            "id": lid, "agent_id": agent.id, "group_id": gid, "generation": 1,
            "harness": "codex", "model": "mock", "token_hash": "digest",
            "active": true, "started_at": now, "ended_at": null
        }))
        .unwrap();
        db.issue_lease(lease).unwrap();
        agent.active_lease = Some(lid);
        (gid, agent, Some(lid))
    }
    #[tokio::test]
    async fn operation_serializes_concurrent_calls_within_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path(), None);
        let aid = AgentId::new();
        let guard = app.operation(aid).await.unwrap();
        let holder = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            drop(guard);
        });
        let second = app.operation(aid).await;
        assert!(second.is_ok());
        holder.await.unwrap();
    }

    #[tokio::test]
    async fn pump_retire_is_idempotent_for_deactivated_lease() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path(), None);
        let lid = {
            let mut db = app.db.lock().await;
            let (_, _, lid) = seed_agent(&mut db, true);
            lid.unwrap()
        };
        let mut db = app.db.lock().await;
        pump::retire(&app, &mut db, lid, false).unwrap();
        pump::retire(&app, &mut db, lid, false).unwrap();
        assert!(!db.get_lease(lid).unwrap().unwrap().active);
    }

    #[tokio::test]
    async fn deliver_prompt_returns_bad_gateway_when_lease_deactivated_mid_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path(), None);
        let (gid, aid, lid) = {
            let mut db = app.db.lock().await;
            let (gid, agent, lid) = seed_agent(&mut db, true);
            (gid, agent.id, lid.unwrap())
        };
        let prompt_guard = app.prompt_lock(lid).await;
        let db_guard = app.db.lock().await;
        let delivery = routes::agent::Delivery {
            wire: "hello".into(),
            display: "hello".into(),
            origin: TurnOrigin::Human,
            source_label: Some("Operator".into()),
            source_ref: None,
            trigger_task_id: None,
            steer: false,
        };
        let app2 = app.clone();
        let task =
            tokio::spawn(
                async move { routes::agent::deliver_prompt(&app2, gid, aid, delivery).await },
            );
        tokio::task::yield_now().await;
        drop(db_guard);
        tokio::time::sleep(Duration::from_millis(30)).await;
        {
            let mut db = app.db.lock().await;
            pump::retire(&app, &mut db, lid, false).unwrap();
        }
        drop(prompt_guard);
        let err = task.await.unwrap().unwrap_err();
        assert_eq!(err.0, StatusCode::BAD_GATEWAY);
    }

    const CANCEL_MOCK: &str = r#"#!/usr/bin/env python3
import json, pathlib, time
def read():
    return json.loads(input())
def reply(msg, **result):
    print(json.dumps(dict(jsonrpc="2.0", id=msg["id"], result=result)), flush=True)
def notify(method, **params):
    print(json.dumps(dict(jsonrpc="2.0", method=method, params=params)), flush=True)
reply(read())
read()
reply(read(), thread=dict(id="thread"))
while True:
    msg = read()
    m = msg.get("method")
    if m == "turn/start":
        reply(msg, turn=dict(id="t1"))
        notify("turn/started", turn=dict(id="t1"))
        pathlib.Path("started").touch()
    elif m == "turn/interrupt":
        pathlib.Path("cancelling").touch()
        while not pathlib.Path("release_cancel").exists():
            time.sleep(0.02)
        notify("turn/completed", turn=dict(id="t1", status="interrupted"))
"#;

    #[tokio::test]
    async fn cancel_succeeds_when_lease_deactivated_in_flight() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let bin = root.join("mock-codex");
        fs::write(&bin, CANCEL_MOCK).unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
        let app = test_app(&root, Some(bin));
        let (gid, mut agent, _) = {
            let mut db = app.db.lock().await;
            seed_agent(&mut db, false)
        };
        agent.cwd = Some(root.clone());
        let bound = routes::agent::bind_resume(&app, agent, None).await.unwrap();
        let aid = bound.agent.id;
        let lid = bound.lease.id;
        let delivery = routes::agent::Delivery {
            wire: "work".into(),
            display: "work".into(),
            origin: TurnOrigin::Human,
            source_label: Some("Operator".into()),
            source_ref: None,
            trigger_task_id: None,
            steer: false,
        };
        routes::agent::deliver_prompt(&app, gid, aid, delivery)
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            while !root.join("started").exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let app2 = app.clone();
        let task = tokio::spawn(async move {
            routes::agent::cancel(State(app2), auth::Mode::Operator, Path((gid, aid))).await
        });
        tokio::time::timeout(Duration::from_secs(5), async {
            while !root.join("cancelling").exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        {
            let mut db = app.db.lock().await;
            pump::retire(&app, &mut db, lid, false).unwrap();
        }
        fs::write(root.join("release_cancel"), "go").unwrap();
        let res = task.await.unwrap();
        assert!(res.is_ok());
        let _ = app.bridge.stop_agent(&bound.agent).await;
    }

    async fn wait_started(app: &App, aid: AgentId) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while tokio::time::Instant::now() < deadline {
            let state = app
                .db
                .lock()
                .await
                .get_agent(aid)
                .unwrap()
                .unwrap()
                .turn_state;
            if state == TurnState::Started {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("agent did not reach Started state");
    }

    #[tokio::test]
    async fn pump_lanes_do_not_block_across_leases() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path(), None);
        let ((_, agent_a, lid_a), (_, agent_b, lid_b)) = {
            let mut db = app.db.lock().await;
            (seed_agent(&mut db, true), seed_agent(&mut db, true))
        };
        let (lid_a, lid_b) = (lid_a.unwrap(), lid_b.unwrap());
        let (tx, rx) = broadcast::channel(16);
        let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
        let runner = tokio::spawn(pump::run(app.clone(), rx, stop_rx));
        let guard_a = app.prompt_lock(lid_a).await;
        tx.send(workshop_runtime::RuntimeEvent::TurnState {
            agent_id: agent_a.id,
            lease_id: lid_a,
            state: TurnState::Started,
        })
        .unwrap();
        tx.send(workshop_runtime::RuntimeEvent::TurnState {
            agent_id: agent_b.id,
            lease_id: lid_b,
            state: TurnState::Started,
        })
        .unwrap();
        wait_started(&app, agent_b.id).await;
        assert_eq!(
            app.db
                .lock()
                .await
                .get_agent(agent_a.id)
                .unwrap()
                .unwrap()
                .turn_state,
            TurnState::Queued
        );
        drop(guard_a);
        let _ = stop_tx.send(true);
        runner.await.unwrap();
    }

    #[tokio::test]
    async fn empty_queued_agents_converge_to_completed_while_real_queue_persists() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path(), None);
        let (leased, detached, queued) = {
            let mut db = app.db.lock().await;
            let (_, a, _) = seed_agent(&mut db, true);
            let (_, b, _) = seed_agent(&mut db, false);
            let (gid, c, _) = seed_agent(&mut db, true);
            (a.id, b.id, (gid, c.id))
        };
        app.inbox.enqueue(
            queued.1,
            inbox::Item {
                group_id: queued.0,
                seq: 1,
                author: "Leader".into(),
                body: "work".into(),
                queued_at: std::time::Instant::now(),
                task: None,
            },
            vec![],
        );
        let mut rx = app.bus.subscribe();
        inbox::flush(&app, leased).await;
        let state = app.db.lock().await.get_agent(leased).unwrap().unwrap();
        assert_eq!(state.turn_state, TurnState::Completed);
        let event = rx.try_recv().unwrap();
        assert!(matches!(
            event.payload,
            EventPayload::AgentChanged(ref a)
                if a.id == leased && a.turn_state == TurnState::Completed
        ));
        inbox::settle_empty_queued(&app, queued.1).await;
        let state = app.db.lock().await.get_agent(queued.1).unwrap().unwrap();
        assert_eq!(state.turn_state, TurnState::Queued);
        upgrade::recover(app.clone(), None).await;
        let state = app.db.lock().await.get_agent(detached).unwrap().unwrap();
        assert_eq!(state.turn_state, TurnState::Completed);
    }
}
