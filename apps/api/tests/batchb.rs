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
        let _ = self.0.kill();
        let _ = self.0.wait();
        stop_runtime_host(&self.1);
    }
}

struct Env {
    _dir: tempfile::TempDir,
    root: PathBuf,
    client: Client,
    api: String,
    _daemon: Process,
}

const SCRIPT: &str = r#"#!/usr/bin/env python3
import json, os, pathlib, sys
root = pathlib.Path(os.environ["MOCK_ROOT"])
def read():
    line = sys.stdin.readline()
    if not line: sys.exit(0)
    return json.loads(line)
def send(**data):
    print(json.dumps(dict(jsonrpc="2.0", **data)), flush=True)
def reply(msg, **result):
    send(id=msg["id"], result=result)
def notify(method, **params):
    send(method=method, params=params)
reply(read())
read()
start = read()
reply(start, thread=dict(id="codex-thread-b"))
while True:
    req = read()
    if req["method"] != "turn/start":
        continue
    text = req["params"]["input"][0]["text"]
    with open(root / "prompts.jsonl", "a") as fh:
        fh.write(json.dumps(text) + "\n")
    reply(req, turn=dict(id="t1"))
    notify("turn/started", turn=dict(id="t1"))
    notify("turn/completed", turn=dict(id="t1", status="completed"))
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
    let port = free_port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_CODEX_BIN", &mock)
        .env_remove("WORKSHOP_WEB_DIR")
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
        .tls_built_in_root_certs(false)
        .add_root_certificate(Certificate::from_pem(&ca).unwrap())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    Env {
        _dir: dir,
        root,
        client,
        api: format!("{origin}/api/v1"),
        _daemon: Process(child, state),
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

fn read_prompts(path: &PathBuf) -> Option<Vec<String>> {
    let raw = fs::read_to_string(path).ok()?;
    Some(
        raw.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str::<String>(l).unwrap())
            .collect(),
    )
}

async fn wait_prompts(path: &PathBuf, count: usize) -> Vec<String> {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(lines) = read_prompts(path)
                && lines.len() >= count
            {
                return lines;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn p3_delivery_identity_and_p4_soft_retire() {
    let env = setup_env();
    let group = send(
        env.client
            .post(format!("{}/groups", env.api))
            .json(&json!({"title":"BatchB","harness":"codex","model":"test","cwd":env.root})),
        201,
    )
    .await;
    let gid = group["group"]["id"].as_str().unwrap();
    let leader_id = group["leader"]["id"].as_str().unwrap();
    let leader_token = group["lease_token"].as_str().unwrap();

    let w1 = send(
        env.client
            .post(format!("{}/groups/{gid}/agents", env.api))
            .bearer_auth(leader_token)
            .json(&json!({"name":"WorkerA","harness":"codex","model":"test"})),
        201,
    )
    .await;
    let w1_id = w1["agent"]["id"].as_str().unwrap();
    let w1_token = w1["lease_token"].as_str().unwrap();
    assert!(w1["agent"]["retired_at"].is_null());

    let op_spoof = send(
        env.client
            .post(format!("{}/groups/{gid}/posts", env.api))
            .json(&json!({"author_label":"System","origin":"system","body":"spoof attempt"})),
        201,
    )
    .await;
    assert_eq!(op_spoof["post"]["origin"], "human");
    assert!(op_spoof["post"]["system_event"].is_null());

    let agent_post = send(
        env.client
            .post(format!("{}/groups/{gid}/posts", env.api))
            .bearer_auth(leader_token)
            .json(&json!({
                "origin":"system",
                "author_label":"System",
                "body":"@WorkerA review module",
                "mentions":["WorkerA"],
                "wake":true
            })),
        201,
    )
    .await;
    assert_eq!(agent_post["post"]["origin"], "agent");
    assert_eq!(agent_post["post"]["author_agent_id"], leader_id);

    wait_prompts(&env.root.join("prompts.jsonl"), 1).await;

    send(
        env.client
            .post(format!("{}/groups/{gid}/agents/{w1_id}/prompt", env.api))
            .json(&json!({"text":"Raw human text <no-tags>"})),
        200,
    )
    .await;
    wait_prompts(&env.root.join("prompts.jsonl"), 2).await;

    let mat = send(
        env.client
            .post(format!("{}/groups/{gid}/materials", env.api))
            .bearer_auth(leader_token)
            .json(&json!({"name":"spec","kind":"brief","content":"body"})),
        201,
    )
    .await;
    let mid = mat["material"]["id"].as_str().unwrap();

    let task = send(
        env.client
            .post(format!("{}/groups/{gid}/tasks", env.api))
            .bearer_auth(leader_token)
            .json(&json!({
                "kind":"implement",
                "assignee_agent_id":w1_id,
                "title":"W3-A",
                "summary":"Implement P-3",
                "material_ids":[mid],
                "wake":true
            })),
        201,
    )
    .await;
    let tid = task["task"]["id"].as_str().unwrap();

    let wire_prompts = wait_prompts(&env.root.join("prompts.jsonl"), 3).await;
    assert!(wire_prompts[0].starts_with("<workshop-board seq=\"2\""));
    assert!(wire_prompts[0].contains("@WorkerA review module"));
    assert!(wire_prompts[0].ends_with("</workshop-board>"));
    assert_eq!(wire_prompts[1], "Raw human text <no-tags>");
    assert!(
        wire_prompts[2].starts_with(&format!("<workshop-task id=\"{tid}\" kind=\"implement\" action=\"assigned\" from=\"Leader\" materials=\"{mid} (spec)\">")),
        "{}",
        wire_prompts[2]
    );
    assert!(wire_prompts[2].contains("W3-A"));
    assert!(wire_prompts[2].contains("Implement P-3"));
    assert!(wire_prompts[2].ends_with("</workshop-task>"));

    let turns = send(
        env.client
            .get(format!("{}/groups/{gid}/turns?agent_id={w1_id}", env.api)),
        200,
    )
    .await;
    let items = turns["turns"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0]["origin"], "board");
    assert_eq!(items[0]["source_ref"], "board:2");
    assert_eq!(items[0]["prompt"], "@WorkerA review module");
    assert_eq!(items[1]["origin"], "human");
    assert_eq!(items[1]["source_label"], "Operator");
    assert_eq!(items[1]["prompt"], "Raw human text <no-tags>");
    assert_eq!(items[2]["origin"], "task");
    assert_eq!(items[2]["source_label"], "Task · W3-A");
    assert_eq!(items[2]["source_ref"], format!("task:{tid}"));
    assert!(
        !items[2]["prompt"]
            .as_str()
            .unwrap()
            .contains("<workshop-task")
    );

    send(
        env.client
            .post(format!("{}/groups/{gid}/agents/{w1_id}/retire", env.api))
            .bearer_auth(w1_token)
            .json(&json!({})),
        403,
    )
    .await;

    send(
        env.client
            .post(format!(
                "{}/groups/{gid}/agents/{leader_id}/retire",
                env.api
            ))
            .bearer_auth(leader_token)
            .json(&json!({})),
        400,
    )
    .await;

    let retired = send(
        env.client
            .post(format!("{}/groups/{gid}/agents/{w1_id}/retire", env.api))
            .bearer_auth(leader_token)
            .json(&json!({"reason":"completed wave"})),
        200,
    )
    .await;
    assert_eq!(retired["retired"], true);
    assert!(!retired["agent"]["retired_at"].is_null());
    assert_eq!(retired["agent"]["retire_reason"], "completed wave");
    assert!(retired["agent"]["active_lease"].is_null());

    let retired_again = send(
        env.client
            .post(format!("{}/groups/{gid}/agents/{w1_id}/retire", env.api)),
        200,
    )
    .await;
    assert_eq!(retired_again["retired"], true);

    for (suffix, body) in [
        ("prompt", Some(json!({"text":"hi"}))),
        ("rebind", Some(json!({"model":"test"}))),
        ("cancel", None),
        ("stop", None),
    ] {
        let req = env
            .client
            .post(format!("{}/groups/{gid}/agents/{w1_id}/{suffix}", env.api));
        let req = match body {
            Some(b) => req.json(&b),
            None => req,
        };
        let err_reply = req.send().await.unwrap();
        assert_eq!(err_reply.status().as_u16(), 409, "{suffix}");
        let msg: Value = err_reply.json().await.unwrap();
        assert_eq!(msg["error"], "agent is retired");
    }

    let posts = send(
        env.client.get(format!("{}/groups/{gid}/posts", env.api)),
        200,
    )
    .await;
    let retired_posts: Vec<&Value> = posts["posts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["system_event"] == "session_retired")
        .collect();
    assert_eq!(retired_posts.len(), 1);
    assert_eq!(retired_posts[0]["origin"], "system");
    assert_eq!(retired_posts[0]["author_label"], "System");

    let w2 = send(
        env.client
            .post(format!("{}/groups/{gid}/agents", env.api))
            .bearer_auth(leader_token)
            .json(&json!({"name":"WorkerA","harness":"codex","model":"test"})),
        201,
    )
    .await;
    let w2_id = w2["agent"]["id"].as_str().unwrap();
    assert_ne!(w2_id, w1_id);

    let active_list = send(
        env.client
            .get(format!("{}/groups/{gid}/agents?status=active", env.api)),
        200,
    )
    .await;
    assert_eq!(active_list["agents"].as_array().unwrap().len(), 2);

    let retired_list = send(
        env.client
            .get(format!("{}/groups/{gid}/agents?status=retired", env.api)),
        200,
    )
    .await;
    assert_eq!(retired_list["agents"].as_array().unwrap().len(), 1);
    assert_eq!(retired_list["agents"][0]["id"], w1_id);

    let all_list = send(
        env.client
            .get(format!("{}/groups/{gid}/agents?status=all", env.api)),
        200,
    )
    .await;
    assert_eq!(all_list["agents"].as_array().unwrap().len(), 3);

    let detail = send(env.client.get(format!("{}/groups/{gid}", env.api)), 200).await;
    assert_eq!(detail["agents"].as_array().unwrap().len(), 2);
    assert_eq!(detail["retired_agent_count"], 1);
    let detail_all = send(
        env.client
            .get(format!("{}/groups/{gid}?include_retired=true", env.api)),
        200,
    )
    .await;
    assert_eq!(detail_all["agents"].as_array().unwrap().len(), 3);

    let stop_retire = send(
        env.client
            .post(format!("{}/groups/{gid}/agents/{w2_id}/stop", env.api))
            .json(&json!({"retire":true,"reason":"rotated"})),
        200,
    )
    .await;
    assert_eq!(stop_retire["stopped"], true);
    assert_eq!(stop_retire["retired"], true);
    assert_eq!(stop_retire["agent"]["retire_reason"], "rotated");
}
