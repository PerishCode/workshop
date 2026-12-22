pub use reqwest::{Certificate, Client, RequestBuilder};
pub use serde_json::{Value, json};
pub use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, SystemTime},
};

pub struct Process(pub Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = Command::new("kill")
            .args(["-TERM", &self.0.id().to_string()])
            .status();
        for _ in 0..25 {
            if let Ok(Some(_)) = self.0.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub struct Env {
    _dir: tempfile::TempDir,
    pub root: PathBuf,
    pub state: PathBuf,
    pub exe: PathBuf,
    pub origin: String,
    pub client: Client,
    pub api: String,
    pub _daemon: Process,
}

impl Drop for Env {
    fn drop(&mut self) {
        let Ok(entries) = fs::read_dir(&self.state) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !(name.starts_with("runtime") && name.ends_with(".pid")) {
                continue;
            }
            let Ok(raw) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let pid = raw.trim();
            if !pid.is_empty() {
                let _ = Command::new("kill").args(["-TERM", pid]).status();
            }
        }
    }
}

pub fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

pub fn copy_exe(dest: &Path, bump_secs: u64) {
    let tmp = dest.with_extension("tmp");
    fs::copy(env!("CARGO_BIN_EXE_workshopd"), &tmp).unwrap();
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o700)).unwrap();
    let file = fs::File::options().write(true).open(&tmp).unwrap();
    file.set_modified(SystemTime::now() + Duration::from_secs(bump_secs))
        .unwrap();
    drop(file);
    fs::rename(&tmp, dest).unwrap();
}

pub async fn send(req: RequestBuilder, status: u16) -> Value {
    let reply = req.send().await.unwrap();
    let code = reply.status().as_u16();
    let data = reply.text().await.unwrap();
    assert_eq!(code, status, "{data}");
    if status >= 400 {
        return Value::Null;
    }
    serde_json::from_str(&data).unwrap()
}

fn parse_event(line: &[u8], kind: &str) -> Option<Value> {
    let data = line.strip_prefix(b"data:")?;
    let event: Value = serde_json::from_slice(data).unwrap();
    (event["payload"]["type"] == kind).then(|| event["payload"]["data"].clone())
}

pub struct Feed(pub reqwest::Response, pub Vec<u8>);

impl Feed {
    pub async fn next(&mut self, kind: &str) -> Value {
        loop {
            let Some(n) = self.1.iter().position(|b| *b == b'\n') else {
                let chunk = self.0.chunk().await.unwrap().unwrap();
                self.1.extend(chunk);
                continue;
            };
            let line: Vec<_> = self.1.drain(..=n).collect();
            if let Some(value) = parse_event(&line, kind) {
                return value;
            }
        }
    }
}

pub const SCRIPT: &str = r#"#!/usr/bin/env python3
import json, os, pathlib, sys, time
args = sys.argv[1:]
root = pathlib.Path(os.environ["MOCK_ROOT"])
def read(method=None):
    line = sys.stdin.readline()
    if not line: sys.exit(0)
    data = json.loads(line)
    if method: assert data["method"] == method, (method, data)
    return data
def send(**data): print(json.dumps(dict(jsonrpc="2.0", **data)), flush=True)
def reply(msg, **result): send(id=msg["id"], result=result)
def notify(method, **params): send(method=method, params=params)
def log_event(name):
    with open(root / "calls.log", "a") as fh: fh.write(name + "\n")
reply(read("initialize"))
if args[0] == "app-server":
    read("initialized")
    msg = read()
    if msg["method"] == "thread/resume":
        log_event("codex:resume:" + msg["params"]["threadId"])
        if (root / "fail_resume").exists():
            send(id=msg["id"], error={"code": -32000, "message": "resume failed"})
            sys.exit(1)
        reply(msg, thread=dict(id=msg["params"]["threadId"]))
    else:
        assert msg["method"] == "thread/start"
        log_event("codex:start")
        reply(msg, thread=dict(id="codex-thread-1"))
    while True:
        req = read()
        if req["method"] != "turn/start": continue
        text = req["params"]["input"][0]["text"]
        log_event("codex:prompt:" + text)
        reply(req, turn=dict(id="t1"))
        notify("turn/started", turn=dict(id="t1"))
        if text == "hold":
            (root / "codex_busy").touch()
            while not (root / "codex_release").exists(): time.sleep(0.02)
        notify("item/agentMessage/delta", delta="codex:" + text)
        notify("turn/completed", turn=dict(id="t1", status="completed"))
else:
    msg = read()
    if msg["method"] == "session/load":
        log_event("agy:load:" + msg["params"]["sessionId"])
        reply(msg, sessionId=msg["params"]["sessionId"])
    else:
        assert msg["method"] == "session/new"
        log_event("agy:new")
        reply(msg, sessionId="agy-session-1")
    reply(read("session/set_model"))
    while True:
        req = read()
        if req["method"] != "session/prompt": continue
        text = req["params"]["prompt"][0]["text"]
        log_event("agy:prompt:" + text)
        notify("session/update", sessionId="agy-session-1", update=dict(sessionUpdate="agent_message_chunk", content=dict(type="text", text="agy:" + text)))
        reply(req, stopReason="end_turn")
"#;

pub fn spawn_daemon(
    exe: &Path,
    state: &Path,
    web: Option<&Path>,
    port: u16,
    root: &Path,
) -> (Process, String) {
    let mut cmd = Command::new(exe);
    for key in ["WORKSHOP_CODEX_BIN", "WORKSHOP_AGY_BIN"] {
        cmd.env(key, root.join(key));
    }
    if let Some(web_dir) = web {
        cmd.arg("--web-dir").arg(web_dir);
    } else {
        cmd.env_remove("WORKSHOP_WEB_DIR");
    }
    let mut child = cmd
        .env("WORKSHOP_RUNTIME_MODE", "live")
        .env("WORKSHOP_UPGRADE_WATCH_MS", "100")
        .env("MOCK_ROOT", root)
        .env_remove("WORKSHOP_API_URL")
        .arg("--state-dir")
        .arg(state)
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut origin = String::new();
    reader.read_line(&mut origin).unwrap();
    std::thread::spawn(move || {
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            line.clear();
        }
    });
    (Process(child), origin.trim().to_string())
}

pub fn setup_env(with_web: bool) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let state = root.join("state");
    let web = with_web.then(|| root.join("web"));
    if let Some(ref w) = web {
        fs::create_dir(w).unwrap();
        fs::write(w.join("index.html"), "v1").unwrap();
    }
    let exe = root.join("workshopd");
    copy_exe(&exe, 0);
    for key in ["WORKSHOP_CODEX_BIN", "WORKSHOP_AGY_BIN"] {
        let file = root.join(key);
        fs::write(&file, SCRIPT).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let port = free_port();
    let (daemon, origin) = spawn_daemon(&exe, &state, web.as_deref(), port, &root);
    let cert = Certificate::from_pem(&fs::read(state.join("ca.pem")).unwrap()).unwrap();
    let client = Client::builder()
        .no_proxy()
        .pool_max_idle_per_host(0)
        .tls_built_in_root_certs(false)
        .add_root_certificate(cert)
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let api = format!("{origin}/api/v1");
    Env {
        _dir: dir,
        root,
        state,
        exe,
        origin,
        client,
        api,
        _daemon: daemon,
    }
}

pub async fn poll_boot(client: &Client, api: &str) -> Option<Value> {
    let reply = client.get(format!("{api}/health")).send().await.ok()?;
    if reply.status().as_u16() != 200 {
        return None;
    }
    reply.json().await.ok()
}

pub async fn wait_restart(client: &Client, api: &str, old_boot: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Some(status) = poll_boot(client, api).await
                && status["boot_id"].as_str() != Some(old_boot)
            {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap()
}

pub async fn wait_file(path: &Path) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !path.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
}

pub async fn wait_call(log: &Path, needle: &str) -> String {
    let result = tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if let Ok(text) = fs::read_to_string(log)
                && text.contains(needle)
            {
                return text;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await;
    result.unwrap_or_else(|_| {
        panic!(
            "missing {needle} in calls.log:\n{}",
            fs::read_to_string(log).unwrap_or_default()
        )
    })
}

pub async fn daemon_event(feed: &mut Feed, state: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let data = feed.next("daemon_changed").await;
            if data["upgrade_state"] == state {
                return data;
            }
        }
    })
    .await
    .unwrap()
}

pub fn spawn_agent_req(env: &Env, gid: &str, name: &str, harness: &str) -> RequestBuilder {
    let model = if harness == "antigravity" {
        "gemini-helium-medium"
    } else {
        "test"
    };
    env.client
        .post(format!("{}/groups/{gid}/agents", env.api))
        .json(&json!({
            "name": name, "harness": harness, "tier": "standard",
            "model": model, "effort": "medium", "cwd": env.root
        }))
}
