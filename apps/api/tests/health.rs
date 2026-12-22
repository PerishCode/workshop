use reqwest::{Certificate, Client, RequestBuilder};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::PermissionsExt,
    process::{Child, Command, Stdio},
    time::Duration,
};
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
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
#[tokio::test]
async fn https() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let web = path.join("web");
    fs::create_dir(&web).unwrap();
    fs::write(web.join("index.html"), "Workshop").unwrap();
    let command = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
        cmd.env("WORKSHOP_RUNTIME_MODE", "stub")
            .env_remove("WORKSHOP_WEB_DIR")
            .arg("--state-dir")
            .arg(path)
            .args(["--bind", "127.0.0.1:0", "--host", "workshop.perish"]);
        cmd
    };
    let mut daemon = Process(command().stdout(Stdio::piped()).spawn().unwrap());
    let origin = BufReader::new(daemon.0.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap();
    assert!(!command().output().unwrap().status.success());
    let cert = Certificate::from_pem(&fs::read(path.join("ca.pem")).unwrap()).unwrap();
    let client = Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .add_root_certificate(cert)
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let api = format!("{origin}/api/v1");
    let groups = format!("{api}/groups");
    let health = format!("{api}/health");
    assert_eq!(send(client.get(&health), 200).await["status"], "ready");
    send(client.get(&health).header("host", "evil.test"), 403).await;
    send(
        client.get(&groups).header("sec-fetch-site", "cross-site"),
        403,
    )
    .await;
    send(
        client.get(&groups).header("sec-fetch-site", "same-origin"),
        200,
    )
    .await;
    send(client.get(&groups).bearer_auth("bad.token"), 401).await;
    assert_eq!(
        client
            .get(format!("{origin}/deep"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "Workshop"
    );
    send(client.get(format!("{api}/missing")), 404).await;
    let file = path.join("workshop.db");
    std::os::unix::fs::symlink(&file, web.join("escape")).unwrap();
    send(client.get(format!("{origin}/escape")), 404).await;
    assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    let post = |url: &str| client.post(url);
    let get = |url: &str| client.get(url);
    let del = |url: &str| client.delete(url);
    send(post(&groups).header("origin", "https://evil.test"), 403).await;
    send(
        get(&format!("{api}/events")).header("origin", "https://evil.test"),
        403,
    )
    .await;
    let harnesses = send(get(&format!("{api}/harnesses")), 200).await;
    let list = harnesses["harnesses"].as_array().unwrap();
    assert!(list.len() >= 2);
    for kind in ["codex", "antigravity"] {
        assert!(list.iter().any(|h| h["kind"] == kind), "{kind}");
    }
    let quota = send(get(&format!("{api}/quota")), 200).await;
    assert_eq!(
        quota["quota"],
        json!({"providers":[],"refreshed_at":null,"refreshing":false})
    );
    let quota = send(post(&format!("{api}/quota/refresh")), 200).await;
    assert_eq!(quota["quota"]["providers"].as_array().unwrap().len(), 0);
    send(get(&format!("{api}/dashboard?window=bogus")), 400).await;
    let windowed = send(get(&format!("{api}/dashboard?window=24h")), 200).await;
    assert_eq!(windowed["dashboard"]["window"], "24h");
    let templates = send(get(&format!("{api}/templates")), 200).await;
    assert_eq!(templates["templates"].as_array().unwrap().len(), 6);
    assert_eq!(templates["templates"][0]["name"], "agy-heavy");
    let builtin_id = templates["templates"][0]["id"].as_str().unwrap();
    send(del(&format!("{api}/templates/{builtin_id}")), 409).await;
    let custom = send(
        post(&format!("{api}/templates")).json(&json!({
            "name": "reviewer",
            "harness": "codex",
            "model": "mock",
            "context": "Check diffs."
        })),
        201,
    )
    .await;
    let custom_id = custom["template"]["id"].as_str().unwrap();
    let g = send(
        post(&groups)
            .header("origin", &origin)
            .json(&json!({"title":"Wave","goal":"Ship cleanly"})),
        201,
    )
    .await;
    assert_eq!(g["group"]["goal"], "Ship cleanly");
    assert_eq!(g["group"]["leader_agent_id"], g["leader"]["id"]);
    assert_eq!(g["leader"]["name"], "Leader");
    assert_eq!(g["leader"]["tags"], json!(["system:leader"]));
    let leader_id = g["leader"]["id"].as_str().unwrap();
    let leader_token = g["lease_token"].as_str().unwrap();
    let root = format!("{groups}/{}", g["group"]["id"].as_str().unwrap());
    let agents = format!("{root}/agents");
    let spec = json!({
        "template_id": custom_id,
        "name": "A",
        "tags": ["backend", "review"]
    });
    let a = send(
        client.post(&agents).bearer_auth(leader_token).json(&spec),
        201,
    )
    .await;
    assert_eq!(
        a["agent"]["tags"],
        json!(["system:worker", "backend", "review"])
    );
    assert_eq!(a["agent"]["context"], "Check diffs.");
    send(post(&agents).json(&spec), 409).await;
    let aid = a["agent"]["id"].as_str().unwrap();
    let token = a["lease_token"].as_str().unwrap();
    let agent_url = format!("{agents}/{aid}");
    send(
        client
            .patch(format!("{agent_url}/tags"))
            .bearer_auth(leader_token)
            .json(&json!({"tags": ["qa", "p0"]})),
        200,
    )
    .await;
    let tagged = send(
        client
            .patch(format!("{agent_url}/tags"))
            .json(&json!({"tags": ["qa"]})),
        200,
    )
    .await;
    assert_eq!(tagged["agent"]["tags"], json!(["system:worker", "qa"]));
    send(
        client
            .patch(format!("{agent_url}/tags"))
            .json(&json!({"tags": ["system:leader"]})),
        400,
    )
    .await;
    send(
        client
            .post(&agents)
            .bearer_auth(token)
            .json(&json!({"template_id": custom_id, "name": "B"})),
        403,
    )
    .await;
    send(
        client
            .post(format!("{agents}/{leader_id}/stop"))
            .bearer_auth(leader_token),
        403,
    )
    .await;
    send(
        post(&format!("{agent_url}/prompt")).json(&json!({"text":"test"})),
        200,
    )
    .await;
    send(post(&format!("{agent_url}/cancel")), 200).await;
    let materials = format!("{root}/materials");
    let m = json!({"name":"Proof","kind":"evidence","content":"ok"});
    let first = send(post(&materials).json(&m), 201).await;
    assert_eq!(
        send(post(&materials).json(&m), 201).await["material"]["version"],
        2
    );
    let tasks = format!("{root}/tasks");
    let task = send(
        post(&tasks).json(
            &json!({"kind":"implement","assignee_agent_id":aid,"title":"Task","summary":"test"}),
        ),
        201,
    )
    .await;
    let action = format!(
        "{tasks}/{}/transition",
        task["task"]["id"].as_str().unwrap()
    );
    send(post(&action).json(&json!({"action":"settle"})), 409).await;
    for verb in ["submit", "reject", "repair", "submit", "verify", "settle"] {
        send(
            post(&action).json(
                &json!({"action":verb,"verdict":"ok","material_ids":[first["material"]["id"]]}),
            ),
            200,
        )
        .await;
    }
    let mut stream = get(&format!("{api}/stream?since_seq=0"))
        .send()
        .await
        .unwrap();
    assert_eq!(stream.headers()["content-type"], "text/event-stream");
    let mut buf = String::new();
    while !buf.contains("\"status\":\"settled\"") {
        buf.push_str(std::str::from_utf8(&stream.chunk().await.unwrap().unwrap()).unwrap());
    }
    assert!(!buf.contains(token));
    let posts = format!("{root}/posts");
    let message = json!({"author_label":"user","body":"Live","mentions":["A"],"wake":true});
    let posted = send(post(&posts).json(&message), 201).await;
    assert_eq!(posted["post"]["woke_agent_ids"][0], aid);
    while !buf.contains("post_created") {
        buf.push_str(std::str::from_utf8(&stream.chunk().await.unwrap().unwrap()).unwrap());
    }
    assert!(buf.contains("Live"));
    drop(stream);
    let worker = || {
        client
            .post(&posts)
            .bearer_auth(token)
            .json(&json!({"author_label":"A","body":"Reply"}))
    };
    assert_eq!(send(worker(), 201).await["post"]["author_agent_id"], aid);
    send(
        client
            .post(&groups)
            .bearer_auth(token)
            .json(&json!({"title":"No"})),
        403,
    )
    .await;
    send(
        post(&format!("{agent_url}/cursor")).json(&json!({"last_seq": 2})),
        200,
    )
    .await;
    let newer = send(
        post(&format!("{agent_url}/rebind")).json(&json!({"model":"new"})),
        200,
    )
    .await;
    assert_eq!(newer["lease"]["generation"], 2);
    send(worker(), 401).await;
    let stopped = send(post(&format!("{agent_url}/stop")), 200).await;
    assert_eq!(stopped["stopped"], true);
    assert!(stopped["agent"]["active_lease"].is_null());
    let detail = send(get(&root), 200).await;
    assert_eq!(detail["posts"].as_array().unwrap().len(), 2);
    assert_eq!(detail["cursors"].as_array().unwrap().len(), 1);
    let dash = send(get(&format!("{api}/dashboard")), 200).await;
    assert_eq!(dash["dashboard"]["quality"]["settled_tasks"], 1);
    send(del(&format!("{api}/templates/{custom_id}")), 200).await;
}

#[tokio::test]
async fn leader_cancel_operator_label_and_task_wake() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let web = path.join("web");
    fs::create_dir(&web).unwrap();
    fs::write(web.join("index.html"), "Workshop").unwrap();
    let mut daemon = Process(
        Command::new(env!("CARGO_BIN_EXE_workshopd"))
            .env("WORKSHOP_RUNTIME_MODE", "stub")
            .env_remove("WORKSHOP_WEB_DIR")
            .arg("--state-dir")
            .arg(path)
            .args(["--bind", "127.0.0.1:0", "--host", "workshop.perish"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let origin = BufReader::new(daemon.0.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap();
    let cert = Certificate::from_pem(&fs::read(path.join("ca.pem")).unwrap()).unwrap();
    let client = Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .add_root_certificate(cert)
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let api = format!("{origin}/api/v1");
    let group = send(
        client
            .post(format!("{api}/groups"))
            .json(&json!({"title": "Wake"})),
        201,
    )
    .await;
    let gid = group["group"]["id"].as_str().unwrap();
    let leader_id = group["leader"]["id"].as_str().unwrap();
    let leader_token = group["lease_token"].as_str().unwrap();
    let worker = send(
        client
            .post(format!("{api}/groups/{gid}/agents"))
            .bearer_auth(leader_token)
            .json(&json!({"name": "Dev", "harness": "codex", "model": "mock"})),
        201,
    )
    .await;
    let wid = worker["agent"]["id"].as_str().unwrap();
    let worker_token = worker["lease_token"].as_str().unwrap();
    send(
        client
            .post(format!("{api}/groups/{gid}/agents/{wid}/cancel"))
            .bearer_auth(worker_token),
        403,
    )
    .await;
    send(
        client
            .post(format!("{api}/groups/{gid}/agents/{leader_id}/cancel"))
            .bearer_auth(leader_token),
        403,
    )
    .await;
    send(
        client
            .post(format!("{api}/groups/{gid}/agents/{wid}/cancel"))
            .bearer_auth(leader_token),
        200,
    )
    .await;
    send(
        client.post(format!("{api}/groups/{gid}/agents/{leader_id}/cancel")),
        200,
    )
    .await;
    let op_post = send(
        client
            .post(format!("{api}/groups/{gid}/posts"))
            .json(&json!({"body": "Operator note"})),
        201,
    )
    .await;
    assert_eq!(op_post["post"]["author_label"], "hanyuanxi");
    let mat = send(
        client
            .post(format!("{api}/groups/{gid}/materials"))
            .bearer_auth(leader_token)
            .json(&json!({"name": "plan", "kind": "brief", "content": "details"})),
        201,
    )
    .await;
    let mid = mat["material"]["id"].as_str().unwrap();
    let silent_task = send(
        client
            .post(format!("{api}/groups/{gid}/tasks"))
            .bearer_auth(leader_token)
            .json(&json!({
                "kind": "implement",
                "assignee_agent_id": wid,
                "title": "Silent",
                "summary": "quiet"
            })),
        201,
    )
    .await;
    assert_eq!(
        send(client.get(format!("{api}/groups/{gid}/posts")), 200).await["posts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let woken_task = send(
        client
            .post(format!("{api}/groups/{gid}/tasks"))
            .bearer_auth(leader_token)
            .json(&json!({
                "kind": "implement",
                "assignee_agent_id": wid,
                "title": "Loud",
                "summary": "ping",
                "material_ids": [mid],
                "wake": true
            })),
        201,
    )
    .await;
    let posts = send(client.get(format!("{api}/groups/{gid}/posts")), 200).await["posts"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(posts.len(), 2);
    assert_eq!(posts[1]["author_label"], "System");
    assert_eq!(posts[1]["origin"], "system");
    assert_eq!(posts[1]["system_event"], "task_assigned");
    assert!(posts[1]["author_agent_id"].is_null());
    assert_eq!(posts[1]["woke_agent_ids"], json!([wid]));
    assert_eq!(posts[1]["material_ids"], json!([mid]));
    assert!(posts[1]["body"].as_str().unwrap().contains("@Dev"));
    let wtid = woken_task["task"]["id"].as_str().unwrap();
    send(
        client
            .post(format!("{api}/groups/{gid}/tasks/{wtid}/transition"))
            .bearer_auth(worker_token)
            .json(&json!({"action": "submit", "verdict": "done"})),
        200,
    )
    .await;
    send(
        client
            .post(format!("{api}/groups/{gid}/tasks/{wtid}/transition"))
            .bearer_auth(leader_token)
            .json(&json!({"action": "reject", "verdict": "add tests", "wake": true})),
        200,
    )
    .await;
    let posts = send(client.get(format!("{api}/groups/{gid}/posts")), 200).await["posts"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(posts.len(), 3);
    assert_eq!(posts[2]["author_label"], "System");
    assert_eq!(posts[2]["origin"], "system");
    assert_eq!(posts[2]["system_event"], "task_rejected");
    assert_eq!(posts[2]["woke_agent_ids"], json!([wid]));
    assert!(posts[2]["body"].as_str().unwrap().contains("Rejected task"));
    assert!(posts[2]["body"].as_str().unwrap().contains("add tests"));
    assert_eq!(
        send(
            client.get(format!("{api}/groups/{gid}/tasks?status=rejected")),
            200
        )
        .await["tasks"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        send(
            client.get(format!("{api}/groups/{gid}/materials?name=PLAN&kind=brief")),
            200
        )
        .await["materials"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let _ = silent_task;
}
