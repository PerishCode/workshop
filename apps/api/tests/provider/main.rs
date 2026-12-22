use reqwest::{Certificate, Client, RequestBuilder};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};
struct Process(Child, PathBuf);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        pi::stop_runtime_host(&self.1);
    }
}
struct Env {
    _dir: tempfile::TempDir,
    root: PathBuf,
    state: PathBuf,
    client: Client,
    api: String,
    _daemon: Process,
}
fn normalize_spawn(mut body: Value) -> Value {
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
    async fn send_raw(&self, req: RequestBuilder) -> (u16, String) {
        let reply = req.send().await.unwrap();
        let code = reply.status().as_u16();
        let text = reply.text().await.unwrap();
        (code, text)
    }
    async fn send(&self, req: RequestBuilder, status: u16) -> Value {
        let (code, data) = self.send_raw(req).await;
        assert_eq!(code, status, "{data}");
        serde_json::from_str(&data).unwrap()
    }
    async fn post(&self, path: &str, body: Value, status: u16) -> Value {
        let body = if status == 201 && path.contains("/agents") {
            normalize_spawn(body)
        } else {
            body
        };
        let req = self.client.post(format!("{}/{path}", self.api)).json(&body);
        self.send(req, status).await
    }
    async fn post_raw(&self, path: &str, body: Value) -> (u16, String) {
        let req = self.client.post(format!("{}/{path}", self.api)).json(&body);
        self.send_raw(req).await
    }
    async fn patch(&self, path: &str, body: Value, status: u16) -> Value {
        let req = self
            .client
            .patch(format!("{}/{path}", self.api))
            .json(&body);
        self.send(req, status).await
    }
    async fn patch_raw(&self, path: &str, body: Value) -> (u16, String) {
        let req = self
            .client
            .patch(format!("{}/{path}", self.api))
            .json(&body);
        self.send_raw(req).await
    }
}
const SCRIPT: &str = r#"#!/usr/bin/env python3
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
fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}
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
    let pi_mock = bin.join("pi");
    fs::write(&pi_mock, pi::SCRIPT).unwrap();
    fs::set_permissions(&pi_mock, fs::Permissions::from_mode(0o700)).unwrap();
    let port = free_port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_CODEX_BIN", &mock)
        .env("WORKSHOP_PI_BIN", &pi_mock)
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
struct Feed(reqwest::Response, Vec<u8>);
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
    async fn next(&mut self, kind: &str) -> String {
        tokio::time::timeout(Duration::from_secs(5), self.next_kind(kind))
            .await
            .unwrap()
    }
}
fn read_spawns(path: &PathBuf) -> Vec<Value> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect()
}
async fn wait_spawns(path: &PathBuf, count: usize) -> Vec<Value> {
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
#[tokio::test]
async fn provider_crud_secrets_redaction_and_delete_guard() {
    let env = setup_env();
    let stream = env
        .client
        .get(format!("{}/stream?since_seq=0", env.api))
        .send()
        .await
        .unwrap();
    let mut feed = Feed(stream, Vec::new());
    let (bad_name, _) = env
        .post_raw(
            "providers",
            json!({"name": " ", "base_url": "https://relay.example/v1", "api_key": "sk-secret-1234"}),
        )
        .await;
    assert_eq!(bad_name, 400);
    let (bad_url, _) = env
        .post_raw(
            "providers",
            json!({"name": "bad-url", "base_url": "ftp://relay.example/v1", "api_key": "sk-secret-1234"}),
        )
        .await;
    assert_eq!(bad_url, 400);
    let (bad_harness, _) = env
        .post_raw(
            "providers",
            json!({"name": "bad-h", "harness": "antigravity", "base_url": "https://relay.example/v1", "api_key": "sk-secret-1234"}),
        )
        .await;
    assert_eq!(bad_harness, 400);
    let created = env
        .post(
            "providers",
            json!({"name": "relay-one", "base_url": "https://relay.example/v1", "api_key": "sk-secret-1234"}),
            201,
        )
        .await;
    let p = &created["provider"];
    let pid = p["id"].as_str().unwrap().to_string();
    assert_eq!(p["wire_api"], "responses");
    assert_eq!(p["has_api_key"], true);
    assert_eq!(p["api_key_hint"], "sk-…1234");
    assert!(p.get("api_key").is_none());
    let secrets_dir = env.state.join("secrets");
    let secrets_file = secrets_dir.join("providers.json");
    assert_eq!(
        fs::metadata(&secrets_dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(&secrets_file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let stored: Value = serde_json::from_str(&fs::read_to_string(&secrets_file).unwrap()).unwrap();
    assert_eq!(stored[&pid], "sk-secret-1234");

    let (dup_code, _) = env
        .post_raw(
            "providers",
            json!({"name": "relay-one", "base_url": "https://other.example/v1", "api_key": "sk-other-9999"}),
        )
        .await;
    assert_eq!(dup_code, 409);

    let listed = env
        .send(env.client.get(format!("{}/providers", env.api)), 200)
        .await;
    assert!(!listed.to_string().contains("sk-secret-1234"));

    let updated = env
        .patch(
            &format!("providers/{pid}"),
            json!({"wire_api": "chat", "api_key": "sk-rotated-5678"}),
            200,
        )
        .await;
    assert_eq!(updated["provider"]["wire_api"], "chat");
    assert_eq!(updated["provider"]["api_key_hint"], "sk-…5678");
    assert!(updated["provider"].get("api_key").is_none());

    let (bad_tpl_harness, _) = env
        .post_raw(
            "templates",
            json!({"name": "agy-p", "harness": "antigravity", "model": "gemini-3", "provider_id": pid}),
        )
        .await;
    assert_eq!(bad_tpl_harness, 400);

    let tpl = env
        .post(
            "templates",
            json!({"name": "codex-relay", "harness": "codex", "model": "gpt-5", "provider_id": pid}),
            201,
        )
        .await;
    let tid = tpl["template"]["id"].as_str().unwrap().to_string();
    assert_eq!(tpl["template"]["provider_id"], pid);

    let (del_guard_code, del_guard_body) = env
        .send_raw(env.client.delete(format!("{}/providers/{pid}", env.api)))
        .await;
    assert_eq!(del_guard_code, 409);
    assert!(del_guard_body.contains("codex-relay"), "{del_guard_body}");

    let kept = env
        .patch(&format!("templates/{tid}"), json!({"effort": "high"}), 200)
        .await;
    assert_eq!(kept["template"]["provider_id"], pid);

    let (bad_retarget, _) = env
        .patch_raw(
            &format!("templates/{tid}"),
            json!({"harness": "antigravity"}),
        )
        .await;
    assert_eq!(bad_retarget, 400);

    let cleared = env
        .patch(
            &format!("templates/{tid}"),
            json!({"provider_id": Value::Null}),
            200,
        )
        .await;
    assert_eq!(cleared["template"]["provider_id"], Value::Null);

    let rebound = env
        .patch(
            &format!("templates/{tid}"),
            json!({"provider_id": pid}),
            200,
        )
        .await;
    assert_eq!(rebound["template"]["provider_id"], pid);

    let cleared_flag = env
        .patch(
            &format!("templates/{tid}"),
            json!({"clear_provider": true}),
            200,
        )
        .await;
    assert_eq!(cleared_flag["template"]["provider_id"], Value::Null);

    env.send(
        env.client.delete(format!("{}/providers/{pid}", env.api)),
        200,
    )
    .await;
    let stored_after: Value =
        serde_json::from_str(&fs::read_to_string(&secrets_file).unwrap()).unwrap();
    assert!(stored_after.get(&pid).is_none());

    let ev_created = feed.next("provider_changed").await;
    assert!(!ev_created.contains("sk-secret-1234"));
    let ev_updated = feed.next("provider_changed").await;
    assert!(!ev_updated.contains("sk-rotated-5678"));
    let ev_deleted = feed.next("provider_deleted").await;
    assert!(ev_deleted.contains(&pid));
}

#[tokio::test]
async fn agent_provider_inheritance_isolation_rebind_and_missing_secret() {
    let env = setup_env();
    let p = env
        .post(
            "providers",
            json!({
                "name": "relay-live",
                "base_url": "https://relay.live/v1",
                "wire_api": "chat",
                "api_key": "sk-custom-live-9999"
            }),
            201,
        )
        .await;
    let pid = p["provider"]["id"].as_str().unwrap().to_string();

    let tpl = env
        .post(
            "templates",
            json!({"name": "codex-live", "harness": "codex", "model": "gpt-5", "provider_id": pid}),
            201,
        )
        .await;
    let tid = tpl["template"]["id"].as_str().unwrap().to_string();

    let group = env
        .post(
            "groups",
            json!({"title": "Provider test", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let gid = group["group"]["id"].as_str().unwrap().to_string();

    let spawns_path = env.root.join("spawns.jsonl");
    let spawns = wait_spawns(&spawns_path, 1).await;
    assert_eq!(spawns[0]["name"], "Leader");
    assert_eq!(spawns[0]["openai_key"], "ambient-oai-key");
    assert_eq!(spawns[0]["provider_key"], Value::Null);

    let worker = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "RelayWorker", "template_id": tid, "task_kind": "implement"}),
            201,
        )
        .await;
    let aid = worker["agent"]["id"].as_str().unwrap().to_string();
    assert_eq!(worker["agent"]["provider_id"], pid);

    let spawns = wait_spawns(&spawns_path, 2).await;
    let rec = &spawns[1];
    assert_eq!(rec["name"], "RelayWorker");
    assert_eq!(rec["provider_key"], "sk-custom-live-9999");
    assert_eq!(rec["openai_key"], Value::Null);
    assert_eq!(rec["openai_base"], Value::Null);
    let expected_home = env.state.join("runtime/codex").join(&pid);
    assert_eq!(
        rec["codex_home"].as_str().unwrap(),
        expected_home.to_str().unwrap()
    );
    let args = rec["args"].as_array().unwrap();
    assert!(
        args.iter()
            .any(|v| v.as_str() == Some("model_provider=\"workshop\""))
    );
    assert!(
        args.iter()
            .all(|v| !v.as_str().unwrap_or("").contains("sk-custom-live-9999"))
    );

    let rebind = format!("groups/{gid}/agents/{aid}/rebind");
    let cleared = env
        .post(&rebind, json!({"clear_provider": true}), 200)
        .await;
    assert_eq!(cleared["agent"]["provider_id"], Value::Null);
    let spawns = wait_spawns(&spawns_path, 3).await;
    let rec3 = &spawns[2];
    assert_eq!(rec3["provider_key"], Value::Null);
    assert_eq!(rec3["openai_key"], "ambient-oai-key");
    let args3 = rec3["args"].as_array().unwrap();
    assert!(
        args3
            .iter()
            .all(|v| v.as_str() != Some("model_provider=\"workshop\""))
    );
    fs::remove_file(env.state.join("secrets/providers.json")).unwrap();
    let broken = json!({"name": "BrokenWorker", "template_id": tid, "task_kind": "implement"});
    let (missing_code, missing_body) = env.post_raw(&format!("groups/{gid}/agents"), broken).await;
    assert_eq!(missing_code, 400, "{missing_body}");
    assert!(
        missing_body.contains("provider credentials missing"),
        "{missing_body}"
    );
}

mod channel;
mod charter;
mod gov;
mod hierarchy;
mod interact;
mod pi;
mod policy;
mod secretary;
mod signal;
