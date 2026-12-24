use super::*;
use serde_json::json;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, unix::OwnedWriteHalf},
    sync::broadcast,
};
use workshop_channel::{
    CHANNEL_PROTOCOL_VERSION, HandshakeProof, HostEnvelope, HostEvent, HostRequest, HostResponse,
    RawIngress, SessionAuth,
};
use workshop_core::{ChannelId, HostRole};
mod auth;
mod callback;
mod clean;
mod feishuim;
mod glass;
mod live;
mod liveness;
mod quarantine;
mod userlock;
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
                tokio::spawn(async move { serve_mock_stream(stream, &auth_c, rx).await });
            }
        });
    });
    wait.recv().unwrap();
    tx
}

async fn serve_mock_stream(
    stream: tokio::net::UnixStream,
    auth: &SessionAuth,
    mut rx: Option<broadcast::Receiver<HostEnvelope>>,
) {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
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
    if matches!(req, HostRequest::Status) {
        return;
    }
    write_line(&mut write, &attached).await;
    if let Some(mut receiver) = rx.take() {
        while let Ok(env) = receiver.recv().await {
            write_line(&mut write, &env).await;
        }
    }
}

fn setup_env_with_ingress() -> (Env, broadcast::Sender<HostEnvelope>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (state, web, bin) = (root.join("state"), root.join("web"), root.join("bin"));
    for path in [&state, &web, &bin] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(web.join("index.html"), "<html>v1</html>").unwrap();
    for (name, body) in [("codex", SCRIPT), ("pi", pi::SCRIPT)] {
        let path = bin.join(name);
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let tx = spawn_mock_ingress(&state);
    let port = free_port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_CODEX_BIN", bin.join("codex"))
        .env("WORKSHOP_PI_BIN", bin.join("pi"))
        .env("WORKSHOP_QUOTA_DISABLE", "1")
        .env("WORKSHOP_LIVE_STATUS_MODE", "immediate_micro")
        .env("WORKSHOP_LIVE_STATUS_DELAY_SECS", "0")
        .env_remove("WORKSHOP_WEB_DIR")
        .env_remove("WORKSHOP_AGENT_NAME")
        .env("MOCK_ROOT", &root)
        .args(["--state-dir", state.to_str().unwrap()])
        .args(["--web-dir", web.to_str().unwrap()])
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    if let Ok(base) = std::env::var("WORKSHOP_FEISHU_API_BASE") {
        cmd.env("WORKSHOP_FEISHU_API_BASE", base);
    }
    let mut child = cmd.spawn().unwrap();
    let mut reader = std::io::BufReader::new(child.stdout.take().unwrap());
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
    (env, tx)
}

fn raw_envelope(
    seq: u64,
    channel_id: ChannelId,
    ext: &str,
    sender: &str,
    text: &str,
) -> HostEnvelope {
    HostEnvelope {
        seq,
        event: HostEvent::Ingress(RawIngress {
            channel_id,
            external_id: ext.into(),
            chat_id: "oc_live".into(),
            chat_type: "group".into(),
            parent_id: None,
            root_id: None,
            anchor_key: "oc_live:root".into(),
            sender_id: sender.into(),
            sender_name: Some("Alice".into()),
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

async fn get_json(env: &Env, path: &str) -> Value {
    let req = env.client.get(format!("{}/{path}", env.api));
    env.send(req, 200).await
}

async fn make_group(env: &Env, title: &str) -> (String, String) {
    let g = env
        .post(
            "groups",
            json!({"title": title, "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    (
        g["group"]["id"].as_str().unwrap().to_string(),
        g["lease_token"].as_str().unwrap().to_string(),
    )
}

async fn bearer_req(
    env: &Env,
    method: reqwest::Method,
    path: &str,
    token: &str,
    body: Option<Value>,
) -> (u16, String) {
    let mut req = env
        .client
        .request(method, format!("{}/{path}", env.api))
        .bearer_auth(token);
    if let Some(val) = body {
        req = req.json(&val);
    }
    env.send_raw(req).await
}

async fn find_ingress(env: &Env, ch_id: &str, ext_id: &str) -> Option<Value> {
    let res = get_json(env, &format!("channels/ingress?channel_id={ch_id}")).await;
    res["events"]
        .as_array()?
        .iter()
        .find(|e| e["external_id"] == ext_id && e["status"] != "recorded")
        .cloned()
}

async fn wait_ingress(env: &Env, ch_id: &str, ext_id: &str) -> Value {
    match tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(ev) = find_ingress(env, ch_id, ext_id).await {
                return ev;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    {
        Ok(ev) => ev,
        Err(_) => {
            let res = get_json(env, &format!("channels/ingress?channel_id={ch_id}")).await;
            let seq = fs::read_to_string(env.state.join("channel.seq")).ok();
            panic!("timeout waiting for {ext_id}; seq={seq:?}; ingress={res}");
        }
    }
}

async fn channel_post_count(env: &Env, gid: &str) -> usize {
    let res = get_json(env, &format!("groups/{gid}/posts")).await;
    res["posts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["system_event"] == "channel_ingress")
        .count()
}

#[tokio::test]
async fn channel_lifecycle_and_route_validation() {
    let env = setup_env();
    let created = env.post("channels", json!({"name":"support"}), 201).await;
    let id = created["channel"]["id"].as_str().unwrap();
    assert_eq!(
        get_json(&env, "channels").await["channels"][0]["name"],
        "support"
    );
    let (gid, _) = make_group(&env, "Inbox").await;
    let rej = env
        .post_raw(
            &format!("channels/{id}/routes"),
            json!({"target_group_id":gid,"ack_onit":true}),
        )
        .await;
    assert_eq!(rej.0, 400);
    let onboard = env
        .post(&format!("channels/{id}/onboard"), json!({}), 201)
        .await;
    assert_eq!(onboard["interaction"]["on_timeout"], "hold");
    assert_eq!(onboard["interaction"]["action"]["type"], "onboard_channel");
}

#[tokio::test]
async fn channel_circuit_and_rules_crud_and_auth() {
    use reqwest::Method as M;
    let env = setup_env();
    let (sec_id, leader_tok) = make_group(&env, "Desk").await;
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let aide = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({"name":"Aide","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let member_tok = aide["lease_token"].as_str().unwrap().to_string();
    let (_, other_tok) = make_group(&env, "Other").await;

    let ch = env.post("channels", json!({"name":"ops"}), 201).await;
    let cid = ch["channel"]["id"].as_str().unwrap().to_string();
    let cpath = format!("channels/{cid}/circuit");
    let rpath = format!("channels/{cid}/rules");

    let route = env
        .post(
            &format!("channels/{cid}/routes"),
            json!({"target_group_id": sec_id}),
            201,
        )
        .await;
    let rid = route["route"]["id"].as_str().unwrap().to_string();
    assert_eq!(route["route"]["allow_wake"], false);
    let route_patched = env
        .patch(
            &format!("channels/{cid}/routes/{rid}"),
            json!({"allow_wake": true}),
            200,
        )
        .await;
    assert_eq!(route_patched["route"]["allow_wake"], true);

    let init = get_json(&env, &cpath).await;
    assert_eq!(init["config"]["mode"], "auto");
    assert_eq!(init["config"]["quota_floor_pct"], 25.0);
    assert_eq!(init["status"]["state"], "closed");
    assert_eq!(
        env.patch_raw(&cpath, json!({"quota_floor_pct": 120.0}))
            .await
            .0,
        400
    );

    let patch_body = json!({
        "mode": "open", "per_sender_limit": 2, "quota_floor_pct": 30.0,
        "degrade_reply": "System busy", "quarantine_reply": "Pending allowlist"
    });
    let (code, body) = bearer_req(&env, M::PATCH, &cpath, &leader_tok, Some(patch_body)).await;
    assert_eq!(code, 200, "{body}");
    let updated: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(updated["config"]["mode"], "open");
    assert_eq!(updated["config"]["per_sender_limit"], 2);
    assert_eq!(updated["status"]["state"], "open");
    assert_eq!(updated["config"]["degrade_reply"], "System busy");

    let cleared = env
        .patch(
            &cpath,
            json!({"mode": "auto", "clear_degrade_reply": true}),
            200,
        )
        .await;
    assert_eq!(cleared["config"]["mode"], "auto");
    assert!(cleared["config"]["degrade_reply"].is_null());

    assert_eq!(
        env.post_raw(&rpath, json!({"action": {"type": "static_reply"}}))
            .await
            .0,
        400
    );
    let rule_body = json!({
        "priority": 20, "prefix": "/help",
        "action": {"type": "static_reply", "text": "Help menu"}
    });
    let (code, body) = bearer_req(&env, M::POST, &rpath, &leader_tok, Some(rule_body)).await;
    assert_eq!(code, 201, "{body}");
    let r1: Value = serde_json::from_str(&body).unwrap();
    let r1_id = r1["rule"]["id"].as_str().unwrap().to_string();
    env.post(
        &rpath,
        json!({"priority": 5, "keyword": "ping", "action": {"type": "drop_silent"}}),
        201,
    )
    .await;

    let (code, body) = bearer_req(&env, M::GET, &rpath, &member_tok, None).await;
    assert_eq!(code, 200, "{body}");
    let rules: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(rules["rules"][0]["priority"], 5);
    assert_eq!(rules["rules"][1]["priority"], 20);
    assert_eq!(
        bearer_req(&env, M::GET, &cpath, &member_tok, None).await.0,
        200
    );
    assert_eq!(
        bearer_req(
            &env,
            M::PATCH,
            &cpath,
            &member_tok,
            Some(json!({"mode": "open"}))
        )
        .await
        .0,
        403
    );
    assert_eq!(
        bearer_req(&env, M::GET, &cpath, &other_tok, None).await.0,
        403
    );

    let patched_rule = env
        .patch(
            &format!("{rpath}/{r1_id}"),
            json!({"priority": 1, "clear_prefix": true, "keyword": "help"}),
            200,
        )
        .await;
    assert_eq!(patched_rule["rule"]["priority"], 1);
    assert!(patched_rule["rule"]["prefix"].is_null());
    assert_eq!(patched_rule["rule"]["keyword"], "help");

    let del_req = env.client.delete(format!("{}/{rpath}/{r1_id}", env.api));
    assert_eq!(env.send(del_req, 200).await["deleted"], true);
}

#[tokio::test]
async fn channel_pump_enforces_zero_token_rules_quarantine_and_breaker() {
    let (env, tx) = setup_env_with_ingress();
    let (gid, _) = make_group(&env, "Triage").await;
    let ch = env.post("channels", json!({"name":"chat-live"}), 201).await;
    let cid_str = ch["channel"]["id"].as_str().unwrap().to_string();
    let cid: ChannelId = cid_str.parse().unwrap();

    let route = env
        .post(
            &format!("channels/{cid_str}/routes"),
            json!({"target_group_id": gid, "feed_mode": "post_and_wake"}),
            201,
        )
        .await;
    let rid = route["route"]["id"].as_str().unwrap().to_string();
    assert_eq!(route["route"]["allow_wake"], false);

    env.post(
        &format!("channels/{cid_str}/rules"),
        json!({"priority": 10, "prefix": "/help", "action": {"type": "static_reply", "text": "Zero-token help"}, "cooldown_secs": 0}),
        201,
    )
    .await;

    tx.send(raw_envelope(1, cid, "om_help", "ou_1", "/help"))
        .unwrap();
    let ev_help = wait_ingress(&env, &cid_str, "om_help").await;
    assert_eq!(ev_help["status"], "handled_0token");
    assert!(ev_help["posted_group_ids"].as_array().unwrap().is_empty());
    tx.send(raw_envelope(2, cid, "om_quar", "ou_1", "hello triage"))
        .unwrap();
    let ev_quar = wait_ingress(&env, &cid_str, "om_quar").await;
    assert_eq!(ev_quar["status"], "quarantined");
    assert!(ev_quar["posted_group_ids"].as_array().unwrap().is_empty());
    assert_eq!(channel_post_count(&env, &gid).await, 0);
    env.patch(
        &format!("channels/{cid_str}/routes/{rid}"),
        json!({"allow_wake": true, "feed_mode": "post_and_wake", "burst_window_ms": 0}),
        200,
    )
    .await;
    env.patch(&format!("channels/{cid_str}/circuit"), json!({"mode": "auto", "per_sender_limit": 1, "per_sender_window_secs": 600, "cooldown_secs": 300, "degrade_reply": "Rate limited"}), 200).await;
    tx.send(raw_envelope(3, cid, "om_wake1", "ou_1", "deploy now"))
        .unwrap();
    let ev_w1 = wait_ingress(&env, &cid_str, "om_wake1").await;
    assert_eq!(ev_w1["status"], "woke");
    assert_eq!(ev_w1["posted_group_ids"], json!([gid]));
    tx.send(raw_envelope(4, cid, "om_trip", "ou_1", "deploy again"))
        .unwrap();
    let ev_trip = wait_ingress(&env, &cid_str, "om_trip").await;
    assert_eq!(ev_trip["status"], "circuit_blocked");
    assert!(ev_trip["posted_group_ids"].as_array().unwrap().is_empty());
    let circuit = get_json(&env, &format!("channels/{cid_str}/circuit")).await;
    assert_eq!(circuit["status"]["state"], "open");
    assert_eq!(circuit["status"]["handled_0token_today"], 1);
    assert_eq!(circuit["status"]["blocked_today"], 2);
    assert_eq!(circuit["status"]["wakes_today"], 1);
    env.patch(
        &format!("channels/{cid_str}/circuit"),
        json!({"mode": "open"}),
        200,
    )
    .await;
    tx.send(raw_envelope(5, cid, "om_manual", "ou_2", "another sender"))
        .unwrap();
    let ev_manual = wait_ingress(&env, &cid_str, "om_manual").await;
    assert_eq!(ev_manual["status"], "circuit_blocked");
    assert_eq!(channel_post_count(&env, &gid).await, 1);
}
