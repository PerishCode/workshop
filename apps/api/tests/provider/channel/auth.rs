use super::*;
use reqwest::Method as M;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
};

struct MockResp {
    status: u16,
    body: String,
}

fn mock_route(req_line: &str, token_calls: &Arc<Mutex<usize>>) -> MockResp {
    if req_line.contains("/oauth/device_authorization") {
        return resp(
            200,
            r#"{"device_code":"dev_code_plain_hidden","user_code":"EFGH-5678","verification_uri":"https://auth.example/device","expires_in":300,"interval":2}"#,
        );
    }
    if req_line.contains("/oauth/token") {
        let mut count = token_calls.lock().unwrap();
        *count += 1;
        return match *count {
            1 => resp(
                200,
                r#"{"access_token":"tok_api_v1_secret","refresh_token":"ref_api_v1_secret","scope":"im:message offline_access","expires_in":3600}"#,
            ),
            _ => resp(502, "truncated-refresh"),
        };
    }
    if req_line.contains("/authen/v1/user_info") {
        return resp(200, r#"{"code":0,"data":{"open_id":"ou_bound"}}"#);
    }
    resp(503, r#"{"code":1,"msg":"unexpected"}"#)
}

fn handle_mock(mut stream: std::net::TcpStream, token_calls: Arc<Mutex<usize>>) {
    let mut buf = [0u8; 8192];
    let n = stream.read(&mut buf).unwrap_or(0);
    let head = String::from_utf8_lossy(&buf[..n]);
    let req_line = head.lines().next().unwrap_or("");
    let reply = mock_route(req_line, &token_calls);
    let resp = format!(
        "HTTP/1.1 {} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        reply.status,
        reply.body.len(),
        reply.body
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn spawn_mock_oauth() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let token_calls = Arc::new(Mutex::new(0usize));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let calls = token_calls.clone();
            std::thread::spawn(move || handle_mock(stream, calls));
        }
    });
    format!("http://{addr}")
}

fn resp(status: u16, body: &str) -> MockResp {
    MockResp {
        status,
        body: body.to_string(),
    }
}

fn setup_env_with_oauth(feishu_base: &str) -> Env {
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
    let port = free_port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_CODEX_BIN", bin.join("codex"))
        .env("WORKSHOP_PI_BIN", bin.join("pi"))
        .env("WORKSHOP_QUOTA_DISABLE", "1")
        .env("WORKSHOP_FEISHU_API_BASE", feishu_base)
        .env_remove("WORKSHOP_WEB_DIR")
        .env_remove("WORKSHOP_AGENT_NAME")
        .env("MOCK_ROOT", &root)
        .args(["--state-dir", state.to_str().unwrap()])
        .args(["--web-dir", web.to_str().unwrap()])
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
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
    Env {
        _dir: dir,
        root,
        state: state.clone(),
        client,
        api: format!("{origin}/api/v1"),
        _daemon: Process(child, state),
    }
}

async fn provision_channel(env: &Env) -> String {
    let ch = env
        .post(
            "channels",
            json!({"name": "oauth-desk", "app_id": "app_mock"}),
            201,
        )
        .await;
    let cid = ch["channel"]["id"].as_str().unwrap().to_string();
    let onboard = env
        .post(&format!("channels/{cid}/onboard"), json!({}), 201)
        .await;
    let iid = onboard["interaction"]["id"].as_str().unwrap();
    env.post(
        &format!("interactions/{iid}/resolve"),
        json!({"payload": {"app_id": "app_mock", "app_secret": "bot_secret_plain"}}),
        200,
    )
    .await;
    cid
}

#[tokio::test]
async fn feishu_auth_routes_rbac_sanitization_and_recovery() {
    let grant_v2 = r#"{"access_token":"tok_api_v2_secret","refresh_token":"ref_api_v2_secret","scope":"im:message offline_access","expires_in":3600}"#;
    let base = spawn_mock_oauth();
    let env = setup_env_with_oauth(&base);
    let (sec_id, sec_leader_tok) = make_group(&env, "SecDesk").await;
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let deputy = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({"name": "Deputy", "harness": "codex", "model": "gpt-5", "tags": ["secretary:deputy"]}),
            201,
        )
        .await;
    let deputy_tok = deputy["lease_token"].as_str().unwrap().to_string();
    let leaf = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({"name": "Leaf", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let leaf_tok = leaf["lease_token"].as_str().unwrap().to_string();
    let (_, biz_leader_tok) = make_group(&env, "BizGroup").await;
    let cid = provision_channel(&env).await;
    let base_path = format!("channels/{cid}/feishu/auth");

    assert_eq!(
        bearer_req(
            &env,
            M::GET,
            &format!("{base_path}/status"),
            &biz_leader_tok,
            None
        )
        .await
        .0,
        403
    );
    assert_eq!(
        bearer_req(
            &env,
            M::GET,
            &format!("{base_path}/status"),
            &deputy_tok,
            None
        )
        .await
        .0,
        200
    );
    for verb in ["login", "poll", "refresh", "recover", "revoke"] {
        let p = format!("{base_path}/{verb}");
        assert_eq!(
            bearer_req(&env, M::POST, &p, &biz_leader_tok, Some(json!({})))
                .await
                .0,
            403
        );
        assert_eq!(
            bearer_req(&env, M::POST, &p, &deputy_tok, Some(json!({})))
                .await
                .0,
            403
        );
        assert_eq!(
            bearer_req(&env, M::POST, &p, &leaf_tok, Some(json!({})))
                .await
                .0,
            403
        );
    }

    let (code, login_raw) = bearer_req(
        &env,
        M::POST,
        &format!("{base_path}/login"),
        &sec_leader_tok,
        Some(json!({"expected_open_id": "ou_bound", "scopes": ["im:message"]})),
    )
    .await;
    assert_eq!(code, 200, "{login_raw}");
    assert!(!login_raw.contains("dev_code_plain_hidden"));
    assert!(!login_raw.contains("bot_secret_plain"));
    let login_json: Value = serde_json::from_str(&login_raw).unwrap();
    let sid = login_json["device_auth"]["session_id"].as_str().unwrap();

    let (code, poll_raw) = bearer_req(
        &env,
        M::POST,
        &format!("{base_path}/poll"),
        &sec_leader_tok,
        Some(json!({"session_id": sid})),
    )
    .await;
    assert_eq!(code, 200, "{poll_raw}");
    assert!(!poll_raw.contains("tok_api_v1_secret"));
    assert!(!poll_raw.contains("ref_api_v1_secret"));
    let poll_json: Value = serde_json::from_str(&poll_raw).unwrap();
    assert_eq!(poll_json["status"], "authorized");
    assert_eq!(poll_json["auth"]["user_status"], "active");
    assert_eq!(poll_json["auth"]["bound_open_id"], "ou_bound");

    let status_val = get_json(&env, &format!("{base_path}/status")).await;
    let status_raw = status_val.to_string();
    assert!(!status_raw.contains("tok_api_v1_secret"));
    assert!(!status_raw.contains("ref_api_v1_secret"));
    assert!(!status_raw.contains("bot_secret_plain"));
    assert_eq!(status_val["auth"]["has_bot_credentials"], true);
    assert_eq!(status_val["auth"]["user_status"], "active");

    let (code, _) = env
        .post_raw(&format!("{base_path}/refresh"), json!({}))
        .await;
    assert_eq!(code, 400);
    let unc = get_json(&env, &format!("{base_path}/status")).await;
    assert_eq!(unc["auth"]["user_status"], "uncertain");
    assert_eq!(unc["auth"]["has_retained_return"], true);

    let (code, _) = env
        .post_raw(&format!("{base_path}/refresh"), json!({}))
        .await;
    assert_eq!(code, 409);

    let rec = env
        .post(
            &format!("{base_path}/recover"),
            json!({"payload": grant_v2, "verified_open_id": "ou_bound"}),
            200,
        )
        .await;
    let rec_raw = rec.to_string();
    assert!(!rec_raw.contains("tok_api_v2_secret"));
    assert!(!rec_raw.contains("ref_api_v2_secret"));
    assert_eq!(rec["auth"]["user_status"], "active");
    assert_eq!(rec["auth"]["has_retained_return"], false);

    let rev = env
        .post(&format!("{base_path}/revoke"), json!({}), 200)
        .await;
    assert_eq!(rev["auth"]["user_status"], "revoked");
    assert_eq!(rev["auth"]["has_retained_return"], false);
}
