pub(crate) use reqwest::{Certificate, Client, RequestBuilder};
pub(crate) use serde_json::{Value, json};
pub(crate) use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};
pub(crate) struct Process(pub(crate) Child, pub(crate) PathBuf);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        crate::runtime::pi::stop_runtime_host(&self.1);
    }
}
pub(crate) struct Env {
    pub(crate) _dir: tempfile::TempDir,
    pub(crate) root: PathBuf,
    pub(crate) state: PathBuf,
    pub(crate) client: Client,
    pub(crate) api: String,
    pub(crate) _daemon: Process,
}
pub(crate) fn normalize_spawn(mut body: Value) -> Value {
    let Some(object) = body.as_object_mut() else {
        return body;
    };
    let missing = ["template", "model", "template_id"]
        .iter()
        .all(|key| !object.contains_key(*key));
    if missing {
        let template = match object.get("harness").and_then(Value::as_str) {
            Some("pi") => "pi-light",
            Some("antigravity") => "agy-light",
            _ => "codex-light",
        };
        object.insert("template".into(), json!(template));
    }
    object
        .entry("task_kind")
        .or_insert_with(|| json!("implement"));
    body
}
impl Env {
    pub(crate) async fn send_raw(&self, req: RequestBuilder) -> (u16, String) {
        let reply = req.send().await.unwrap();
        let code = reply.status().as_u16();
        let text = reply.text().await.unwrap();
        (code, text)
    }
    pub(crate) async fn send(&self, req: RequestBuilder, status: u16) -> Value {
        let (code, data) = self.send_raw(req).await;
        assert_eq!(code, status, "{data}");
        serde_json::from_str(&data).unwrap()
    }
    pub(crate) async fn post(&self, path: &str, body: Value, status: u16) -> Value {
        let body = if status == 201 && path.contains("/agents") {
            normalize_spawn(body)
        } else {
            body
        };
        let req = self.client.post(format!("{}/{path}", self.api)).json(&body);
        self.send(req, status).await
    }
    pub(crate) async fn post_raw(&self, path: &str, body: Value) -> (u16, String) {
        let req = self.client.post(format!("{}/{path}", self.api)).json(&body);
        self.send_raw(req).await
    }
    pub(crate) async fn patch(&self, path: &str, body: Value, status: u16) -> Value {
        let req = self
            .client
            .patch(format!("{}/{path}", self.api))
            .json(&body);
        self.send(req, status).await
    }
    pub(crate) async fn patch_raw(&self, path: &str, body: Value) -> (u16, String) {
        let req = self
            .client
            .patch(format!("{}/{path}", self.api))
            .json(&body);
        self.send_raw(req).await
    }
}
pub(crate) const SCRIPT: &str = r#"#!/usr/bin/env python3
import json, os, pathlib, sys
root = pathlib.Path(os.environ["MOCK_ROOT"])
args = sys.argv[1:]
def read():
    line = sys.stdin.readline()
    if not line:
        sys.exit(0)
    return json.loads(line)
def send(**data):
    print(json.dumps(dict(jsonrpc="2.0", **data)), flush=True)
def reply(msg, **result):
    send(id=msg["id"], result=result)
name = os.environ.get("WORKSHOP_AGENT_NAME")
if not name:
    sys.exit(0)
record = {
    "name": name,
    "args": args,
    "codex_home": os.environ.get("CODEX_HOME"),
    "provider_key": os.environ.get("WORKSHOP_CODEX_API_KEY"),
    "openai_key": os.environ.get("OPENAI_API_KEY"),
    "openai_base": os.environ.get("OPENAI_BASE_URL"),
}
with open(root / "spawns.jsonl", "a") as fh:
    fh.write(json.dumps(record) + "\n")
reply(read())
read()
req = read()
reply(req, thread=dict(id="codex-forked" if req.get("method") == "thread/fork" else "codex-thread"))
while True:
    read()
"#;
pub(crate) fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}
pub(crate) fn setup_env() -> Env {
    setup_env_with(&[])
}
pub(crate) fn setup_env_with(extra: &[(&str, &str)]) -> Env {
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
    let pi_mock = bin.join("pi");
    fs::write(&pi_mock, crate::runtime::pi::SCRIPT).unwrap();
    fs::set_permissions(&pi_mock, fs::Permissions::from_mode(0o700)).unwrap();
    let port = free_port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_CODEX_BIN", &mock)
        .env("WORKSHOP_PI_BIN", &pi_mock)
        .env("WORKSHOP_WAKE_COALESCE_MS", "0")
        .env("WORKSHOP_LIVE_STATUS_MODE", "immediate_micro")
        .env("WORKSHOP_LIVE_STATUS_DELAY_SECS", "0")
        .env_remove("WORKSHOP_WEB_DIR")
        .env_remove("WORKSHOP_AGENT_NAME")
        .env("MOCK_ROOT", &root)
        .env("OPENAI_API_KEY", "ambient-oai-key")
        .env("ANTHROPIC_API_KEY", "ambient-anth-key")
        .env("OPENAI_BASE_URL", "https://ambient.invalid/v1")
        .arg("--state-dir")
        .arg(&state)
        .arg("--web-dir")
        .arg(&web)
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    for (key, value) in extra {
        cmd.env(key, value);
    }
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
        .tls_built_in_root_certs(false)
        .add_root_certificate(Certificate::from_pem(&ca).unwrap())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    Env {
        _dir: dir,
        root,
        state: state.clone(),
        client,
        api: format!("{origin}/api/v1"),
        _daemon: Process(child, state),
    }
}
pub(crate) struct Feed(pub(crate) reqwest::Response, pub(crate) Vec<u8>);
impl Feed {
    async fn next_kind(&mut self, kind: &str) -> String {
        loop {
            let Some(n) = self.1.iter().position(|b| *b == b'\n') else {
                self.1.extend(self.0.chunk().await.unwrap().unwrap());
                continue;
            };
            let line: Vec<_> = self.1.drain(..=n).collect();
            let Some(data) = line.strip_prefix(b"data:") else {
                continue;
            };
            let event: Value = serde_json::from_slice(data).unwrap();
            if event["payload"]["type"] == kind {
                return event.to_string();
            }
        }
    }
    pub(crate) async fn next(&mut self, kind: &str) -> String {
        tokio::time::timeout(Duration::from_secs(5), self.next_kind(kind))
            .await
            .unwrap()
    }
}
pub(crate) fn read_spawns(path: &PathBuf) -> Vec<Value> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect()
}
pub(crate) async fn wait_spawns(path: &PathBuf, count: usize) -> Vec<Value> {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let items = read_spawns(path);
            if items.len() >= count {
                return items;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap()
}
