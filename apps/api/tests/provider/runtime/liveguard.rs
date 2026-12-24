use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener as StdTcpListener,
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader as TokioBufReader},
    net::{UnixListener, unix::OwnedWriteHalf},
    sync::broadcast,
};
use workshop_channel::{
    CHANNEL_PROTOCOL_VERSION, HandshakeProof, HostEnvelope, HostEvent, HostRequest, HostResponse,
    RawIngress, SessionAuth,
};
use workshop_core::{ChannelId, HostRole};

type SeenRequests = Arc<Mutex<Vec<(String, String, Value)>>>;

async fn write_line<T: serde::Serialize>(writer: &mut OwnedWriteHalf, val: &T) {
    let mut bytes = serde_json::to_vec(val).unwrap();
    bytes.push(b'\n');
    let _ = writer.write_all(&bytes).await;
    let _ = writer.flush().await;
}

fn spawn_mock_ingress(state: &std::path::Path) -> broadcast::Sender<HostEnvelope> {
    let state_dir = state.to_path_buf();
    let (tx, _) = broadcast::channel::<HostEnvelope>(32);
    let tx_loop = tx.clone();
    let (ready, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            let sock = state_dir.join(HostRole::Ingress.socket_name());
            let _ = fs::remove_file(&sock);
            let listener = UnixListener::bind(&sock).unwrap();
            let auth = SessionAuth::from_state_dir(&state_dir);
            ready.send(()).unwrap();
            let mut first = true;
            while let Ok((stream, _)) = listener.accept().await {
                let auth_c = auth.clone();
                let rx = first.then(|| tx_loop.subscribe());
                first = false;
                tokio::spawn(async move { serve_stream(stream, &auth_c, rx).await });
            }
        });
    });
    wait.recv().unwrap();
    tx
}

async fn serve_stream(
    stream: tokio::net::UnixStream,
    auth: &SessionAuth,
    mut rx: Option<broadcast::Receiver<HostEnvelope>>,
) {
    let (read, mut write) = stream.into_split();
    let mut lines = TokioBufReader::new(read).lines();
    let challenge = auth.issue_challenge(HostRole::Ingress, 1).unwrap();
    write_line(&mut write, &challenge).await;
    let Some(proof_line) = lines.next_line().await.ok().flatten() else {
        return;
    };
    let proof: HandshakeProof = serde_json::from_str(&proof_line).unwrap();
    if auth.verify(&challenge, &proof).is_err() {
        return;
    }
    let Some(req_line) = lines.next_line().await.ok().flatten() else {
        return;
    };
    let req: HostRequest = serde_json::from_str(&req_line).unwrap();
    if matches!(req, HostRequest::Status) {
        return;
    }
    let (exe_path, exe_stamp) =
        workshop_channel::exe_identity(std::path::Path::new(env!("CARGO_BIN_EXE_workshopd")));
    let attached = HostResponse::Attached {
        role: HostRole::Ingress,
        pid: std::process::id(),
        protocol_version: CHANNEL_PROTOCOL_VERSION,
        generation: 1,
        connected_channels: 1,
        last_seq: 0,
        exe_path,
        exe_stamp,
    };
    write_line(&mut write, &attached).await;
    if let Some(mut receiver) = rx.take() {
        while let Ok(env) = receiver.recv().await {
            write_line(&mut write, &env).await;
        }
    }
}

fn read_chunk(stream: &mut std::net::TcpStream, buffer: &mut [u8]) -> Option<usize> {
    stream.read(buffer).ok().filter(|size| *size > 0)
}

fn parse_request(mut stream: std::net::TcpStream) -> Option<(String, String, Value)> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 4096];
    let header_end = loop {
        let size = read_chunk(&mut stream, &mut buffer)?;
        bytes.extend_from_slice(&buffer[..size]);
        if let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            break end + 4;
        }
    };
    let headers = String::from_utf8_lossy(&bytes[..header_end]).into_owned();
    let content_length = headers
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .and_then(|v| v.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    while bytes.len() < header_end + content_length {
        let size = read_chunk(&mut stream, &mut buffer)?;
        bytes.extend_from_slice(&buffer[..size]);
    }
    let request = headers.lines().next()?;
    let mut parts = request.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let body = if content_length == 0 {
        json!({})
    } else {
        serde_json::from_slice(&bytes[header_end..header_end + content_length])
            .unwrap_or_else(|_| json!({}))
    };
    Some((method, path, body))
}

fn mock_response(method: &str, path: &str) -> (u16, Value) {
    if path.contains("tenant_access_token") {
        return (
            200,
            json!({"code":0,"tenant_access_token":"mock-token","expire":7200}),
        );
    }
    if path.contains("/endpoint") {
        return (200, json!({"code":0,"data":{"URL":"wss://127.0.0.1:1"}}));
    }
    if method == "POST" && path.contains("/messages") && !path.contains("/reactions") {
        return (200, json!({"code":0,"data":{"message_id":"om_live_1"}}));
    }
    (200, json!({"code":0,"data":{}}))
}

fn mock_feishu() -> (String, SeenRequests) {
    let listener = StdTcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let captured = requests.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(64) {
            let Ok(mut stream) = stream else { continue };
            let Some((method, path, body)) = parse_request(stream.try_clone().unwrap()) else {
                continue;
            };
            captured
                .lock()
                .unwrap()
                .push((method.clone(), path.clone(), body));
            let (status, response) = mock_response(&method, &path);
            let body = response.to_string();
            let reply = format!(
                "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    (format!("http://{address}"), requests)
}

fn setup_guard_env(
    remaining_fraction: f64,
) -> (Env, broadcast::Sender<HostEnvelope>, SeenRequests) {
    let (feishu_base, seen) = mock_feishu();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (state, web, bin) = (root.join("state"), root.join("web"), root.join("bin"));
    for path in [&state, &web, &bin] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(web.join("index.html"), "<html>v1</html>").unwrap();
    let agy_body = format!(
        "#!/bin/sh\necho '{{\"command\":{{\"data\":{{\"groups\":[{{\"name\":\"Model Group\",\"buckets\":[{{\"id\":\"bucket-5h\",\"window\":\"5h\",\"remaining_fraction\":{remaining_fraction},\"reset_time\":\"2026-12-25T00:00:00Z\"}}]}}]}}}}}}'\n"
    );
    for (name, body) in [
        ("codex", SCRIPT),
        ("pi", pi::SCRIPT),
        ("agy", agy_body.as_str()),
    ] {
        let path = bin.join(name);
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let tx = spawn_mock_ingress(&state);
    let port = free_port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_CODEX_BIN", bin.join("codex"))
        .env("WORKSHOP_PI_BIN", bin.join("pi"))
        .env("WORKSHOP_AGY_BIN", bin.join("agy"))
        .env("WORKSHOP_FEISHU_API_BASE", &feishu_base)
        .env("WORKSHOP_LIVE_STATUS_MODE", "immediate_micro")
        .env("WORKSHOP_LIVE_STATUS_DELAY_SECS", "0")
        .env_remove("WORKSHOP_QUOTA_DISABLE")
        .env_remove("WORKSHOP_WEB_DIR")
        .env_remove("WORKSHOP_AGENT_NAME")
        .env("MOCK_ROOT", &root)
        .args(["--state-dir", state.to_str().unwrap()])
        .args(["--web-dir", web.to_str().unwrap()])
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
    let env = Env {
        _dir: dir,
        root,
        state: state.clone(),
        client,
        api: format!("{origin}/api/v1"),
        _daemon: Process(child, state),
    };
    (env, tx, seen)
}

fn inbound(seq: u64, channel_id: ChannelId, ext: &str, text: &str) -> HostEnvelope {
    HostEnvelope {
        seq,
        event: HostEvent::Ingress(RawIngress {
            channel_id,
            external_id: ext.into(),
            chat_id: "oc_guard".into(),
            chat_type: "group".into(),
            parent_id: None,
            root_id: None,
            anchor_key: "oc_guard:root".into(),
            sender_id: "ou_user".into(),
            sender_name: Some("Tester".into()),
            sender_type: "user".into(),
            mentions: Vec::new(),
            mentioned_bot: true,
            text: text.into(),
            raw_event_type: "im.message.receive_v1".into(),
            msg_type: Some("text".into()),
            raw_payload_json: Some(json!({"text": text}).to_string()),
            risk_flags: Vec::new(),
        }),
    }
}

async fn setup_channel(env: &Env) -> (String, String, String) {
    let group = env
        .post(
            "groups",
            json!({"title":"Desk","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let gid = group["group"]["id"].as_str().unwrap().to_string();
    let agent_path = format!("groups/{gid}/agents");
    let worker = env
        .post(
            &agent_path,
            json!({"name":"Fallback","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let worker_id = worker["agent"]["id"].as_str().unwrap();
    let retire_path = format!("{agent_path}/{worker_id}/retire");
    env.post(&retire_path, json!({}), 200).await;
    env.patch("settings/secretary", json!({"group_id": gid}), 200)
        .await;
    let ch = env
        .post(
            "channels",
            json!({
                "name":"guard-ch",
                "mode":"ingress_and_delivery",
                "delivery_policy":"secretary_only",
                "app_id":"app-guard",
                "bot_open_id":"bot-guard",
                "admin_open_id":"admin-guard"
            }),
            201,
        )
        .await;
    let cid = ch["channel"]["id"].as_str().unwrap().to_string();
    let onboard = env
        .post(&format!("channels/{cid}/onboard"), json!({}), 201)
        .await;
    let interaction = onboard["interaction"]["id"].as_str().unwrap();
    let resolve_path = format!("interactions/{interaction}/resolve");
    env.post(
        &resolve_path,
        json!({"payload":{"app_id":"app-guard","app_secret":"secret-guard"}}),
        200,
    )
    .await;
    let route = env
        .post(
            &format!("channels/{cid}/routes"),
            json!({
                "target_group_id": gid,
                "target_agent_id": worker_id,
                "feed_mode": "post_and_wake",
                "allow_wake": true,
                "live_status": true,
                "ack_onit": true,
                "burst_window_ms": 0
            }),
            201,
        )
        .await;
    let rid = route["route"]["id"].as_str().unwrap().to_string();
    (gid, cid, rid)
}

fn find_decided(events: &Value, ext: &str) -> Option<Value> {
    events["events"]
        .as_array()?
        .iter()
        .find(|e| e["external_id"] == ext && e["status"] != "recorded")
        .cloned()
}
async fn wait_ingress(env: &Env, cid: &str, ext: &str) -> Value {
    let url = format!("{}/channels/ingress?channel_id={cid}", env.api);
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let res = env.send(env.client.get(&url), 200).await;
            if let Some(ev) = find_decided(&res, ext) {
                return ev;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap()
}
fn has_live_or_ack_request(seen: &SeenRequests) -> bool {
    seen.lock().unwrap().iter().any(|(method, path, body)| {
        let content = body["content"].as_str().unwrap_or_default();
        (method == "POST" && path.contains("/reactions"))
            || content.contains("处理进度")
            || content.contains("Live status")
    })
}
fn live_rows(env: &Env, cid: ChannelId) -> Vec<workshop_store::channel::live::LiveStatus> {
    let db = workshop_store::Store::open(env.state.join("workshop.db")).unwrap();
    workshop_store::channel::live::list_live_statuses_for_channel(&db, cid).unwrap()
}
#[tokio::test]
async fn quota_shed_circuit_blocked_and_quarantined_never_open_live_or_ack() {
    let (env, tx, seen) = setup_guard_env(0.05);
    let quota = env.post("quota/refresh", json!({}), 200).await;
    assert_eq!(quota["quota"]["providers"][0]["status"], "ok");
    let (_, cid, rid) = setup_channel(&env).await;
    let channel_id: ChannelId = cid.parse().unwrap();
    env.patch(
        &format!("channels/{cid}/circuit"),
        json!({
            "mode": "auto",
            "quota_floor_pct": 25.0,
            "degrade_reply": "Quota low",
            "reply_cooldown_secs": 0
        }),
        200,
    )
    .await;
    tx.send(inbound(1, channel_id, "om_shed", "check deployment"))
        .unwrap();
    let shed = wait_ingress(&env, &cid, "om_shed").await;
    assert_eq!(shed["status"], "quota_shed");
    assert!(shed["live_message_id"].is_null());
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert!(live_rows(&env, channel_id).is_empty());
    assert!(!has_live_or_ack_request(&seen));
    assert!(seen.lock().unwrap().iter().any(|(method, path, body)| {
        method == "POST"
            && path.contains("/messages")
            && body["msg_type"] == "text"
            && body["content"]
                .as_str()
                .is_some_and(|s| s.contains("Quota low"))
    }));
    env.patch(
        &format!("channels/{cid}/circuit"),
        json!({"mode": "open"}),
        200,
    )
    .await;
    tx.send(inbound(2, channel_id, "om_cb", "check again"))
        .unwrap();
    let blocked = wait_ingress(&env, &cid, "om_cb").await;
    assert_eq!(blocked["status"], "circuit_blocked");
    assert!(blocked["live_message_id"].is_null());
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert!(live_rows(&env, channel_id).is_empty());
    assert!(!has_live_or_ack_request(&seen));
    env.patch(
        &format!("channels/{cid}/circuit"),
        json!({"mode": "auto", "quota_floor_pct": 0.0}),
        200,
    )
    .await;
    env.patch(
        &format!("channels/{cid}/routes/{rid}"),
        json!({"allow_wake": false}),
        200,
    )
    .await;
    tx.send(inbound(3, channel_id, "om_quar", "unapproved"))
        .unwrap();
    let quar = wait_ingress(&env, &cid, "om_quar").await;
    assert_eq!(quar["status"], "quarantined");
    assert!(quar["live_message_id"].is_null());
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert!(live_rows(&env, channel_id).is_empty());
    assert!(!has_live_or_ack_request(&seen));
}
#[tokio::test]
async fn allow_wake_opens_live_and_closes_on_terminal_patch() {
    let (env, tx, seen) = setup_guard_env(0.9);
    env.post("quota/refresh", json!({}), 200).await;
    let (_, cid, _) = setup_channel(&env).await;
    let channel_id: ChannelId = cid.parse().unwrap();
    env.patch(
        &format!("channels/{cid}/circuit"),
        json!({"mode": "auto", "quota_floor_pct": 25.0}),
        200,
    )
    .await;
    tx.send(inbound(1, channel_id, "om_ok", "review this"))
        .unwrap();
    let woke = tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let ev = wait_ingress(&env, &cid, "om_ok").await;
            if ev["live_message_id"] == "om_live_1" {
                return ev;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(woke["status"], "woke");
    let rows = live_rows(&env, channel_id);
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].closed);
    assert!(seen.lock().unwrap().iter().any(|(_, _, body)| {
        body["content"]
            .as_str()
            .is_some_and(|s| s.contains("⏳") && !s.contains("\"header\""))
    }));
    let terminal = json!({
        "schema": "2.0",
        "config": {"update_multi": true, "width_mode": "default"},
        "header": {"title": {"tag": "plain_text", "content": "Done"}, "template": "green"},
        "body": {"elements": [{"tag": "markdown", "content": "Final"}]}
    });
    env.post(
        &format!("channels/{cid}/deliver"),
        json!({
            "idempotency_key": "guard-terminal",
            "action": {"action": "patch_card", "message_id": "om_live_1", "card": terminal}
        }),
        200,
    )
    .await;
    let rows_after = live_rows(&env, channel_id);
    assert_eq!(rows_after.len(), 1);
    assert!(rows_after[0].closed);
}
