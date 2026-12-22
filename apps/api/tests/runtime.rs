use reqwest::{Certificate, Client, RequestBuilder};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};
fn stop_runtime_host(state: &std::path::Path) {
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
        stop_runtime_host(&self.1);
    }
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
const SCRIPT: &str = r#"#!/usr/bin/env python3
import json,os,sys,pathlib
args=sys.argv[1:]
def read(method=None):
    data=json.loads(input())
    assert data["jsonrpc"]=="2.0"
    if method:
        assert data["method"]==method
    return data
def send(**data):
    print(json.dumps(dict(jsonrpc="2.0",**data)),flush=True)
def reply(msg,**result):
    send(id=msg["id"],result=result)
def notify(method,**params):
    send(method=method,params=params)
assert os.environ["WORKSHOP_API_URL"]==open("origin").read()
assert os.environ["WORKSHOP_LEASE_TOKEN"].startswith(os.environ["WORKSHOP_LEASE_ID"]+".")
assert os.environ["WORKSHOP_AGENT_NAME"] in ("Leader","codex","antigravity")
assert pathlib.Path(os.environ["WORKSHOP_CA_CERT"]).is_file()
assert os.environ.get("CUSTOM_HOST_TOOL")=="present"
assert "WORKSHOP_ADMIN_TOKEN" not in os.environ
assert "CLAUDECODE" not in os.environ
init=read("initialize")
reply(init)
if args[0]=="app-server":
    assert "GEMINI_API_KEY" not in os.environ
    assert os.environ.get("OPENAI_API_KEY")=="oai-secret"
    assert args[1:6]==["--stdio","-c","agents.enabled=false","-c","features.multi_agent=false"]
    assert "skills.bundled.enabled=false" in args
    assert "features.plugins=false" in args
    read("initialized")
    start=read("thread/start")
    assert start["params"]["approvalPolicy"]=="never"
    assert start["params"]["sandbox"]=="danger-full-access"
    if start["params"]["model"]=="broken":
        sys.exit(1)
    if start["params"]["model"]=="stalled":
        pathlib.Path("waiting").touch()
        input()
    reply(start,thread=dict(id="thread"))
    turn=read("turn/start")
    reply(turn,turn=dict(id="t"))
    notify("item/agentMessage/delta",delta="codex answer")
    notify("turn/completed",turn=dict(id="t",status="completed"))
else:
    assert "OPENAI_API_KEY" not in os.environ
    assert os.environ.get("GEMINI_API_KEY")=="gem-secret"
    assert args[:3]==["acp","--stdio","--gemini-dir"]
    assert "--dangerously-skip-permissions" in args
    hook=json.load(open(pathlib.Path(args[3])/"config"/"hooks.json"))["hooks"]["PreToolUse"][0]
    assert "invoke_subagent" in hook["matcher"]
    assert hook["hooks"][0]["command"]=="workshop hook deny-delegation"
    reply(read("session/new"),sessionId="session")
    reply(read("session/set_model"))
    turn=read("session/prompt")
    for name in ["read","invoke_subagent"]:
        send(id=name,method="session/request_permission",params=dict(sessionId="session",toolCall=dict(title=name),options=[dict(kind="allow_once",optionId="once")]))
    approved=read()
    assert approved["id"]=="read" and approved["result"]["outcome"]==dict(outcome="selected",optionId="once")
    blocked=read()
    assert blocked["id"]=="invoke_subagent" and blocked["result"]["outcome"]==dict(outcome="cancelled")
    notify("session/update",sessionId="session",update=dict(sessionUpdate="agent_message_chunk",content=dict(type="text",text="agy answer")))
    reply(turn,stopReason="end_turn",usage=dict(inputTokens=3,outputTokens=5))
input()
"#;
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
                self.1.extend(self.0.chunk().await.unwrap().unwrap());
                continue;
            };
            let line: Vec<_> = self.1.drain(..=n).collect();
            if let Some(value) = parse_event(&line, kind) {
                return value;
            }
        }
    }
    async fn completed(&mut self, lease: &Value) {
        loop {
            let record = self.next("turn_changed").await;
            if record["state"] == "completed" {
                assert_eq!(record["lease_id"], *lease);
                assert!(!record["ended_at"].is_null());
                return;
            }
        }
    }
}
#[tokio::test]
async fn live() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let state = root.join("state");
    let web = root.join("assets");
    fs::create_dir(&web).unwrap();
    fs::write(web.join("index.html"), "Workbench").unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    for key in ["WORKSHOP_CODEX_BIN", "WORKSHOP_AGY_BIN"] {
        let file = root.join(key);
        fs::write(&file, SCRIPT).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
        cmd.env(key, file);
    }
    let mut daemon = Process(
        cmd.env("WORKSHOP_RUNTIME_MODE", "live")
            .env("WORKSHOP_BIN", "workshop")
            .env("WORKSHOP_ADMIN_TOKEN", "leaked")
            .env("CLAUDECODE", "1")
            .env("CUSTOM_HOST_TOOL", "present")
            .env("OPENAI_API_KEY", "oai-secret")
            .env("GEMINI_API_KEY", "gem-secret")
            .env_remove("WORKSHOP_API_URL")
            .args(["--bind", "127.0.0.1:0", "--state-dir"])
            .arg(&state)
            .arg("--web-dir")
            .arg(&web)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
        state.clone(),
    );
    let origin = BufReader::new(daemon.0.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap();
    fs::write(root.join("origin"), &origin).unwrap();
    let cert = Certificate::from_pem(&fs::read(state.join("ca.pem")).unwrap()).unwrap();
    let client = Client::builder()
        .no_proxy()
        .add_root_certificate(cert)
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap();
    let api = format!("{origin}/api/v1");
    let post = |url: &str| client.post(url);
    assert_eq!(
        client
            .get(&origin)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "Workbench"
    );
    assert_eq!(
        send(client.get(format!("{api}/health")), 200).await["status"],
        "ready"
    );
    let group = send(
        post(&format!("{api}/groups"))
            .json(&json!({"title":"live","harness":"codex","model":"test","cwd":root})),
        201,
    )
    .await;
    let id = group["group"]["id"].as_str().unwrap();
    let agents = format!("{api}/groups/{id}/agents");
    let mut feed = Feed(
        client
            .get(format!("{api}/stream"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap(),
        vec![],
    );
    let spawn = |harness: &str| {
        let model = if harness == "antigravity" {
            "gemini-helium-medium"
        } else {
            "test"
        };
        post(&agents).json(&json!({"name":harness,"harness":harness,"tier":"standard","model":model,"effort":"medium","cwd":root}))
    };
    let codex = send(spawn("codex"), 201).await;
    let agy = send(spawn("antigravity"), 201).await;
    assert_eq!(codex["lease"]["thread_ref"], "thread");
    assert_eq!(agy["lease"]["thread_ref"], "session");
    let endpoint = |agent: &Value| format!("{agents}/{}", agent["agent"]["id"].as_str().unwrap());
    let prompt =
        |agent: &Value| post(&format!("{}/prompt", endpoint(agent))).json(&json!({"text":"go"}));
    send(prompt(&agy), 200).await;
    let activity = feed.next("tool_activity").await;
    assert_eq!(activity["detail"], "delegation_blocked");
    assert_eq!(activity["tool"], "invoke_subagent");
    assert_eq!(feed.next("turn_delta").await["delta"], "agy answer");
    assert_eq!(feed.next("usage_updated").await["usage"]["total"], 8);
    feed.completed(&agy["lease"]["id"]).await;
    send(prompt(&codex), 200).await;
    assert_eq!(feed.next("turn_delta").await["delta"], "codex answer");
    feed.completed(&codex["lease"]["id"]).await;
    drop(feed);
    let dash = send(client.get(format!("{api}/dashboard")), 200).await;
    assert_eq!(dash["dashboard"]["usage"]["total"]["total"], 8);
    assert_eq!(dash["dashboard"]["usage"]["turns"], 2);
    assert_eq!(dash["dashboard"]["quality"]["completed_turns"], 2);
    assert_eq!(dash["dashboard"]["operations"]["total_ops"], 0);
    let db = workshop_store::Store::open(state.join("workshop.db")).unwrap();
    let before = db.list_turns(Some(id.parse().unwrap())).unwrap().len();
    send(
        post(&format!("{}/prompt", endpoint(&codex)))
            .json(&json!({"text":"after completion","steer":true})),
        200,
    )
    .await;
    let after = db.list_turns(Some(id.parse().unwrap())).unwrap();
    assert_eq!(after.len(), before + 1);
    assert_eq!(after.last().unwrap().prompt, "after completion");
    let rebind =
        |model: &str| post(&format!("{}/rebind", endpoint(&codex))).json(&json!({"model":model}));
    send(rebind("broken"), 502).await;
    let turns = db.list_turns(Some(id.parse().unwrap())).unwrap();
    assert!(turns.iter().all(|t| t.ops_summary.is_some()));
    let leases = || db.list_leases(id.parse().unwrap()).unwrap();
    assert_eq!(leases().iter().filter(|l| l.active).count(), 2);
    assert_eq!(send(rebind("test"), 200).await["lease"]["generation"], 3);
    let pending = tokio::spawn(rebind("stalled").send());
    tokio::time::timeout(Duration::from_secs(5), async {
        while !root.join("waiting").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let response = send(client.get(format!("{api}/groups/{id}")), 200).await;
    assert_eq!(response["agents"].as_array().unwrap().len(), 3);
    assert!(
        Command::new("kill")
            .arg("-TERM")
            .arg(daemon.0.id().to_string())
            .status()
            .unwrap()
            .success()
    );
    tokio::time::timeout(Duration::from_secs(8), async {
        while daemon.0.try_wait().unwrap().is_none() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(daemon.0.wait().unwrap().success());
    let _ = pending.await;
    assert!(leases().iter().all(|l| !l.active));
}
const INBOX_SCRIPT: &str = r#"#!/usr/bin/env python3
import json,pathlib,time
def read(method=None):
    data=json.loads(input())
    if method:
        assert data["method"]==method
    return data
def send(**data):
    print(json.dumps(dict(jsonrpc="2.0",**data)),flush=True)
def reply(msg,**result):
    send(id=msg["id"],result=result)
def notify(method,**params):
    send(method=method,params=params)
reply(read("initialize"))
read("initialized")
reply(read("thread/start"),thread=dict(id="thread"))
first=read("turn/start")
notify("turn/started",turn=dict(id="t1"))
reply(first,turn=dict(id="t1"))
pathlib.Path("busy").touch()
while not pathlib.Path("release").exists():
    time.sleep(0.02)
notify("turn/completed",turn=dict(id="t1",status="completed"))
second=read("turn/start")
text=second["params"]["input"][0]["text"]
notify("turn/started",turn=dict(id="t2"))
reply(second,turn=dict(id="t2"))
notify("item/agentMessage/delta",delta=text)
notify("turn/completed",turn=dict(id="t2",status="completed"))
input()
"#;
#[tokio::test]
async fn inbox_queue() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let state = root.join("state");
    let bin = root.join("mock-codex");
    fs::write(&bin, INBOX_SCRIPT).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    let mut daemon = Process(
        Command::new(env!("CARGO_BIN_EXE_workshopd"))
            .env("WORKSHOP_RUNTIME_MODE", "live")
            .env("WORKSHOP_CODEX_BIN", &bin)
            .env("WORKSHOP_INBOX_TIMEOUT_MS", "250")
            .env_remove("WORKSHOP_API_URL")
            .args(["--bind", "127.0.0.1:0", "--state-dir"])
            .arg(&state)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
        state.clone(),
    );
    let origin = BufReader::new(daemon.0.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap();
    let cert = Certificate::from_pem(&fs::read(state.join("ca.pem")).unwrap()).unwrap();
    let client = Client::builder()
        .no_proxy()
        .add_root_certificate(cert)
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap();
    let api = format!("{origin}/api/v1");
    let post = |url: &str| client.post(url);
    let group = send(
        post(&format!("{api}/groups"))
            .json(&json!({"title":"inbox","harness":"codex","model":"test","cwd":root})),
        201,
    )
    .await;
    let id = group["group"]["id"].as_str().unwrap();
    let agent = send(
        post(&format!("{api}/groups/{id}/agents")).json(&json!({"name":"codex","harness":"codex","tier":"standard","model":"test","effort":"medium","cwd":root})),
        201,
    )
    .await;
    let aid = agent["agent"]["id"].as_str().unwrap();
    let mut feed = Feed(
        client
            .get(format!("{api}/stream"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap(),
        vec![],
    );
    send(
        post(&format!("{api}/groups/{id}/agents/{aid}/prompt")).json(&json!({"text":"hold"})),
        200,
    )
    .await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while !root.join("busy").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let mat = send(
        post(&format!("{api}/groups/{id}/materials")).json(&json!({
            "name":"spec",
            "kind":"brief",
            "content":"spec body"
        })),
        201,
    )
    .await;
    let mid = mat["material"]["id"].as_str().unwrap();
    for (idx, body) in ["first queued", "second queued"].iter().enumerate() {
        let mids = if idx == 0 { vec![mid] } else { vec![] };
        send(
            post(&format!("{api}/groups/{id}/posts")).json(&json!({
                "author_label":"Lead",
                "body":body,
                "mentions":["codex"],
                "material_ids":mids,
                "wake":true
            })),
            201,
        )
        .await;
    }
    let reminder = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let p = feed.next("post_created").await;
            if p["origin"] == "system" && p["system_event"] == "inbox_timeout" {
                assert_eq!(p["author_label"], "System");
                assert!(p["author_agent_id"].is_null());
                return p;
            }
        }
    })
    .await
    .unwrap();
    let text = reminder["body"].as_str().unwrap();
    assert!(
        text.contains("[Inbox Timeout] @codex has 2 queued message(s)"),
        "{text}"
    );
    let tool = tokio::time::timeout(Duration::from_secs(5), feed.next("tool_activity"))
        .await
        .unwrap();
    assert_eq!(tool["tool"], "inbox");
    assert!(
        tool["detail"]
            .as_str()
            .unwrap()
            .contains("2 queued message(s)")
    );
    fs::write(root.join("release"), "go").unwrap();
    let delivered = tokio::time::timeout(Duration::from_secs(5), feed.next("turn_delta"))
        .await
        .unwrap();
    let batch = delivered["delta"].as_str().unwrap();
    assert!(
        batch.contains("<workshop-board-batch count=\"2\">"),
        "{batch}"
    );
    assert!(batch.contains("first queued"), "{batch}");
    assert!(
        batch.contains(&format!("materials=\"{mid} (spec)\"")),
        "{batch}"
    );
    assert!(batch.contains("second queued"), "{batch}");
    tokio::time::timeout(
        Duration::from_secs(5),
        feed.completed(&agent["lease"]["id"]),
    )
    .await
    .unwrap();
    let turns = send(
        client.get(format!("{api}/groups/{id}/turns?agent_id={aid}")),
        200,
    )
    .await;
    let last_turn = turns["turns"].as_array().unwrap().last().unwrap();
    assert_eq!(last_turn["origin"], "board");
    assert_eq!(last_turn["source_label"], "Board Inbox · 2 messages");
    let prompt = last_turn["prompt"].as_str().unwrap();
    assert!(!prompt.contains("<workshop-board"), "{prompt}");
    assert!(prompt.contains("first queued"), "{prompt}");
    assert!(prompt.contains("second queued"), "{prompt}");
}
