use super::*;
use reqwest::Method;
use std::{
    io::{Read, Write},
    net::TcpListener,
};
use time::OffsetDateTime;
use workshop_core::{
    ChannelId, ChannelSecurityKind, ChannelSecuritySeverity, GroupId, IngressEvent, IngressId,
    IngressStatus,
};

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
            } else if path.contains("/chats/search") {
                json!({"code":0,"data":{"items":[{"chat_id":"oc_alpha","name":"Alpha Room"}]}})
            } else {
                json!({"code":0,"data":{"message_id":"om_alpha"}})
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

async fn bearer(
    env: &Env,
    method: Method,
    path: &str,
    token: &str,
    body: Option<Value>,
) -> (u16, Option<String>, String) {
    let mut req = env
        .client
        .request(method, format!("{}/{path}", env.api))
        .bearer_auth(token);
    if let Some(payload) = body {
        req = req.json(&payload);
    }
    let resp = req.send().await.unwrap();
    let code = resp.status().as_u16();
    let retry_after = resp
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let text = resp.text().await.unwrap();
    (code, retry_after, text)
}

async fn setup_channel(env: &Env) -> String {
    let ch = env
        .post(
            "channels",
            json!({
                "name": "ch-alpha",
                "mode": "ingress_and_delivery",
                "delivery_policy": "secretary_only",
                "app_id": "app_alpha",
                "bot_open_id": "ou_alpha_bot",
                "admin_open_id": "ou_alpha_admin"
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
        json!({"payload": {"app_id": "app_alpha", "app_secret": "secret_alpha_hidden"}}),
        200,
    )
    .await;
    cid
}

fn open_store(state: &std::path::Path) -> workshop_store::Store {
    let path = state.join("workshop.db");
    for _ in 0..80 {
        match workshop_store::Store::open(&path) {
            Ok(db) => return db,
            Err(err) if err.to_string().contains("locked") => {
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(err) => panic!("failed to open store: {err}"),
        }
    }
    workshop_store::Store::open(&path).unwrap()
}

fn seed_ingress(state: &std::path::Path, cid: ChannelId, gid: GroupId) -> IngressId {
    let db = open_store(state);
    let id = IngressId::new();
    let event = IngressEvent {
        id,
        channel_id: cid,
        external_id: "om_seed_alpha".into(),
        chat_id: "oc_alpha".into(),
        chat_type: "group".into(),
        root_id: None,
        parent_id: None,
        anchor_key: "oc_alpha:om_seed_alpha".into(),
        sender_id: "ou_alice".into(),
        sender_name: Some("Alice".into()),
        sender_type: "user".into(),
        mentions: vec![],
        mentioned_bot: false,
        direct_bot_reply: false,
        text: "hello alpha".into(),
        raw_event_type: "im.message.receive_v1".into(),
        msg_type: Some("text".into()),
        raw_payload_json: Some("{}".into()),
        risk_flags: vec![],
        matched_route_ids: vec![],
        posted_group_ids: vec![gid],
        status: IngressStatus::Recorded,
        disposition_reason: None,
        ack_reaction_id: None,
        live_message_id: None,
        live_stages: vec![],
        matched_rule_id: None,
        created_at: OffsetDateTime::now_utc(),
    };
    db.record_ingress(&event).unwrap();
    id
}

fn assert_rate_limited(code: u16, retry_hdr: Option<&str>, body: &str, scope: &str, limit: u64) {
    assert_eq!(code, 429, "{body}");
    let val: Value = serde_json::from_str(body).unwrap();
    assert_eq!(val["code"], "channel_read_rate_limited", "{body}");
    assert_eq!(val["scope"], scope, "{body}");
    assert_eq!(val["limit"], limit, "{body}");
    assert_eq!(val["window_secs"], 60, "{body}");
    let retry_secs = val["retry_after_secs"].as_u64().unwrap();
    assert!(retry_secs >= 1, "{body}");
    assert_eq!(retry_hdr, Some(retry_secs.to_string().as_str()));
}

#[tokio::test]
async fn member_im_read_dual_rate_limit_and_security_boundaries() {
    let base = spawn_mock_feishu();
    let env = setup_env_with(&[
        ("WORKSHOP_FEISHU_API_BASE", &base),
        ("WORKSHOP_CHANNEL_READ_SESSION_LIMIT", "5"),
        ("WORKSHOP_CHANNEL_READ_GROUP_LIMIT", "7"),
        ("WORKSHOP_CHANNEL_READ_WINDOW_SECS", "60"),
    ]);
    let desk = env
        .post(
            "groups",
            json!({"title": "Desk", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let desk_id = desk["group"]["id"].as_str().unwrap().to_string();
    env.patch("settings/secretary", json!({"group_id": desk_id}), 200)
        .await;
    let alpha = env
        .post(
            "groups",
            json!({"title": "Alpha", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let alpha_id = alpha["group"]["id"].as_str().unwrap().to_string();
    let leader_tok = alpha["lease_token"].as_str().unwrap().to_string();
    let worker = env
        .post(
            &format!("groups/{alpha_id}/agents"),
            json!({"name": "Alice", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let worker_tok = worker["lease_token"].as_str().unwrap().to_string();
    let cid = setup_channel(&env).await;
    let ch_id: ChannelId = cid.parse().unwrap();
    let grp_id: GroupId = alpha_id.parse().unwrap();
    let iid = seed_ingress(&env.state, ch_id, grp_id);

    let (code, _, body) = bearer(&env, Method::GET, "channels", &leader_tok, None).await;
    assert_eq!(code, 200, "{body}");
    assert!(!body.contains("secret_alpha_hidden"));
    let (code, _, body) = bearer(
        &env,
        Method::GET,
        &format!("channels/{cid}"),
        &leader_tok,
        None,
    )
    .await;
    assert_eq!(code, 200, "{body}");
    assert!(!body.contains("secret_alpha_hidden"));

    for path in [
        format!("channels/ingress?channel_id={cid}"),
        format!("channels/ingress/{iid}"),
        format!("channels/{cid}/threads"),
        format!("channels/{cid}/threads/oc_alpha"),
    ] {
        let (code, _, body) = bearer(&env, Method::GET, &path, &leader_tok, None).await;
        assert_eq!(code, 200, "{path}: {body}");
    }
    let bot_read = json!({"query": {"action": "search_chats", "query": "Alpha"}});
    let (code, _, body) = bearer(
        &env,
        Method::POST,
        &format!("channels/{cid}/im/read"),
        &leader_tok,
        Some(bot_read.clone()),
    )
    .await;
    assert_eq!(code, 200, "{body}");

    let (code, retry, body) = bearer(
        &env,
        Method::POST,
        &format!("channels/{cid}/im/read"),
        &leader_tok,
        Some(bot_read.clone()),
    )
    .await;
    assert_rate_limited(code, retry.as_deref(), &body, "session", 5);
    let (code2, retry2, body2) = bearer(
        &env,
        Method::POST,
        &format!("channels/{cid}/im/read"),
        &leader_tok,
        Some(bot_read.clone()),
    )
    .await;
    assert_rate_limited(code2, retry2.as_deref(), &body2, "session", 5);

    let (code, _, body) = bearer(&env, Method::GET, "channels", &worker_tok, None).await;
    assert_eq!(code, 200, "{body}");
    let (code, _, body) = bearer(
        &env,
        Method::GET,
        &format!("channels/ingress?channel_id={cid}"),
        &worker_tok,
        None,
    )
    .await;
    assert_eq!(code, 200, "{body}");
    let (code, _, body) = bearer(
        &env,
        Method::POST,
        &format!("channels/{cid}/im/read"),
        &worker_tok,
        Some(bot_read.clone()),
    )
    .await;
    assert_eq!(code, 200, "{body}");
    let (code, retry, body) = bearer(
        &env,
        Method::POST,
        &format!("channels/{cid}/im/read"),
        &worker_tok,
        Some(bot_read.clone()),
    )
    .await;
    assert_rate_limited(code, retry.as_deref(), &body, "group", 7);

    let (op_code, op_body) = env
        .send_raw(
            env.client
                .get(format!("{}/channels/{cid}/threads", env.api)),
        )
        .await;
    assert_eq!(op_code, 200, "{op_body}");

    let (code, _, body) = bearer(
        &env,
        Method::POST,
        &format!("channels/{cid}/deliver"),
        &worker_tok,
        Some(json!({
            "idempotency_key": "k-deny",
            "action": {"action":"send_message","receive_id_type":"chat_id","receive_id":"oc_alpha","msg_type":"text","content":"nope"}
        })),
    )
    .await;
    assert_eq!(code, 403, "{body}");

    let (code, _, body) = bearer(
        &env,
        Method::POST,
        &format!("channels/{cid}/im/read"),
        &worker_tok,
        Some(json!({"query": {"action": "search_chats", "query": "Alpha"}, "actor_kind": "user"})),
    )
    .await;
    assert_eq!(code, 403, "{body}");

    let (code, _, body) = bearer(
        &env,
        Method::PATCH,
        &format!("channels/{cid}/threads/oc_alpha/tags"),
        &worker_tok,
        Some(json!({"tags": ["ops"]})),
    )
    .await;
    assert_eq!(code, 403, "{body}");

    let (code, _, body) = bearer(
        &env,
        Method::PATCH,
        &format!("channels/{cid}/threads/oc_alpha/profile"),
        &worker_tok,
        Some(json!({"purpose": "deny"})),
    )
    .await;
    assert_eq!(code, 403, "{body}");

    let (code, _, body) = bearer(
        &env,
        Method::POST,
        &format!("channels/{cid}/broker"),
        &worker_tok,
        Some(json!({"method": "GET", "path": "/open-apis/calendar/v4/calendars", "raw_api": true})),
    )
    .await;
    assert_eq!(code, 403, "{body}");

    let db = open_store(&env.state);
    let events = db.list_security_events(ch_id, None, 50).unwrap();
    let limited: Vec<_> = events
        .iter()
        .filter(|e| {
            e.code == "channel_read_rate_limited"
                && e.kind == ChannelSecurityKind::PolicyDenial
                && e.severity == ChannelSecuritySeverity::Warning
        })
        .collect();
    assert_eq!(
        limited.len(),
        2,
        "expected 1 session + 1 group event: {limited:?}"
    );
    assert!(limited.iter().any(|e| {
        e.detail_json
            .as_deref()
            .is_some_and(|d| d.contains("\"scope\":\"session\""))
    }));
    assert!(limited.iter().any(|e| {
        e.detail_json
            .as_deref()
            .is_some_and(|d| d.contains("\"scope\":\"group\""))
    }));
}
