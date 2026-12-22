use reqwest::{Certificate, Client, RequestBuilder, header::CACHE_CONTROL};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, SystemTime},
};

fn stop_runtime_host(state: &Path) {
    let Ok(raw) = fs::read_to_string(state.join("runtime.pid")) else {
        return;
    };
    let Ok(pid) = raw.trim().parse::<u32>() else {
        return;
    };
    if pid <= 1 {
        return;
    }
    let arg = pid.to_string();
    let Ok(out) = Command::new("ps")
        .args(["-p", &arg, "-o", "args="])
        .output()
    else {
        return;
    };
    if String::from_utf8_lossy(&out.stdout).contains("--runtime-host") {
        let _ = Command::new("kill").args(["-TERM", &arg]).status();
    }
}

struct Process(Child, PathBuf);

impl Drop for Process {
    fn drop(&mut self) {
        let pid = self.0.id().to_string();
        let _ = Command::new("kill").args(["-TERM", &pid]).status();
        for _ in 0..20 {
            if let Ok(Some(_)) = self.0.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
        stop_runtime_host(&self.1);
    }
}

struct Env {
    _dir: tempfile::TempDir,
    root: PathBuf,
    origin: String,
    client: Client,
    api: String,
    _daemon: Process,
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn copy_exe(dest: &Path, bump_secs: u64) {
    let tmp = dest.with_extension("tmp");
    fs::copy(env!("CARGO_BIN_EXE_workshopd"), &tmp).unwrap();
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o700)).unwrap();
    let file = fs::File::options().write(true).open(&tmp).unwrap();
    file.set_modified(SystemTime::now() + Duration::from_secs(bump_secs))
        .unwrap();
    drop(file);
    fs::rename(&tmp, dest).unwrap();
}

async fn send(req: RequestBuilder, status: u16) -> Value {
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

struct Feed(reqwest::Response, Vec<u8>);

impl Feed {
    async fn next(&mut self, kind: &str) -> Value {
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

const SCRIPT: &str = r#"#!/usr/bin/env python3
import json, os, pathlib, sys, time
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
read("initialized")
msg = read()
if msg["method"] == "thread/resume":
    log_event("codex:resume:" + msg["params"]["threadId"])
    reply(msg, thread=dict(id=msg["params"]["threadId"]))
else:
    assert msg["method"] == "thread/start"
    log_event("codex:start")
    reply(msg, thread=dict(id="codex-thread-q1"))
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
    notify("turn/completed", turn=dict(id="t1", status="completed"))
"#;

fn setup_env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let state = root.join("state");
    let web = root.join("web");
    let bin = root.join("bin");
    for path in [&state, &web, &bin] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(web.join("index.html"), "<html>v1</html>").unwrap();
    let mock = bin.join("codex");
    fs::write(&mock, SCRIPT).unwrap();
    fs::set_permissions(&mock, fs::Permissions::from_mode(0o700)).unwrap();
    let exe = root.join("workshopd");
    copy_exe(&exe, 0);
    let port = free_port();
    let mut cmd = Command::new(&exe);
    cmd.env("WORKSHOP_CODEX_BIN", &mock)
        .env("WORKSHOP_UPGRADE_WATCH_MS", "100")
        .env("WORKSHOP_INBOX_TIMEOUT_MS", "200")
        .env("MOCK_ROOT", &root)
        .arg("--state-dir")
        .arg(&state)
        .arg("--web-dir")
        .arg(&web)
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let mut child = cmd.spawn().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut origin = String::new();
    reader.read_line(&mut origin).unwrap();
    let origin = origin.trim().to_string();
    std::thread::spawn(move || {
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            line.clear();
        }
    });
    let ca = fs::read(state.join("ca.pem")).unwrap();
    let client = Client::builder()
        .no_proxy()
        .pool_max_idle_per_host(0)
        .tls_built_in_root_certs(false)
        .add_root_certificate(Certificate::from_pem(&ca).unwrap())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let api = format!("{origin}/api/v1");
    Env {
        _dir: dir,
        root,
        origin,
        client,
        api,
        _daemon: Process(child, state),
    }
}

async fn wait_file(path: &Path) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !path.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
}

async fn wait_log(path: &Path, needle: &str) {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if fs::read_to_string(path)
                .unwrap_or_default()
                .contains(needle)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    })
    .await
    .unwrap();
}

async fn wait_new_boot(client: &Client, api: &str, old_boot: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(resp) = client.get(format!("{api}/health")).send().await
                && resp.status().is_success()
                && let Ok(val) = resp.json::<Value>().await
                && val["boot_id"].as_str() != Some(old_boot)
            {
                return val;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn web_reload_and_when_idle_queue() {
    let env = setup_env();
    let initial = send(env.client.get(format!("{}/health", env.api)), 200).await;
    let old_boot = initial["boot_id"].as_str().unwrap().to_string();
    let old_pid = initial["pid"].as_u64().unwrap();
    let v1 = initial["web_version"].as_str().unwrap().to_string();
    assert_eq!(initial["upgrade_available"], false);

    let html_resp = env.client.get(&env.origin).send().await.unwrap();
    assert_eq!(html_resp.headers().get(CACHE_CONTROL).unwrap(), "no-cache");

    let stream = env
        .client
        .get(format!("{}/stream", env.api))
        .send()
        .await
        .unwrap();
    let mut feed = Feed(stream.error_for_status().unwrap(), vec![]);

    fs::write(env.root.join("web/index.html"), "<html>v2-longer</html>").unwrap();
    let web2 = tokio::time::timeout(Duration::from_secs(5), feed.next("daemon_changed"))
        .await
        .unwrap();
    assert_eq!(web2["web_changed"], true);
    assert_eq!(web2["upgrade_available"], false);
    let v2 = web2["web_version"].as_str().unwrap().to_string();
    assert_ne!(v2, v1);

    fs::write(
        env.root.join("web/index.html"),
        "<html>v3-even-longer</html>",
    )
    .unwrap();
    let web3 = tokio::time::timeout(Duration::from_secs(5), feed.next("daemon_changed"))
        .await
        .unwrap();
    assert_eq!(web3["web_changed"], true);
    assert_eq!(web3["upgrade_available"], false);
    assert_ne!(web3["web_version"].as_str().unwrap(), v2);

    let group = send(
        env.client
            .post(format!("{}/groups", env.api))
            .json(&json!({"title":"q","harness":"codex","model":"test","cwd":env.root})),
        201,
    )
    .await;
    let gid = group["group"]["id"].as_str().unwrap();
    let leader_id = group["leader"]["id"].as_str().unwrap();
    send(
        env.client
            .post(format!(
                "{}/groups/{gid}/agents/{leader_id}/prompt",
                env.api
            ))
            .json(&json!({"text":"hold"})),
        200,
    )
    .await;
    wait_file(&env.root.join("codex_busy")).await;

    let up_url = format!("{}/daemon/upgrade", env.api);
    let queued = send(
        env.client.post(&up_url).json(&json!({"when_idle":true})),
        202,
    )
    .await;
    assert_eq!(queued["daemon"]["upgrade_state"], "queued");

    send(
        env.client
            .post(format!("{}/groups/{gid}/posts", env.api))
            .json(&json!({"body":"@Leader queued-note","mentions":["Leader"],"wake":true})),
        201,
    )
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let during = send(env.client.get(format!("{}/health", env.api)), 200).await;
    assert_eq!(during["upgrade_state"], "queued");
    assert_eq!(during["boot_id"], old_boot);
    let posts = send(
        env.client.get(format!("{}/groups/{gid}/posts", env.api)),
        200,
    )
    .await;
    let has_timeout = posts["posts"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["body"].as_str().unwrap_or("").contains("[Inbox Timeout]"));
    assert!(!has_timeout, "queued upgrade must not emit Inbox Timeout");

    let cancelled = send(env.client.delete(&up_url), 200).await;
    assert_eq!(cancelled["cancelled"], true);
    assert_eq!(cancelled["daemon"]["upgrade_state"], "idle");

    let requeued = send(
        env.client
            .post(&up_url)
            .json(&json!({"when_idle":true,"restart_host":true})),
        202,
    )
    .await;
    assert_eq!(requeued["daemon"]["upgrade_state"], "queued");

    fs::write(env.root.join("codex_release"), "go").unwrap();
    let restarted = wait_new_boot(&env.client, &env.api, &old_boot).await;
    assert_eq!(restarted["pid"].as_u64().unwrap(), old_pid);
    assert_eq!(restarted["upgrade_state"], "idle");
    wait_log(&env.root.join("calls.log"), "codex:resume:codex-thread-q1").await;
    wait_log(&env.root.join("calls.log"), "queued-note").await;
}
