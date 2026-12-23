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
    if method == "POST" && path.contains("/messages") && !path.contains("/reactions") {
        return (
            200,
            json!({"code": 0, "data": {"message_id": "om_live_p99"}}),
        );
    }
    (200, json!({"code": 0, "data": {}}))
}

fn spawn_mock_feishu() -> (String, Arc<Mutex<Vec<(String, String, Value)>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let cap = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(128) {
            let Ok(mut stream) = stream else { continue };
            let Some((method, path, body)) = parse_req(stream.try_clone().unwrap()) else {
                continue;
            };
            cap.lock()
                .unwrap()
                .push((method.clone(), path.clone(), body));
            let (code, reply_body) = mock_reply(&method, &path);
            let raw = reply_body.to_string();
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

fn mock_ingress(seq: u64, cid: ChannelId, ext: &str, text: &str) -> HostEnvelope {
    HostEnvelope {
        seq,
        event: HostEvent::Ingress(RawIngress {
            channel_id: cid,
            external_id: ext.into(),
            chat_id: "oc_mock_p99".into(),
            chat_type: "group".into(),
            parent_id: None,
            root_id: None,
            anchor_key: format!("thread:oc_mock_p99/{ext}"),
            sender_id: "ou_mock_user".into(),
            sender_name: Some("Mock User".into()),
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

async fn setup_channel(env: &Env, group_id: &str, envoy_id: &str) -> String {
    let ch = env
        .post(
            "channels",
            json!({
                "name": "p99-bot",
                "mode": "ingress_and_delivery",
                "delivery_policy": "secretary_only",
                "app_id": "app_mock",
                "bot_open_id": "ou_mock_bot",
                "admin_open_id": "ou_mock_admin",
                "alert_agent_id": envoy_id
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
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if let Some(ev) = find_ingress(env, cid, ext).await
                && ev["live_message_id"] == "om_live_p99"
            {
                return ev;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("live status opened")
}

fn has_stage(ev: &Value, want: &str) -> bool {
    ev["live_stages"]
        .as_array()
        .is_some_and(|arr| arr.iter().any(|s| s["label"] == want))
}

async fn wait_stage(env: &Env, cid: &str, ext: &str, want: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if let Some(ev) = find_ingress(env, cid, ext).await
                && has_stage(&ev, want)
            {
                return ev;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("live stage reached")
}

fn find_callback<'a>(posts: &'a Value, needle: &str) -> &'a Value {
    posts["posts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| {
            p["system_event"] == "ingress_callback"
                && p["body"].as_str().unwrap_or("").contains(needle)
        })
        .unwrap_or_else(|| panic!("ingress_callback post containing {needle}"))
}

async fn wait_patch_contains(
    seen: &Arc<Mutex<Vec<(String, String, Value)>>>,
    needle: &str,
) -> String {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let joined = patch_cards(seen).join("\n");
            if joined.contains(needle) {
                return joined;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("patch card containing {needle}"))
}

fn patch_cards(seen: &Arc<Mutex<Vec<(String, String, Value)>>>) -> Vec<String> {
    seen.lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _)| m == "PATCH" && p.ends_with("/messages/om_live_p99"))
        .filter_map(|(_, _, body)| body["content"].as_str().map(String::from))
        .collect()
}

#[tokio::test]
async fn p99_progress_cli_route_auth_ironcage_and_ingress_callbacks() {
    let (base, seen) = spawn_mock_feishu();
    unsafe { std::env::set_var("WORKSHOP_FEISHU_API_BASE", &base) };
    let (env, tx) = setup_env_with_ingress();
    let (sec_id, sec_leader_tok) = make_group(&env, "Desk").await;
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let envoy = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({"name":"Envoy","harness":"codex","model":"gpt-5","tags":["secretary:envoy"]}),
            201,
        )
        .await;
    let envoy_id = envoy["agent"]["id"].as_str().unwrap().to_string();
    let envoy_tok = envoy["lease_token"].as_str().unwrap().to_string();
    let (spec_id, spec_leader_tok) = make_group(&env, "SpecialistAlpha").await;
    let (other_id, other_tok) = make_group(&env, "UnrelatedGroup").await;
    let _ = other_id;
    let cid_str = setup_channel(&env, &sec_id, &envoy_id).await;
    let cid: ChannelId = cid_str.parse().unwrap();

    tx.send(mock_ingress(1, cid, "om_p99_1", "investigate issue"))
        .unwrap();
    let opened = wait_live(&env, &cid_str, "om_p99_1").await;
    let ingress_id = opened["id"].as_str().unwrap().to_string();
    assert_eq!(opened["live_stages"][0]["label"], "已收到，正在读取上下文");

    let unauth = env
        .send_raw(
            env.client
                .post(format!("{}/channels/im/progress", env.api))
                .bearer_auth(&other_tok)
                .json(&json!({"ingress_id": ingress_id, "label": "越权更新"})),
        )
        .await;
    assert_eq!(unauth.0, 403, "{}", unauth.1);

    let blocked_path = env
        .send_raw(
            env.client
                .post(format!("{}/channels/im/progress", env.api))
                .bearer_auth(&envoy_tok)
                .json(&json!({"ingress_id": ingress_id, "label": "读取 /Users/alice/secret"})),
        )
        .await;
    assert_eq!(blocked_path.0, 422, "{}", blocked_path.1);

    let fake_key = format!("验证 {}{}", "sk-", "abcdefghijklmnopqrstuvwx");
    let key_body = json!({"ingress_id": ingress_id, "label": fake_key});
    let blocked_key = env
        .send_raw(
            env.client
                .post(format!("{}/channels/im/progress", env.api))
                .bearer_auth(&envoy_tok)
                .json(&key_body),
        )
        .await;
    assert_eq!(blocked_key.0, 422, "{}", blocked_key.1);

    let ok_body = json!({
        "ingress_id": ingress_id,
        "label": "正在核查关联记录",
        "eta": "2~3 分钟"
    });
    let ok_prog = env
        .send_raw(
            env.client
                .post(format!("{}/channels/im/progress", env.api))
                .bearer_auth(&envoy_tok)
                .json(&ok_body),
        )
        .await;
    assert_eq!(ok_prog.0, 200, "{}", ok_prog.1);
    let ok_json: Value = serde_json::from_str(&ok_prog.1).unwrap();
    assert_eq!(ok_json["status"], "updated");
    assert_eq!(ok_json["patched"], true);
    assert_eq!(ok_json["channel_id"], cid_str);
    let cards = patch_cards(&seen);
    assert!(cards.iter().any(|c| c.contains("处理进度")
        && c.contains("正在核查关联记录")
        && c.contains("预计耗时：2~3 分钟")
        && c.contains("更新")));

    let open_thread = get_json(
        &env,
        &format!("channels/{cid_str}/threads?chat_id=oc_mock_p99"),
    )
    .await;
    assert_eq!(open_thread["threads"][0]["outbound_count"], 0);
    assert_eq!(
        open_thread["threads"][0]["active_live_stage"],
        "正在核查关联记录"
    );
    let sum_live = &open_thread["threads"][0]["live_status"];
    assert_eq!(sum_live["closed"], false);
    assert_eq!(sum_live["stage"], "正在核查关联记录");
    assert_eq!(sum_live["label"], "正在核查关联记录");
    assert_eq!(sum_live["eta"], "2~3 分钟");
    assert!(sum_live["updated_at"].as_str().is_some());
    let open_tl = get_json(&env, &format!("channels/{cid_str}/threads/oc_mock_p99")).await;
    let in_open = open_tl["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "inbound")
        .unwrap();
    assert_eq!(in_open["active_live_status"]["stage"], "正在核查关联记录");
    assert_eq!(in_open["live_status"]["closed"], false);
    assert_eq!(in_open["live_status"]["stage"], "正在核查关联记录");
    assert_eq!(in_open["live_status"]["label"], "正在核查关联记录");
    assert_eq!(in_open["live_status"]["eta"], "2~3 分钟");
    assert!(in_open["live_status"]["updated_at"].as_str().is_some());

    let dispatch_body = json!({
        "target_group_id": spec_id,
        "summary": "Check mock service",
        "body": "Investigate mock issue",
        "source_ingress_id": ingress_id,
        "trigger": "immediate",
        "auto_deliver": true,
        "wake_target": false
    });
    let dispatch = env
        .send_raw(
            env.client
                .post(format!("{}/secretary/dispatches", env.api))
                .bearer_auth(&sec_leader_tok)
                .json(&dispatch_body),
        )
        .await;
    assert_eq!(dispatch.0, 201, "{}", dispatch.1);
    let dispatch_json: Value = serde_json::from_str(&dispatch.1).unwrap();
    let dispatch_id = dispatch_json["dispatch"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let after_dispatch = wait_stage(&env, &cid_str, "om_p99_1", "已转交专项组深入排查").await;
    let dispatch_card_text = wait_patch_contains(&seen, "已转交专项组深入排查").await;
    assert!(!dispatch_card_text.contains("SpecialistAlpha"));
    assert!(after_dispatch["live_stages"].as_array().is_some());

    let inter_body = json!({
        "source_group_id": spec_id,
        "title": "Confirm rollback step",
        "facts": ["Mock check ready"],
        "schema": {"type": "object", "properties": {"ok": {"type": "boolean"}}, "required": ["ok"]},
        "route": "hierarchical"
    });
    let inter = env
        .send_raw(
            env.client
                .post(format!("{}/interactions", env.api))
                .bearer_auth(&spec_leader_tok)
                .json(&inter_body),
        )
        .await;
    assert_eq!(inter.0, 201, "{}", inter.1);
    let inter_id = serde_json::from_str::<Value>(&inter.1).unwrap()["interaction"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    wait_stage(&env, &cid_str, "om_p99_1", "内部核查已完成，正在等待确认").await;
    let posts_after_inter = get_json(&env, &format!("groups/{sec_id}/posts")).await;
    let inter_cb = find_callback(&posts_after_inter, &inter_id);
    let inter_body = inter_cb["body"].as_str().unwrap();
    assert!(inter_body.contains(&ingress_id));
    assert!(inter_body.contains(&dispatch_id));
    assert!(inter_body.contains(&cid_str));
    assert_eq!(inter_cb["woke_agent_ids"], json!([envoy_id]));

    let report_body = json!({
        "kind": "done",
        "summary": "Investigation finished"
    });
    let report = env
        .send_raw(
            env.client
                .post(format!("{}/groups/{spec_id}/report", env.api))
                .bearer_auth(&spec_leader_tok)
                .json(&report_body),
        )
        .await;
    assert_eq!(report.0, 200, "{}", report.1);
    wait_stage(&env, &cid_str, "om_p99_1", "内部核查已完成，正在整理回复").await;
    let posts_after_done = get_json(&env, &format!("groups/{sec_id}/posts")).await;
    let done_cb = find_callback(&posts_after_done, "Investigation finished");
    assert_eq!(done_cb["woke_agent_ids"], json!([envoy_id]));

    let terminal = json!({
        "schema": "2.0",
        "config": {"update_multi": true, "width_mode": "default"},
        "header": {"title": {"tag": "plain_text", "content": "Done"}, "template": "green"},
        "body": {"elements": [{"tag": "markdown", "content": "Final"}]}
    });
    env.post(
        &format!("channels/{cid_str}/deliver"),
        json!({
            "idempotency_key": "p99-final",
            "overwrite_ingress": ingress_id,
            "action": {
                "action": "send_message",
                "receive_id_type": "chat_id",
                "receive_id": "oc_mock_p99",
                "msg_type": "interactive",
                "content": terminal.to_string()
            }
        }),
        200,
    )
    .await;
    let patch_count_before = patch_cards(&seen).len();
    let sealed = env
        .send_raw(
            env.client
                .post(format!("{}/channels/im/progress", env.api))
                .bearer_auth(&envoy_tok)
                .json(&json!({"ingress_id": ingress_id, "label": "迟到更新"})),
        )
        .await;
    assert_eq!(sealed.0, 200, "{}", sealed.1);
    let sealed_json: Value = serde_json::from_str(&sealed.1).unwrap();
    assert_eq!(sealed_json["status"], "sealed");
    assert_eq!(sealed_json["closed"], true);
    assert_eq!(sealed_json["patched"], false);
    assert_eq!(patch_cards(&seen).len(), patch_count_before);
    let closed_thread = get_json(
        &env,
        &format!("channels/{cid_str}/threads?chat_id=oc_mock_p99"),
    )
    .await;
    assert!(closed_thread["threads"][0]["active_live_stage"].is_null());
    assert_eq!(closed_thread["threads"][0]["live_status"]["closed"], true);
    let closed_tl = get_json(&env, &format!("channels/{cid_str}/threads/oc_mock_p99")).await;
    let in_closed = closed_tl["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "inbound")
        .unwrap();
    assert!(in_closed["active_live_status"].is_null());
    assert_eq!(in_closed["live_status"]["closed"], true);
}
