use super::*;
use reqwest::Method as M;
use serde_json::json;
use std::{
    io::{Read, Write},
    net::TcpListener,
};
use workshop_core::{ChannelSecurityKind, ChannelSecuritySeverity};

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
                json!({"code":0,"tenant_access_token":"mock-tok","expire":7200})
            } else if path.contains("/endpoint") {
                json!({"code":0,"data":{"URL":"wss://127.0.0.1:1"}})
            } else if path.contains("/messages") {
                json!({"code":0,"data":{"message_id":"om_userlock_ok"}})
            } else {
                json!({"code":0,"data":{}})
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
                "name": "userlock-bot",
                "mode": "ingress_and_delivery",
                "delivery_policy": "secretary_only",
                "app_id": "app_mock",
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
        json!({"payload": {"app_id": "app_mock", "app_secret": "secret_mock"}}),
        200,
    )
    .await;
    cid
}

fn clean_deliver_body(key: &str, mode: &str, chat_id: &str) -> Value {
    json!({
        "idempotency_key": key,
        "identity_mode": mode,
        "allow_human_identity": true,
        "action": {
            "action": "send_message",
            "receive_id_type": "chat_id",
            "receive_id": chat_id,
            "msg_type": "text",
            "content": format!("clean message {key}")
        }
    })
}

fn secret_deliver_body(key: &str, mode: &str) -> Value {
    json!({
        "idempotency_key": key,
        "identity_mode": mode,
        "action": {
            "action": "send_message",
            "receive_id_type": "chat_id",
            "receive_id": "oc_userlock",
            "msg_type": "text",
            "content": "postgres://admin:S3cr3tPass99@db.local:5432/app"
        }
    })
}

fn assert_non_delegable_403(code: u16, body: &str) {
    assert_eq!(code, 403, "{body}");
    let val: Value = serde_json::from_str(body).unwrap();
    assert_eq!(val["code"], "user_identity_write_non_delegable", "{body}");
}

#[tokio::test]
async fn user_identity_write_is_non_delegable_and_audited() {
    let env = spawn_env_with_feishu();
    let (sec_id, sec_leader_tok) = make_group(&env, "Desk").await;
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
    let worker = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({"name": "Helper", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let worker_tok = worker["lease_token"].as_str().unwrap().to_string();
    let (_, biz_leader_tok) = make_group(&env, "Biz").await;
    let cid = setup_channel(&env).await;
    let ch_id: ChannelId = cid.parse().unwrap();

    for (tok, key, mode) in [
        (&biz_leader_tok, "biz-user", "user"),
        (&biz_leader_tok, "biz-human", "human"),
        (&deputy_tok, "dep-user", "user"),
        (&worker_tok, "wrk-user", "user"),
    ] {
        let (code, body) = bearer_req(
            &env,
            M::POST,
            &format!("channels/{cid}/deliver"),
            tok,
            Some(clean_deliver_body(key, mode, "oc_userlock_deny")),
        )
        .await;
        assert_non_delegable_403(code, &body);
    }

    let draft_body = json!({
        "target": {"type": "send_message", "receive_id_type": "chat_id", "receive_id": "oc_userlock"},
        "markdown": "draft text",
        "identity_mode": "user"
    });
    let (code, body) = bearer_req(
        &env,
        M::POST,
        &format!("channels/{cid}/drafts"),
        &biz_leader_tok,
        Some(draft_body),
    )
    .await;
    assert_non_delegable_403(code, &body);

    let broker_body = json!({
        "method": "POST",
        "path": "/open-apis/calendar/v4/calendars",
        "idempotency_key": "brk-user",
        "identity_mode": "user"
    });
    let (code, body) = bearer_req(
        &env,
        M::POST,
        &format!("channels/{cid}/broker"),
        &deputy_tok,
        Some(broker_body),
    )
    .await;
    assert_non_delegable_403(code, &body);

    let (code, body) = bearer_req(
        &env,
        M::POST,
        &format!("channels/{cid}/deliver"),
        &sec_leader_tok,
        Some(secret_deliver_body("sec-secret", "user")),
    )
    .await;
    assert_eq!(code, 422, "{body}");

    let (code, body) = bearer_req(
        &env,
        M::POST,
        &format!("channels/{cid}/deliver"),
        &sec_leader_tok,
        Some(clean_deliver_body("sec-clean", "user", "oc_userlock_sec")),
    )
    .await;
    assert_ne!(code, 403, "{body}");
    assert_ne!(code, 422, "{body}");

    let op_secret = env
        .post_raw(
            &format!("channels/{cid}/deliver"),
            secret_deliver_body("op-secret", "user"),
        )
        .await;
    assert_eq!(op_secret.0, 422, "{}", op_secret.1);

    let op_clean = env
        .post_raw(
            &format!("channels/{cid}/deliver"),
            clean_deliver_body("op-clean", "user", "oc_userlock_op"),
        )
        .await;
    assert_ne!(op_clean.0, 403, "{}", op_clean.1);
    assert_ne!(op_clean.0, 422, "{}", op_clean.1);

    let store = workshop_store::Store::open(&env.state.join("workshop.db")).unwrap();
    let events = store.list_security_events(ch_id, None, 50).unwrap();
    let denials: Vec<_> = events
        .iter()
        .filter(|e| {
            e.code == "user_identity_write_non_delegable"
                && e.kind == ChannelSecurityKind::PolicyDenial
                && e.severity == ChannelSecuritySeverity::High
        })
        .collect();
    assert!(
        denials.len() >= 6,
        "expected >= 6 policy denials, got {}",
        denials.len()
    );

    let sec_row = store
        .get_channel_delivery_by_key(ch_id, "sec-clean")
        .unwrap()
        .expect("sec-clean delivery row");
    assert_eq!(sec_row.data["actor_kind"], "user");
    assert!(
        sec_row.data["delegated_by"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );

    let op_row = store
        .get_channel_delivery_by_key(ch_id, "op-clean")
        .unwrap()
        .expect("op-clean delivery row");
    assert_eq!(op_row.data["actor_kind"], "user");
    assert_eq!(op_row.data["delegated_by"], "Operator");
}
