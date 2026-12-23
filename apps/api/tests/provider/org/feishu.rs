use super::*;
use reqwest::Method as M;
use serde_json::json;
use std::{
    io::{Read, Write},
    net::TcpListener,
};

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

fn spawn_mock_feishu() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            if n == 0 {
                continue;
            }
            let head = String::from_utf8_lossy(&buf[..n]);
            let first = head.lines().next().unwrap_or("");
            let path = first.split_whitespace().nth(1).unwrap_or("");
            let body = if path.contains("tenant_access_token") {
                json!({"code":0,"tenant_access_token":"tok_office_secret_99","expire":7200})
            } else if path.contains("/wiki/v2/spaces/get_node") {
                json!({"code":0,"data":{"node":{"obj_type":"docx","obj_token":"doc_deref_1"}}})
            } else if path.contains("/calendar/v4/calendars") {
                json!({"code":0,"data":{"items":[{"calendar_id":"cal_1"}]}})
            } else {
                json!({"code":0,"data":{"ok":true,"path":path}})
            };
            let payload = body.to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                payload.len(),
                payload
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    format!("http://{addr}")
}

fn spawn_env_with_feishu() -> Env {
    let base = spawn_mock_feishu();
    unsafe {
        std::env::set_var("WORKSHOP_FEISHU_API_BASE", &base);
    }
    setup_env()
}

async fn setup_channel(env: &Env) -> String {
    let ch = env
        .post(
            "channels",
            json!({
                "name": "office-e2e",
                "mode": "ingress_and_delivery",
                "delivery_policy": "secretary_only",
                "app_id": "app_office",
                "bot_open_id": "ou_mock_bot",
                "admin_open_id": "ou_mock_admin"
            }),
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
        json!({"payload": {"app_id": "app_office", "app_secret": "sec_office_raw_99"}}),
        200,
    )
    .await;
    cid
}

async fn seed_secretary(env: &Env) -> (String, String, String, String) {
    let (sec_id, sec_leader_tok) = make_group(env, "Desk").await;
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
    let (_, biz_tok) = make_group(env, "Biz").await;
    (sec_id, sec_leader_tok, deputy_tok, biz_tok)
}

#[tokio::test]
async fn feishu_api_broker_audit_and_permission_gates() {
    let env = spawn_env_with_feishu();
    let (_, sec_leader_tok, deputy_tok, biz_tok) = seed_secretary(&env).await;
    let cid = setup_channel(&env).await;

    let raw_get = json!({
        "method": "GET",
        "path": "/open-apis/calendar/v4/calendars",
        "raw_api": true
    });
    for tok in [&deputy_tok, &biz_tok] {
        let (code, _) = bearer_req(
            &env,
            M::POST,
            &format!("channels/{cid}/broker"),
            tok,
            Some(raw_get.clone()),
        )
        .await;
        assert_eq!(code, 403);
    }

    let (code, body) = bearer_req(
        &env,
        M::POST,
        &format!("channels/{cid}/broker"),
        &sec_leader_tok,
        Some(raw_get),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    let ok_val: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(ok_val["audit"]["allowed"], true);
    assert_eq!(ok_val["audit"]["actor_kind"], "bot");

    for blocked in [
        "/open-apis/auth/v3/tenant_access_token/internal",
        "/open-apis/authen/v1/user_info",
        "/open-apis/application/v6/applications/app_1",
        "/open-apis/security_and_compliance/v1/events",
    ] {
        let (code, body) = env
            .post_raw(
                &format!("channels/{cid}/broker"),
                json!({"method": "GET", "path": blocked, "raw_api": true}),
            )
            .await;
        assert_eq!(code, 403, "{blocked}: {body}");
    }

    let (code, body) = bearer_req(
        &env,
        M::POST,
        &format!("channels/{cid}/broker"),
        &deputy_tok,
        Some(json!({
            "method": "POST",
            "path": "/open-apis/task/v2/tasks",
            "idempotency_key": "brk-dep-deny",
            "identity_mode": "user"
        })),
    )
    .await;
    assert_eq!(code, 403, "{body}");
    let deny_val: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(deny_val["code"], "user_identity_write_non_delegable");

    let audits = get_json(&env, &format!("channels/{cid}/broker/audits?limit=20")).await;
    let rows = audits["audits"].as_array().unwrap();
    assert!(rows.len() >= 5, "expected >= 5 persisted audits: {audits}");
    assert!(rows.iter().any(|r| r["allowed"] == true));
    assert!(rows.iter().any(|r| r["error_code"] == "hard_blocked"));
    let audits_text = audits.to_string();
    assert!(!audits_text.contains("tok_office_secret_99"));
    assert!(!audits_text.contains("sec_office_raw_99"));

    let perm_add = json!({
        "action": {
            "action": "drive_add_permission",
            "token": "doc_1",
            "doc_type": "docx",
            "member_type": "openid",
            "member_id": "usr_1",
            "perm": "view"
        }
    });
    let (code, _) = bearer_req(
        &env,
        M::POST,
        &format!("channels/{cid}/office"),
        &deputy_tok,
        Some(perm_add.clone()),
    )
    .await;
    assert_eq!(code, 403);
    let (code, body) = bearer_req(
        &env,
        M::POST,
        &format!("channels/{cid}/office"),
        &sec_leader_tok,
        Some(perm_add),
    )
    .await;
    assert_eq!(code, 200, "{body}");

    let wiki_node = env
        .post(
            &format!("channels/{cid}/office"),
            json!({"action": {"action": "wiki_get_node", "token": "wik_1"}}),
            200,
        )
        .await;
    assert_eq!(wiki_node["data"]["dereferenced"]["obj_type"], "docx");
    assert_eq!(
        wiki_node["data"]["dereferenced"]["obj_token"],
        "doc_deref_1"
    );

    let (code, body) = bearer_req(
        &env,
        M::POST,
        &format!("channels/{cid}/office"),
        &biz_tok,
        Some(json!({
            "actor_kind": "user",
            "action": {"action": "doc_create", "title": "Blocked"}
        })),
    )
    .await;
    assert_eq!(code, 403, "{body}");
    let denied: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(denied["code"], "user_identity_write_non_delegable");
}
