use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::atomic::{AtomicUsize, Ordering},
};

fn spawn_mock_feishu() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let counter = std::sync::Arc::new(AtomicUsize::new(1));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let count = counter.clone();
            std::thread::spawn(move || handle_mock_conn(stream, count));
        }
    });
    format!("http://{addr}")
}

fn handle_mock_conn(mut stream: std::net::TcpStream, counter: std::sync::Arc<AtomicUsize>) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        let Ok(n) = stream.read(&mut chunk) else {
            return;
        };
        if n == 0 {
            return;
        }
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
        let Ok(n) = stream.read(&mut chunk) else {
            return;
        };
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let first = head.lines().next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    let reply = if path.contains("tenant_access_token") {
        json!({"code":0,"tenant_access_token":"tok","expire":7200})
    } else if path.contains("/endpoint") {
        json!({"code":0,"data":{"URL":"wss://127.0.0.1:1"}})
    } else if method == "POST" && path.contains("/messages") && !path.contains("/reactions") {
        let id = counter.fetch_add(1, Ordering::Relaxed);
        json!({"code":0,"data":{"message_id": format!("om_cb_{id}")}})
    } else {
        json!({"code":0,"data":{}})
    };
    let body = reply.to_string();
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn mock_ingress(seq: u64, cid: ChannelId, ext: &str, text: &str) -> HostEnvelope {
    HostEnvelope {
        seq,
        event: HostEvent::Ingress(RawIngress {
            channel_id: cid,
            external_id: ext.into(),
            chat_id: format!("oc_{ext}"),
            chat_type: "group".into(),
            root_id: None,
            parent_id: None,
            anchor_key: format!("oc_{ext}:root"),
            sender_id: "ou_user".into(),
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

async fn setup_channel(env: &Env, group_id: &str, alert_agent_id: &str) -> String {
    let ch = env
        .post(
            "channels",
            json!({
                "name": "cb-live",
                "mode": "ingress_and_delivery",
                "delivery_policy": "secretary_only",
                "app_id": "app_mock",
                "bot_open_id": "ou_mock_bot",
                "admin_open_id": "ou_mock_admin",
                "alert_agent_id": alert_agent_id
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
    env.post(
        &format!("channels/{cid}/routes"),
        json!({
            "target_group_id": group_id,
            "feed_mode": "post_and_wake",
            "allow_wake": true,
            "live_status": true,
            "burst_window_ms": 0
        }),
        201,
    )
    .await;
    cid
}

async fn wait_live(env: &Env, cid: &str, ext: &str) -> Value {
    match tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if let Some(ev) = find_ingress(env, cid, ext).await
                && ev["live_message_id"].as_str().is_some()
            {
                return ev;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    {
        Ok(ev) => ev,
        Err(_) => {
            let all = get_json(env, &format!("channels/ingress?channel_id={cid}")).await;
            panic!("live status opened timeout for {ext}: ingress={all}");
        }
    }
}

fn has_stage(ev: &Value, label: &str) -> bool {
    ev["live_stages"]
        .as_array()
        .is_some_and(|arr| arr.iter().any(|s| s["label"] == label))
}

async fn wait_stage(env: &Env, cid: &str, ext: &str, label: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if let Some(ev) = find_ingress(env, cid, ext).await
                && has_stage(&ev, label)
            {
                return ev;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("live stage reached")
}

async fn callback_posts(env: &Env, sec_id: &str) -> Vec<Value> {
    get_json(env, &format!("groups/{sec_id}/posts")).await["posts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["system_event"] == "ingress_callback")
        .cloned()
        .collect()
}

async fn wait_callback_count(env: &Env, sec_id: &str, want: usize) -> Vec<Value> {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let posts = callback_posts(env, sec_id).await;
            if posts.len() >= want {
                return posts;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("callback count reached")
}

fn schema() -> Value {
    json!({"type": "object", "properties": {"decision": {"type": "string", "enum": ["approve", "reject"]}}, "required": ["decision"]})
}

#[tokio::test]
async fn p102b_human_card_defaults_4h_hold_and_honors_override() {
    let env = setup_env_with(&[
        ("WORKSHOP_LIVE_STATUS_MODE", "immediate_micro"),
        ("WORKSHOP_LIVE_STATUS_DELAY_SECS", "0"),
    ]);
    let (gid, leader_tok) = make_group(&env, "SoloGroup").await;
    let body_op = json!({
        "source_group_id": gid,
        "title": "Approve operator action",
        "schema": schema(),
        "target": "operator"
    });
    let res_op = env.post("interactions", body_op, 201).await;
    assert_eq!(res_op["interaction"]["ttl_secs"], 14_400);
    assert_eq!(res_op["interaction"]["on_timeout"], "hold");

    let body_human = json!({
        "source_group_id": gid,
        "title": "Approve human action",
        "schema": schema(),
        "target": "human"
    });
    let res_human = env.post("interactions", body_human, 201).await;
    assert_eq!(res_human["interaction"]["ttl_secs"], 14_400);
    assert_eq!(res_human["interaction"]["on_timeout"], "hold");

    let body_esc = json!({
        "title": "Escalate straight to operator",
        "schema": schema(),
        "route": "escalate"
    });
    let (code, raw) = bearer_req(
        &env,
        reqwest::Method::POST,
        "interactions",
        &leader_tok,
        Some(body_esc),
    )
    .await;
    assert_eq!(code, 201, "{raw}");
    let res_esc: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(res_esc["interaction"]["target"], workshop_core::HUMAN_TAG);
    assert_eq!(res_esc["interaction"]["ttl_secs"], 14_400);
    assert_eq!(res_esc["interaction"]["on_timeout"], "hold");

    let body_override = json!({
        "source_group_id": gid,
        "title": "Explicit TTL override",
        "schema": schema(),
        "target": "operator",
        "ttl_secs": 900,
        "on_timeout": "expire"
    });
    let res_ov = env.post("interactions", body_override, 201).await;
    assert_eq!(res_ov["interaction"]["ttl_secs"], 900);
    assert_eq!(res_ov["interaction"]["on_timeout"], "expire");

    let (sec_id, _) = make_group(&env, "SecDesk").await;
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let body_sec = json!({
        "source_group_id": gid,
        "title": "Internal secretary card",
        "schema": schema(),
        "target": "secretary"
    });
    let res_sec = env.post("interactions", body_sec, 201).await;
    assert_eq!(res_sec["interaction"]["ttl_secs"], 600);
    assert_eq!(res_sec["interaction"]["on_timeout"], "escalate");
}

#[tokio::test]
async fn p102b_callback_exact_dispatch_isolation_and_single_fallback() {
    let base = spawn_mock_feishu();
    unsafe { std::env::set_var("WORKSHOP_FEISHU_API_BASE", &base) };
    let (env, tx) = setup_env_with_ingress();
    let (sec_id, sec_tok) = make_group(&env, "Desk").await;
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let envoy = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({"name": "Envoy", "harness": "codex", "model": "gpt-5", "tags": ["secretary:envoy"]}),
            201,
        )
        .await;
    let envoy_id = envoy["agent"]["id"].as_str().unwrap().to_string();
    let (spec_id, spec_tok) = make_group(&env, "SharedSpec").await;
    let (solo_id, solo_tok) = make_group(&env, "SoloSpec").await;
    let cid_str = setup_channel(&env, &sec_id, &envoy_id).await;
    let cid: ChannelId = cid_str.parse().unwrap();

    tx.send(mock_ingress(1, cid, "om_cb_i1", "task one"))
        .unwrap();
    let i1 = wait_live(&env, &cid_str, "om_cb_i1").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    tx.send(mock_ingress(2, cid, "om_cb_i2", "task two"))
        .unwrap();
    let i2 = wait_ingress(&env, &cid_str, "om_cb_i2").await["id"]
        .as_str()
        .unwrap()
        .to_string();
    tx.send(mock_ingress(3, cid, "om_cb_i3", "solo task"))
        .unwrap();
    let i3 = wait_ingress(&env, &cid_str, "om_cb_i3").await["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (_, d1_raw) = bearer_req(
        &env,
        reqwest::Method::POST,
        "secretary/dispatches",
        &sec_tok,
        Some(json!({"target_group_id": spec_id, "summary": "D1", "body": "one", "source_ingress_id": i1, "trigger": "immediate"})),
    )
    .await;
    let d1 = serde_json::from_str::<Value>(&d1_raw).unwrap()["dispatch"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (_, d2_raw) = bearer_req(
        &env,
        reqwest::Method::POST,
        "secretary/dispatches",
        &sec_tok,
        Some(json!({"target_group_id": spec_id, "summary": "D2", "body": "two", "source_ingress_id": i2, "trigger": "immediate"})),
    )
    .await;
    let d2 = serde_json::from_str::<Value>(&d2_raw).unwrap()["dispatch"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (_, d3_raw) = bearer_req(
        &env,
        reqwest::Method::POST,
        "secretary/dispatches",
        &sec_tok,
        Some(json!({"target_group_id": solo_id, "summary": "D3", "body": "three", "source_ingress_id": i3, "trigger": "immediate"})),
    )
    .await;
    let d3 = serde_json::from_str::<Value>(&d3_raw).unwrap()["dispatch"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (code, _) = bearer_req(
        &env,
        reqwest::Method::POST,
        "interactions",
        &spec_tok,
        Some(json!({"title": "Ambiguous ask", "schema": schema(), "route": "escalate"})),
    )
    .await;
    assert_eq!(code, 201);
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert_eq!(callback_posts(&env, &sec_id).await.len(), 0);
    const AWAITING: &str = "内部核查已完成，正在等待确认";
    assert!(!has_stage(
        &find_ingress(&env, &cid_str, "om_cb_i1").await.unwrap(),
        AWAITING
    ));
    assert!(!has_stage(
        &find_ingress(&env, &cid_str, "om_cb_i2").await.unwrap(),
        AWAITING
    ));

    let (code, _) = bearer_req(
        &env,
        reqwest::Method::POST,
        "interactions",
        &spec_tok,
        Some(json!({"title": "Bound to D2", "schema": schema(), "route": "escalate", "dispatch_id": d2})),
    )
    .await;
    assert_eq!(code, 201);
    let posts_after_d2 = wait_callback_count(&env, &sec_id, 1).await;
    assert_eq!(posts_after_d2.len(), 1);
    let body_d2 = posts_after_d2[0]["body"].as_str().unwrap();
    assert!(body_d2.contains(&d2));
    assert!(body_d2.contains(&i2));
    assert!(!body_d2.contains(&d1));
    assert!(!has_stage(
        &find_ingress(&env, &cid_str, "om_cb_i1").await.unwrap(),
        AWAITING
    ));

    let item = env
        .post(
            &format!("groups/{spec_id}/items"),
            json!({"title": "D1 work item", "lane": "ready", "priority": "p1", "dispatch_id": d1}),
            201,
        )
        .await;
    let iid = item["item"]["id"].as_str().unwrap();
    assert_eq!(item["item"]["dispatch_id"], d1);
    env.patch(
        &format!("groups/{spec_id}/items/{iid}"),
        json!({"lane": "done"}),
        200,
    )
    .await;
    let posts_after_item = wait_callback_count(&env, &sec_id, 2).await;
    assert_eq!(posts_after_item.len(), 2);
    let item_cb = posts_after_item[1]["body"].as_str().unwrap();
    assert!(item_cb.contains("kind=item_done"));
    assert!(item_cb.contains(&d1));
    assert!(item_cb.contains(&i1));
    assert!(!item_cb.contains(&d2));

    let (code, _) = bearer_req(
        &env,
        reqwest::Method::POST,
        "interactions",
        &spec_tok,
        Some(json!({"title": "Bound to D1", "schema": schema(), "route": "escalate", "dispatch_id": d1})),
    )
    .await;
    assert_eq!(code, 201);
    let posts_after_d1 = wait_callback_count(&env, &sec_id, 3).await;
    let body_d1 = posts_after_d1[2]["body"].as_str().unwrap();
    assert!(body_d1.contains(&d1));
    assert!(body_d1.contains(&i1));
    assert!(!body_d1.contains(&d2));
    wait_stage(&env, &cid_str, "om_cb_i1", AWAITING).await;

    let (code, _) = bearer_req(
        &env,
        reqwest::Method::POST,
        "interactions",
        &solo_tok,
        Some(json!({"title": "Solo group ask", "schema": schema(), "route": "escalate"})),
    )
    .await;
    assert_eq!(code, 201);
    let posts_after_solo = wait_callback_count(&env, &sec_id, 4).await;
    assert_eq!(posts_after_solo.len(), 4);
    let solo_cb = posts_after_solo[3]["body"].as_str().unwrap();
    assert!(solo_cb.contains(&d3));
    assert!(solo_cb.contains(&i3));
}
