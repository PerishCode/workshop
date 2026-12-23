use super::*;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use time::OffsetDateTime;
use workshop_core::IntakeId;
use workshop_store::Store;

const ENCRYPT_KEY: &str = "enc_intake_test_key";
const SECRET_VAL: &str = "synthetic_secret_value_xyz_98765";
const SSH_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIexampleSyntheticKeyData alice";

type Captured = Arc<Mutex<Vec<(String, String, String)>>>;

fn spawn_mock_feishu() -> (String, Captured) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let counter = Arc::new(AtomicUsize::new(1));
    let log: Captured = Arc::new(Mutex::new(Vec::new()));
    let log_loop = log.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (count, log_c) = (counter.clone(), log_loop.clone());
            std::thread::spawn(move || handle_mock_conn(stream, count, log_c));
        }
    });
    (format!("http://{addr}"), log)
}

fn read_http(stream: &mut std::net::TcpStream) -> Option<(String, String, String)> {
    let (mut buf, mut chunk) = (Vec::new(), [0u8; 4096]);
    let end = loop {
        let n = stream.read(&mut chunk).ok().filter(|&n| n > 0)?;
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..end]).into_owned();
    let len = head
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .and_then(|v| v.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    while buf.len() < end + len {
        let n = stream.read(&mut chunk).ok().filter(|&n| n > 0)?;
        buf.extend_from_slice(&chunk[..n]);
    }
    let mut parts = head.lines().next().unwrap_or("").split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    Some((
        method,
        path,
        String::from_utf8_lossy(&buf[end..end + len]).into_owned(),
    ))
}

fn handle_mock_conn(mut stream: std::net::TcpStream, counter: Arc<AtomicUsize>, log: Captured) {
    let Some((method, path, body_raw)) = read_http(&mut stream) else {
        return;
    };
    if path.contains("/messages") && !path.contains("/reactions") {
        log.lock()
            .unwrap()
            .push((method.clone(), path.clone(), body_raw));
    }
    let reply = if path.contains("tenant_access_token") {
        json!({"code": 0, "tenant_access_token": "tok", "expire": 7200})
    } else if path.contains("/endpoint") {
        json!({"code": 0, "data": {"URL": "wss://127.0.0.1:1"}})
    } else if method == "POST" && path.contains("/messages") && !path.contains("/reactions") {
        let id = counter.fetch_add(1, Ordering::Relaxed);
        json!({"code": 0, "data": {"message_id": format!("om_intake_{id}")}})
    } else {
        json!({"code": 0, "data": {}})
    };
    let body = reply.to_string();
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn spawn_env(feishu_base: &str) -> Env {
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
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_CODEX_BIN", bin.join("codex"))
        .env("WORKSHOP_PI_BIN", bin.join("pi"))
        .env("WORKSHOP_QUOTA_DISABLE", "1")
        .env("WORKSHOP_FEISHU_API_BASE", feishu_base)
        .env("MOCK_ROOT", &root)
        .env_remove("WORKSHOP_WEB_DIR")
        .env_remove("WORKSHOP_AGENT_NAME")
        .args([
            "--state-dir",
            state.to_str().unwrap(),
            "--web-dir",
            web.to_str().unwrap(),
            "--bind",
            &format!("127.0.0.1:{}", free_port()),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let mut child = cmd.spawn().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut origin = String::new();
    reader.read_line(&mut origin).unwrap();
    let origin = origin.trim().to_string();
    std::thread::spawn(
        move || {
            while reader.read_line(&mut String::new()).unwrap_or(0) > 0 {}
        },
    );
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

async fn post_signed(env: &Env, cid: &str, body: Value) -> (u16, String) {
    let (raw, ts, nonce) = (body.to_string(), "1700000000", "cbnonce");
    let mut h = Sha256::new();
    for s in [ts, nonce, ENCRYPT_KEY, &raw] {
        h.update(s.as_bytes());
    }
    let sig = hex::encode(h.finalize());
    let req = env
        .client
        .post(format!("{}/channels/{cid}/callback", env.api))
        .header("content-type", "application/json")
        .header("x-lark-request-timestamp", ts)
        .header("x-lark-request-nonce", nonce)
        .header("x-lark-signature", sig)
        .body(raw);
    env.send_raw(req).await
}

fn decode_card(raw_body: &str) -> Value {
    let outer: Value = serde_json::from_str(raw_body).unwrap();
    match outer.get("content") {
        Some(Value::String(s)) => serde_json::from_str(s).unwrap(),
        Some(v) => v.clone(),
        None => outer,
    }
}

fn find_in_elements(elements: &[Value], name: &str) -> Option<Value> {
    for el in elements {
        if el["name"] == name {
            return Some(el["behaviors"][0]["value"].clone());
        }
        if let Some(children) = el["elements"].as_array()
            && let Some(found) = find_in_elements(children, name)
        {
            return Some(found);
        }
    }
    None
}

fn find_button_value(card: &Value, name: &str) -> Value {
    find_in_elements(card["body"]["elements"].as_array().unwrap(), name)
        .unwrap_or_else(|| panic!("button {name} not found in {card}"))
}

fn leaked(dir: &std::path::Path, needle: &str) -> bool {
    fs::read_dir(dir).unwrap().flatten().any(|entry| {
        let path = entry.path();
        if path.is_dir() {
            return leaked(&path, needle);
        }
        fs::read(&path).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle.as_bytes()))
    })
}

fn patch_count(log: &Captured) -> usize {
    log.lock()
        .unwrap()
        .iter()
        .filter(|(m, _, _)| m == "PATCH")
        .count()
}

fn last_patch(log: &Captured) -> Value {
    let entries = log.lock().unwrap();
    let (_, _, body) = entries
        .iter()
        .rev()
        .find(|(m, _, _)| m == "PATCH")
        .expect("patch card");
    decode_card(body)
}

async fn setup_channel(env: &Env) -> (String, String, String) {
    let group = env
        .post(
            "groups",
            json!({"title": "Desk", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let (gid, tok) = (
        group["group"]["id"].as_str().unwrap().to_string(),
        group["lease_token"].as_str().unwrap().to_string(),
    );
    env.patch("settings/secretary", json!({"group_id": gid}), 200)
        .await;
    let ch = env.post("channels", json!({"name": "intake-live", "mode": "ingress_and_delivery", "delivery_policy": "secretary_only", "app_id": "app_mock", "bot_open_id": "ou_mock_bot", "admin_open_id": "ou_alice"}), 201).await;
    let cid = ch["channel"]["id"].as_str().unwrap().to_string();
    let onboard = env
        .post(&format!("channels/{cid}/onboard"), json!({}), 201)
        .await;
    let iid = onboard["interaction"]["id"].as_str().unwrap();
    env.post(&format!("interactions/{iid}/resolve"), json!({"payload": {"app_id": "app_mock", "app_secret": "secret_mock", "encrypt_key": ENCRYPT_KEY}}), 200).await;
    (gid, tok, cid)
}

async fn create_intake(
    env: &Env,
    cid: &str,
    log: &Captured,
    chat_id: &str,
    title: &str,
) -> (String, Value, String) {
    let before = log.lock().unwrap().len();
    let spec = json!({"chat_id": chat_id, "target_open_id": "ou_alice", "title": title, "summary": "Provide deploy credentials", "field_specs": ["user:text:User:required", "env:select(staging|prod):Environment:required", "ssh_key:public_key:SSH Key:required", "token:secret:SERVICE_TOKEN:required"], "ttl_secs": 900});
    let res = env
        .post(&format!("channels/{cid}/intakes"), spec, 201)
        .await;
    let iid = res["intake"]["id"].as_str().unwrap().to_string();
    let (method, _, body) = log.lock().unwrap()[before].clone();
    assert_eq!(method, "POST");
    let card = decode_card(&body);
    let nonce = find_button_value(&card, "intake_submit")["nonce"]
        .as_str()
        .unwrap()
        .to_string();
    (iid, card, nonce)
}

fn cb_event(intake_id: &str, op: &str, nonce: &str, open_id: &str, form_value: Value) -> Value {
    json!({"event": {"operator": {"open_id": open_id}, "action": {"value": {"intake_id": intake_id, "op": op, "nonce": nonce}, "form_value": form_value}}})
}

fn match_cb<'a>(posts: &'a Value, needle: &str) -> Option<&'a Value> {
    posts["posts"].as_array()?.iter().find(|p| {
        p["system_event"] == "ingress_callback"
            && p["body"].as_str().is_some_and(|b| b.contains(needle))
    })
}

async fn wait_cb(env: &Env, gid: &str, kind: &str) -> Value {
    let needle = format!("kind={kind}");
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let url = format!("{}/groups/{gid}/posts", env.api);
            let posts = env.send(env.client.get(url), 200).await;
            if let Some(hit) = match_cb(&posts, &needle) {
                return hit.clone();
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("callback post arrived")
}

#[tokio::test]
async fn intake_card_invariants_end_to_end() {
    let (base, log) = spawn_mock_feishu();
    let env = spawn_env(&base);
    let (gid, tok, cid) = setup_channel(&env).await;
    for bad in [
        json!({"chat_id": "oc_sample", "target_open_id": "ou_alice", "title": "Short", "field_specs": ["k:secret:K:required"], "ttl_secs": 59}),
        json!({"chat_id": "oc_sample", "target_open_id": "ou_alice", "title": "Long", "field_specs": ["k:secret:K:required"], "ttl_secs": 3601}),
        json!({"chat_id": "oc_sample", "target_open_id": "ou_alice", "title": "Hold", "field_specs": ["k:secret:K:required"], "on_timeout": "hold"}),
    ] {
        let (code, body) = env.post_raw(&format!("channels/{cid}/intakes"), bad).await;
        assert_eq!(code, 400, "{body}");
    }
    let (cancel_id, card, cancel_nonce) =
        create_intake(&env, &cid, &log, "oc_cancel", "Cancel flow").await;
    let body_text = card["body"].to_string();
    assert_eq!(card["schema"], "2.0");
    assert!(card["header"]["title"]["content"].is_string() && body_text.contains("expires_at"));
    assert!(
        body_text.contains("\"tag\":\"form\"") && body_text.contains("\"name\":\"intake_form\"")
    );
    assert!(
        body_text.contains("\"input_type\":\"password\"")
            && body_text.contains("\"tag\":\"select_static\"")
    );
    assert_eq!(find_button_value(&card, "intake_submit")["op"], "submit");
    assert_eq!(find_button_value(&card, "intake_cancel")["op"], "cancel");
    let before = patch_count(&log);
    assert_eq!(
        post_signed(
            &env,
            &cid,
            cb_event(
                &cancel_id,
                "cancel",
                &cancel_nonce,
                "ou_intruder",
                json!({})
            )
        )
        .await
        .0,
        403
    );
    assert_eq!(patch_count(&log), before);
    let bad_key = json!({"user": "alice", "env": "prod", "ssh_key": "not-ssh-key", "token": "abc"});
    assert_eq!(
        post_signed(
            &env,
            &cid,
            cb_event(&cancel_id, "submit", &cancel_nonce, "ou_alice", bad_key)
        )
        .await
        .0,
        400
    );
    assert_eq!(patch_count(&log), before);
    assert_eq!(
        post_signed(
            &env,
            &cid,
            cb_event(&cancel_id, "cancel", &cancel_nonce, "ou_alice", json!({}))
        )
        .await
        .0,
        200
    );
    let cancelled = last_patch(&log).to_string();
    assert!(
        cancelled.contains("已取消（未采集任何数据）") && !cancelled.contains("\"tag\":\"form\"")
    );
    wait_cb(&env, &gid, "intake_cancelled").await;
    let (exp_id, _, exp_nonce) = create_intake(&env, &cid, &log, "oc_expire", "Expire flow").await;
    let db = Store::open(&env.state.join("workshop.db")).unwrap();
    let mut row = db
        .get_intake(exp_id.parse::<IntakeId>().unwrap())
        .unwrap()
        .unwrap();
    row.expires_at = OffsetDateTime::now_utc() - time::Duration::seconds(10);
    db.update_intake(&row).unwrap();
    drop(db);
    assert_eq!(
        post_signed(
            &env,
            &cid,
            cb_event(&exp_id, "cancel", &exp_nonce, "ou_alice", json!({}))
        )
        .await
        .0,
        409
    );
    assert!(
        last_patch(&log)
            .to_string()
            .contains("已超时失效（表单已销毁）")
    );
    wait_cb(&env, &gid, "intake_expired").await;
    let (sub_id, _, sub_nonce) = create_intake(&env, &cid, &log, "oc_sample", "Submit flow").await;
    let ok_form = json!({"user": "alice", "env": "prod", "ssh_key": SSH_KEY, "token": SECRET_VAL});
    let (code, sub_raw) = post_signed(
        &env,
        &cid,
        cb_event(&sub_id, "submit", &sub_nonce, "ou_alice", ok_form.clone()),
    )
    .await;
    assert_eq!(code, 200, "{sub_raw}");
    assert!(!sub_raw.contains(SECRET_VAL));
    let iid = serde_json::from_str::<Value>(&sub_raw).unwrap()["interaction_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        post_signed(
            &env,
            &cid,
            cb_event(&sub_id, "submit", &sub_nonce, "ou_alice", ok_form)
        )
        .await
        .0,
        409
    );
    let view = env
        .send(
            env.client
                .get(format!("{}/channels/{cid}/intakes/{sub_id}", env.api)),
            200,
        )
        .await;
    assert!(!view.to_string().contains(SECRET_VAL) && !view.to_string().contains("action_nonce"));
    let prefix = view["intake"]["sealed_secrets"][0]["sha256_prefix"]
        .as_str()
        .unwrap();
    assert!(
        prefix.starts_with("sha256:") && view["intake"]["sealed_secrets"][0]["burned"] == false
    );
    let patched = last_patch(&log).to_string();
    assert!(
        patched.contains("✓ 已加密密封接收（单次使用后自动焚毁）")
            && patched.contains(&format!("[SEALED · {prefix}"))
    );
    assert!(!patched.contains(SECRET_VAL) && !patched.contains("\"tag\":\"form\""));
    let cb_body = wait_cb(&env, &gid, "intake_submitted").await["body"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(cb_body.contains(&iid) && cb_body.contains("token") && !cb_body.contains(SECRET_VAL));
    let tl = env
        .send(
            env.client
                .get(format!("{}/channels/{cid}/threads/oc_sample", env.api)),
            200,
        )
        .await
        .to_string();
    assert!(
        tl.contains("[SEALED ONE-TIME SECRET · sha256:")
            && !tl.contains(SECRET_VAL)
            && !leaked(&env.state, SECRET_VAL)
    );
    let cpath = format!("{}/interactions/{iid}/consume-secrets", env.api);
    let first = env
        .send(
            env.client
                .post(&cpath)
                .bearer_auth(&tok)
                .json(&json!({"paths": ["$.token"]})),
            200,
        )
        .await;
    assert_eq!(first["values"]["$.token"], SECRET_VAL);
    assert_eq!(
        env.send_raw(
            env.client
                .post(&cpath)
                .bearer_auth(&tok)
                .json(&json!({"paths": ["$.token"]}))
        )
        .await
        .0,
        410
    );
    let after = env
        .send(
            env.client
                .get(format!("{}/channels/intakes/{sub_id}", env.api)),
            200,
        )
        .await;
    assert_eq!(after["intake"]["sealed_secrets"][0]["burned"], true);
}
