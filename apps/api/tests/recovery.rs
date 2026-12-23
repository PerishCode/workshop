use reqwest::{Certificate, Client, RequestBuilder};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    path::Path,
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

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn spawn_daemon_env(state: &Path, port: u16, vars: &[(&str, &str)]) -> (Process, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_RUNTIME_MODE", "stub")
        .env_remove("WORKSHOP_WEB_DIR")
        .arg("--state-dir")
        .arg(state)
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::piped());
    for (k, v) in vars {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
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

fn spawn_daemon(state: &Path, port: u16) -> (Process, String) {
    spawn_daemon_env(state, port, &[])
}

fn https_client(state: &Path) -> Client {
    let cert = Certificate::from_pem(&fs::read(state.join("ca.pem")).unwrap()).unwrap();
    Client::builder()
        .no_proxy()
        .pool_max_idle_per_host(0)
        .tls_built_in_root_certs(false)
        .add_root_certificate(cert)
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap()
}

async fn send(req: RequestBuilder, status: u16) -> Value {
    let reply = req.send().await.unwrap();
    let code = reply.status().as_u16();
    let data = reply.text().await.unwrap();
    assert_eq!(code, status, "{data}");
    serde_json::from_str(&data).unwrap()
}

async fn api_call(
    c: &Client,
    api: &str,
    m: &str,
    p: &str,
    tok: Option<&str>,
    b: Option<Value>,
    s: u16,
) -> Value {
    let url = format!("{api}{p}");
    let req = match m {
        "GET" => c.get(url),
        "PATCH" => c.patch(url),
        _ => c.post(url),
    };
    let req = if let Some(t) = tok {
        req.bearer_auth(t)
    } else {
        req
    };
    let req = if let Some(body) = b {
        req.json(&body)
    } else {
        req
    };
    send(req, s).await
}

#[tokio::test]
async fn crash() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let port = free_port();
    let (mut daemon, origin) = spawn_daemon(&state, port);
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
    let group = send(
        client
            .post(format!("{api}/groups"))
            .json(&json!({"title":"crash"})),
        201,
    )
    .await;
    let gid = group["group"]["id"].as_str().unwrap();
    let before = send(client.get(format!("{api}/health")), 200).await;
    assert_eq!(before["active_agents"], 1);
    daemon.0.kill().unwrap();
    daemon.0.wait().unwrap();
    drop(daemon);
    let (_restarted, origin2) = spawn_daemon(&state, port);
    let api2 = format!("{origin2}/api/v1");
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let status = send(client.get(format!("{api2}/health")), 200).await;
            if status["active_agents"] == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    let detail = send(client.get(format!("{api2}/groups/{gid}")), 200).await;
    let leases = detail["leases"].as_array().unwrap();
    assert!(leases.iter().all(|l| l["active"] == false));
    let aid = group["group"]["leader_agent_id"].as_str().unwrap();
    let original = leases[0]["thread_ref"].as_str().unwrap().to_string();
    let resumed = send(
        client
            .post(format!("{api2}/groups/{gid}/agents/{aid}/rebind"))
            .json(&json!({"resume": true})),
        200,
    )
    .await;
    assert_eq!(resumed["lease"]["thread_ref"], original);
    assert_eq!(resumed["lease"]["generation"], 2);
    let current = resumed["agent"]["harness"].as_str().unwrap();
    let other = if current == "codex" {
        "antigravity"
    } else {
        "codex"
    };
    send(
        client
            .post(format!("{api2}/groups/{gid}/agents/{aid}/rebind"))
            .json(&json!({"resume": true, "harness": other})),
        400,
    )
    .await;
    let fresh = send(
        client
            .post(format!("{api2}/groups/{gid}/agents/{aid}/rebind"))
            .json(&json!({})),
        200,
    )
    .await;
    assert_ne!(fresh["lease"]["thread_ref"], original);
    assert_eq!(fresh["lease"]["generation"], 3);
}

fn group_ids(list: &Value) -> Vec<String> {
    list["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["id"].as_str().unwrap().to_string())
        .collect()
}

async fn assert_retired_write_guard(c: &Client, api: &str, g1: &str, aid: &str, wid: &str) {
    let body = json!({"kind": "implement", "assignee_agent_id": wid, "title": "t", "summary": "s"});
    let endpoints = [
        ("PATCH", format!("/groups/{g1}"), json!({"title": "edited"})),
        (
            "POST",
            format!("/groups/{g1}/hint"),
            json!({"action": "mute"}),
        ),
        (
            "POST",
            format!("/groups/{g1}/agents"),
            json!({"name": "E", "harness": "codex", "model": "m"}),
        ),
        (
            "POST",
            format!("/groups/{g1}/agents/{aid}/prompt"),
            json!({"text": "ping"}),
        ),
        (
            "POST",
            format!("/groups/{g1}/agents/{aid}/rebind"),
            json!({}),
        ),
        (
            "POST",
            format!("/groups/{g1}/posts"),
            json!({"body": "blocked"}),
        ),
        ("POST", format!("/groups/{g1}/tasks"), body),
        (
            "POST",
            format!("/groups/{g1}/items"),
            json!({"title": "blocked"}),
        ),
        ("POST", format!("/groups/{g1}/checkouts"), json!({})),
    ];
    for (m, p, b) in endpoints {
        let err = api_call(c, api, m, &p, None, Some(b), 409).await;
        assert_eq!(err["error"], "group is retired", "{p}");
    }
}

#[tokio::test]
async fn group_reorder_retire_guard_and_hint_settings() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let port = free_port();
    let (mut daemon, origin) = spawn_daemon(&state, port);
    let c = https_client(&state);
    let api = format!("{origin}/api/v1");

    let defaults = api_call(&c, &api, "GET", "/settings/hint", None, None, 200).await;
    assert_eq!(defaults["hint"]["enabled"], true);
    assert_eq!(defaults["hint"]["interval_mins"], 30);
    assert_eq!(defaults["hint"]["condition"], "open_work");
    assert_eq!(defaults["hint"]["max_consecutive"], 3);

    api_call(
        &c,
        &api,
        "PATCH",
        "/settings/hint",
        None,
        Some(json!({"interval_mins": 0})),
        400,
    )
    .await;
    api_call(
        &c,
        &api,
        "PATCH",
        "/settings/hint",
        None,
        Some(json!({"message": "   "})),
        400,
    )
    .await;

    let c1 = api_call(
        &c,
        &api,
        "POST",
        "/groups",
        None,
        Some(json!({"title": "One"})),
        201,
    )
    .await;
    let c2 = api_call(
        &c,
        &api,
        "POST",
        "/groups",
        None,
        Some(json!({"title": "Two"})),
        201,
    )
    .await;
    let (g1, g2) = (
        c1["group"]["id"].as_str().unwrap(),
        c2["group"]["id"].as_str().unwrap(),
    );
    let aid1 = c1["group"]["leader_agent_id"].as_str().unwrap();
    let leader_tok = c1["lease_token"].as_str().unwrap();

    let w_req = json!({"name": "Worker", "harness": "codex", "model": "mock"});
    let worker = api_call(
        &c,
        &api,
        "POST",
        &format!("/groups/{g1}/agents"),
        None,
        Some(w_req),
        201,
    )
    .await;
    let (wid, worker_tok) = (
        worker["agent"]["id"].as_str().unwrap(),
        worker["lease_token"].as_str().unwrap(),
    );

    api_call(
        &c,
        &api,
        "GET",
        "/settings/hint",
        Some(worker_tok),
        None,
        200,
    )
    .await;
    let dis = json!({"enabled": false});
    api_call(
        &c,
        &api,
        "PATCH",
        "/settings/hint",
        Some(worker_tok),
        Some(dis),
        403,
    )
    .await;
    let cfg = json!({"interval_mins": 15, "condition": "always", "max_consecutive": 5});
    let patched = api_call(&c, &api, "PATCH", "/settings/hint", None, Some(cfg), 200).await;
    assert_eq!(patched["hint"]["interval_mins"], 15);
    assert_eq!(patched["hint"]["condition"], "always");
    assert_eq!(patched["hint"]["max_consecutive"], 5);

    let gp = format!("/groups/{g1}/hint");
    api_call(
        &c,
        &api,
        "POST",
        &gp,
        Some(worker_tok),
        Some(json!({"action": "mute"})),
        403,
    )
    .await;
    let muted = api_call(
        &c,
        &api,
        "POST",
        &gp,
        Some(leader_tok),
        Some(json!({"action": "mute"})),
        200,
    )
    .await;
    assert_eq!(muted["group"]["hint_muted"], true);
    let snz = json!({"action": "snooze", "snooze_mins": 45, "interval_mins": 10});
    let snoozed = api_call(&c, &api, "POST", &gp, None, Some(snz), 200).await;
    assert_eq!(snoozed["group"]["hint_muted"], false);
    assert!(snoozed["group"]["hint_snoozed_until"].is_string());
    assert_eq!(snoozed["group"]["hint_interval_mins"], 15);
    let unm = json!({"action": "unmute", "interval_mins": null});
    let unmuted = api_call(&c, &api, "POST", &gp, None, Some(unm), 200).await;
    assert!(unmuted["group"]["hint_snoozed_until"].is_null());
    assert!(unmuted["group"]["hint_interval_mins"].is_null());

    let w1h = Some(json!({"cadence": "1h"}));
    api_call(&c, &api, "POST", &gp, Some(worker_tok), w1h, 403).await;
    let c15 = Some(json!({"cadence": "15m"}));
    let r15 = api_call(&c, &api, "POST", &gp, Some(leader_tok), c15, 200).await;
    assert_eq!(r15["group"]["hint_interval_mins"], 15);
    assert_eq!(r15["group"]["hint_muted"], false);
    let cuh = Some(json!({"cadence": "until_human"}));
    let ruh = api_call(&c, &api, "POST", &gp, Some(leader_tok), cuh, 200).await;
    assert_eq!(ruh["group"]["hint_until_human"], true);
    let c24 = Some(json!({"cadence": "24h"}));
    let r24 = api_call(&c, &api, "POST", &gp, Some(leader_tok), c24, 200).await;
    assert_eq!(r24["group"]["hint_interval_mins"], 1440);
    assert_eq!(r24["group"]["hint_until_human"], false);
    let cof = Some(json!({"cadence": "off"}));
    let rof = api_call(&c, &api, "POST", &gp, Some(leader_tok), cof, 200).await;
    assert_eq!(rof["group"]["hint_muted"], true);

    let ord = json!({"group_ids": [g2, g1]});
    let reordered = api_call(&c, &api, "POST", "/groups/reorder", None, Some(ord), 200).await;
    assert_eq!(group_ids(&reordered), vec![g2, g1]);

    daemon.0.kill().unwrap();
    daemon.0.wait().unwrap();
    drop(daemon);
    let (_restarted, origin2) = spawn_daemon(&state, port);
    let api2 = format!("{origin2}/api/v1");
    let listed = api_call(&c, &api2, "GET", "/groups", None, None, 200).await;
    assert_eq!(group_ids(&listed), vec![g2, g1]);

    let ret_body = json!({"reason": "shipped"});
    let retired = api_call(
        &c,
        &api2,
        "POST",
        &format!("/groups/{g1}/retire"),
        None,
        Some(ret_body),
        200,
    )
    .await;
    assert_eq!(retired["group"]["status"], "archived");
    assert_eq!(retired["group"]["retire_reason"], "shipped");
    assert_eq!(retired["group"]["hint_muted"], true);
    assert!(retired["group"]["retired_at"].is_string());

    let active_detail = api_call(&c, &api2, "GET", &format!("/groups/{g1}"), None, None, 200).await;
    assert!(active_detail["agents"].as_array().unwrap().is_empty());
    assert!(active_detail["retired_agent_count"].as_u64().unwrap() >= 2);
    let detail = api_call(
        &c,
        &api2,
        "GET",
        &format!("/groups/{g1}?include_retired=true"),
        None,
        None,
        200,
    )
    .await;
    assert!(
        detail["agents"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["retired_at"].is_string())
    );
    assert!(
        detail["leases"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["active"] == false)
    );

    api_call(
        &c,
        &api2,
        "POST",
        &format!("/groups/{g1}/retire"),
        None,
        Some(json!({})),
        409,
    )
    .await;
    assert_eq!(
        group_ids(&api_call(&c, &api2, "GET", "/groups?status=active", None, None, 200).await),
        vec![g2]
    );
    assert_eq!(
        group_ids(&api_call(&c, &api2, "GET", "/groups?status=retired", None, None, 200).await),
        vec![g1]
    );
    assert_eq!(
        group_ids(&api_call(&c, &api2, "GET", "/groups?status=all", None, None, 200).await),
        vec![g2, g1]
    );

    assert_retired_write_guard(&c, &api2, g1, aid1, wid).await;
    for p in [
        format!("/groups/{g1}"),
        format!("/groups/{g1}/posts"),
        format!("/groups/{g1}/tasks"),
        format!("/groups/{g1}/items"),
    ] {
        api_call(&c, &api2, "GET", &p, None, None, 200).await;
    }
}
