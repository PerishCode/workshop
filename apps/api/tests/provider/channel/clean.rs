use super::*;
use serde_json::json;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
};

fn read_chunk(stream: &mut std::net::TcpStream, buffer: &mut [u8]) -> Option<usize> {
    stream.read(buffer).ok().filter(|size| *size > 0)
}

fn parse_req(mut stream: std::net::TcpStream) -> Option<(String, String, Value)> {
    let mut bytes = Vec::new();
    let mut buf = [0; 4096];
    let head_end = loop {
        let n = read_chunk(&mut stream, &mut buf)?;
        bytes.extend_from_slice(&buf[..n]);
        if let Some(pos) = bytes.windows(4).position(|p| p == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let headers = String::from_utf8_lossy(&bytes[..head_end]).into_owned();
    let len = headers
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .and_then(|v| v.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    while bytes.len() < head_end + len {
        let n = read_chunk(&mut stream, &mut buf)?;
        bytes.extend_from_slice(&buf[..n]);
    }
    let first = headers.lines().next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let body = if len == 0 {
        json!({})
    } else {
        serde_json::from_slice(&bytes[head_end..head_end + len]).unwrap_or_else(|_| json!({}))
    };
    Some((method, path, body))
}

fn mock_reply(method: &str, path: &str) -> (u16, Value) {
    if path.contains("tenant_access_token") {
        return (
            200,
            json!({"code":0,"tenant_access_token":"mock-tok","expire":7200}),
        );
    }
    if path.contains("/endpoint") {
        return (200, json!({"code":0,"data":{"URL":"wss://127.0.0.1:1"}}));
    }
    if method == "GET" && path.contains("/chats/oc_mock_p2p/members") {
        let items = json!([
            {"member_id": "ou_mock_bot", "name": "Workshop Bot"},
            {"member_id": "ou_mock_1", "name": "Alice Chen"}
        ]);
        return (
            200,
            json!({"code": 0, "data": {"has_more": false, "items": items}}),
        );
    }
    if method == "GET" && path.contains("/chats/oc_mock_p2p") {
        return (
            200,
            json!({"code": 0, "data": {"name": "", "chat_mode": "p2p"}}),
        );
    }
    if method == "GET" && path.contains("/chats/oc_mock_group/members") {
        let items = json!([{"member_id": "ou_mock_2", "name": "Bob Lin"}]);
        return (
            200,
            json!({"code": 0, "data": {"has_more": false, "items": items}}),
        );
    }
    if method == "GET" && path.contains("/chats/oc_mock_group") {
        return (
            200,
            json!({"code": 0, "data": {"name": "Project Alpha", "chat_mode": "group"}}),
        );
    }
    if method == "GET" && path.contains("/contact/v3/users/ou_mock_3") {
        return (
            200,
            json!({"code": 0, "data": {"user": {"name": "Carol Wu"}}}),
        );
    }
    if method == "GET" && path.contains("/contact/v3/users/ou_mock_denied") {
        return (403, json!({"code": 99991672, "msg": "No permission"}));
    }
    if method == "POST" && path.contains("/messages") && !path.contains("/reactions") {
        return (
            200,
            json!({"code": 0, "data": {"message_id": "om_live_clean"}}),
        );
    }
    (200, json!({"code": 0, "data": {}}))
}

fn spawn_mock_feishu() -> (String, Arc<Mutex<Vec<(String, String)>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let cap = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(64) {
            let Ok(mut stream) = stream else { continue };
            let Some((method, path, _)) = parse_req(stream.try_clone().unwrap()) else {
                continue;
            };
            cap.lock().unwrap().push((method.clone(), path.clone()));
            let (code, body) = mock_reply(&method, &path);
            let raw = body.to_string();
            let reply = format!(
                "HTTP/1.1 {code} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                raw.len(),
                raw
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    (format!("http://{addr}"), seen)
}

fn mock_ingress(
    seq: u64,
    cid: ChannelId,
    chat_id: &str,
    chat_type: &str,
    ext: &str,
    sender_id: &str,
    text: &str,
) -> HostEnvelope {
    HostEnvelope {
        seq,
        event: HostEvent::Ingress(RawIngress {
            channel_id: cid,
            external_id: ext.into(),
            chat_id: chat_id.into(),
            chat_type: chat_type.into(),
            parent_id: None,
            root_id: None,
            anchor_key: format!("thread:{chat_id}/{ext}"),
            sender_id: sender_id.into(),
            sender_name: None,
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

async fn setup_channel(env: &Env, group_id: &str) -> String {
    let ch = env
        .post(
            "channels",
            json!({
                "name": "clean-bot",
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

async fn wait_live_msg(env: &Env, cid: &str, ext: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if let Some(ev) = find_ingress(env, cid, ext).await
                && ev["live_message_id"] == "om_live_clean"
            {
                return ev;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("live status message id")
}

async fn wait_thread_name(env: &Env, cid: &str, chat_id: &str, want: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let page = get_json(env, &format!("channels/{cid}/threads?chat_id={chat_id}")).await;
            if page["threads"]
                .as_array()
                .and_then(|arr| arr.first())
                .is_some_and(|t| t["display_name"] == want)
            {
                return page["threads"][0].clone();
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    })
    .await
    .expect("thread display_name resolved")
}

#[tokio::test]
async fn p97d_live_noise_filtering_and_metadata_resolution() {
    let (base, seen) = spawn_mock_feishu();
    unsafe { std::env::set_var("WORKSHOP_FEISHU_API_BASE", &base) };
    let (env, tx) = setup_env_with_ingress();
    let (sec_id, _) = make_group(&env, "Desk").await;
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let cid_str = setup_channel(&env, &sec_id).await;
    let cid: ChannelId = cid_str.parse().unwrap();

    tx.send(mock_ingress(
        1,
        cid,
        "oc_mock_p2p",
        "p2p",
        "om_in_1",
        "ou_mock_1",
        "status check",
    ))
    .unwrap();
    let ev = wait_live_msg(&env, &cid_str, "om_in_1").await;
    let ingress_id = ev["id"].as_str().unwrap().to_string();

    env.post(
        &format!("channels/{cid_str}/im/status"),
        json!({"ingress_id": ingress_id, "stage": "Inspecting"}),
        200,
    )
    .await;

    let open_thread = wait_thread_name(&env, &cid_str, "oc_mock_p2p", "Alice Chen").await;
    assert_eq!(open_thread["chat_type"], "p2p");
    assert_eq!(open_thread["peer_open_id"], "ou_mock_1");
    assert_eq!(open_thread["peer_name"], "Alice Chen");
    assert_eq!(open_thread["active_live_stage"], "Inspecting");
    assert_eq!(open_thread["outbound_count"], 0);

    let tl_open = get_json(&env, &format!("channels/{cid_str}/threads/oc_mock_p2p")).await;
    let items_open = tl_open["items"].as_array().unwrap();
    assert_eq!(
        items_open
            .iter()
            .filter(|i| i["kind"] == "outbound")
            .count(),
        0
    );
    let inbound_open = items_open.iter().find(|i| i["kind"] == "inbound").unwrap();
    assert_eq!(inbound_open["sender_name"], "Alice Chen");
    assert_eq!(inbound_open["active_live_status"]["stage"], "Inspecting");
    assert!(
        inbound_open["active_live_status"]["updated_at"]
            .as_str()
            .is_some()
    );

    let tl_dbg = get_json(
        &env,
        &format!("channels/{cid_str}/threads/oc_mock_p2p?include_ephemeral=true"),
    )
    .await;
    let ephem_items: Vec<&Value> = tl_dbg["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["kind"] == "outbound" && i["delivery_kind"] == "ephemeral_status")
        .collect();
    assert_eq!(ephem_items.len(), 2);

    let final_card = json!({
        "schema": "2.0",
        "config": {"update_multi": true, "width_mode": "default"},
        "header": {"title": {"tag": "plain_text", "content": "Answer"}, "template": "green"},
        "body": {"elements": [{"tag": "markdown", "content": "All green"}]}
    });
    env.post(
        &format!("channels/{cid_str}/deliver"),
        json!({
            "idempotency_key": "final-clean-1",
            "overwrite_ingress": ingress_id,
            "action": {
                "action": "send_message",
                "receive_id_type": "chat_id",
                "receive_id": "oc_mock_p2p",
                "msg_type": "interactive",
                "content": final_card.to_string()
            }
        }),
        200,
    )
    .await;

    let closed_thread = get_json(
        &env,
        &format!("channels/{cid_str}/threads?chat_id=oc_mock_p2p"),
    )
    .await;
    assert!(closed_thread["threads"][0]["active_live_stage"].is_null());
    assert_eq!(closed_thread["threads"][0]["outbound_count"], 1);

    let tl_closed = get_json(&env, &format!("channels/{cid_str}/threads/oc_mock_p2p")).await;
    let out_closed: Vec<&Value> = tl_closed["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["kind"] == "outbound")
        .collect();
    assert_eq!(out_closed.len(), 1);
    assert_eq!(out_closed[0]["delivery_kind"], "message");
    assert_eq!(out_closed[0]["live_stages_count"], 2);
    assert_eq!(
        out_closed[0]["live_stages"],
        json!(["已收到，正在读取上下文", "Inspecting"])
    );
    let in_closed = tl_closed["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "inbound")
        .unwrap();
    assert!(in_closed["active_live_status"].is_null());

    tx.send(mock_ingress(
        2,
        cid,
        "oc_mock_group",
        "group",
        "om_in_2",
        "ou_mock_3",
        "hi group",
    ))
    .unwrap();
    tx.send(mock_ingress(
        3,
        cid,
        "oc_mock_group",
        "group",
        "om_in_3",
        "ou_mock_denied",
        "hi denied",
    ))
    .unwrap();
    wait_ingress(&env, &cid_str, "om_in_2").await;
    wait_ingress(&env, &cid_str, "om_in_3").await;
    let group_thread = wait_thread_name(&env, &cid_str, "oc_mock_group", "Project Alpha").await;
    assert_eq!(group_thread["chat_type"], "group");
    assert_eq!(group_thread["chat_name"], "Project Alpha");
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let ev3 = find_ingress(&env, &cid_str, "om_in_2").await;
            if ev3.is_some_and(|v| v["sender_name"] == "Carol Wu") {
                return;
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    })
    .await
    .expect("contact/v3 fallback name backfilled");
    let denied_ev = find_ingress(&env, &cid_str, "om_in_3").await.unwrap();
    assert!(denied_ev["sender_name"].is_null());
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .any(|(m, p)| m == "GET" && p.contains("/contact/v3/users/ou_mock_denied"))
    );
}

#[tokio::test]
async fn ironcage_uri_rule_and_clean_urls() {
    let (base, _) = spawn_mock_feishu();
    unsafe { std::env::set_var("WORKSHOP_FEISHU_API_BASE", &base) };
    let (env, _) = setup_env_with_ingress();
    let (sec_id, _) = make_group(&env, "Desk").await;
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let cid = setup_channel(&env, &sec_id).await;
    let clean = env
        .post_raw(
            &format!("channels/{cid}/deliver"),
            json!({
                "idempotency_key": "iron-clean",
                "action": {"action":"send_message", "receive_id_type":"chat_id", "receive_id":"oc_mock_group", "msg_type":"text", "content":"https://example.com/a https://example.com:8443/b role: developer contact user@example.com"}
            }),
        )
        .await;
    assert_ne!(clean.0, 422, "{}", clean.1);
    let blocked = env
        .post_raw(
            &format!("channels/{cid}/deliver"),
            json!({
                "idempotency_key": "iron-uri",
                "action": {"action":"send_message", "receive_id_type":"chat_id", "receive_id":"oc_mock_group", "msg_type":"text", "content":"postgres://admin:S3cr3tPass99@db.local:5432/app"}
            }),
        )
        .await;
    assert_eq!(blocked.0, 422);
    assert!(!blocked.1.contains("S3cr3tPass99"));
    let thread = get_json(&env, &format!("channels/{cid}/threads/oc_mock_group")).await;
    let event = thread["security_events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["code"] == "credential_leak")
        .unwrap();
    let detail = event["detail_json"].as_str().unwrap();
    assert!(detail.contains("\"rule\":\"uri_userinfo\""));
    assert!(!detail.contains("S3cr3tPass99"));
}
