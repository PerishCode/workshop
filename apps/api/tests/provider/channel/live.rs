use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
};

fn text(value: &Value, pointer: &str) -> String {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap()
        .to_string()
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

fn card_keys(value: &Value, allowed: &[&str]) -> bool {
    value
        .as_object()
        .is_some_and(|object| object.keys().all(|key| allowed.contains(&key.as_str())))
}
fn valid_card_markdown(value: &Value) -> bool {
    card_keys(
        value,
        &[
            "tag",
            "content",
            "text_size",
            "text_align",
            "margin",
            "icon",
            "element_id",
        ],
    ) && value["tag"] == "markdown"
}
fn valid_card_button(value: &Value) -> bool {
    card_keys(
        value,
        &["tag", "text", "type", "value", "margin", "element_id"],
    ) && value["tag"] == "button"
}
fn valid_card_panel(value: &Value) -> bool {
    card_keys(value, &["tag", "expanded", "padding", "header", "elements"])
        && value["tag"] == "collapsible_panel"
        && value.get("width").is_none()
        && card_keys(
            &value["header"],
            &[
                "title",
                "background_color",
                "vertical_align",
                "padding",
                "width",
                "icon",
                "icon_position",
                "icon_expanded_angle",
            ],
        )
        && card_keys(&value["header"]["title"], &["tag", "content"])
        && value["header"]["title"].get("text_size").is_none()
        && card_keys(
            &value["header"]["icon"],
            &["tag", "token", "color", "size", "img_key"],
        )
        && value["elements"]
            .as_array()
            .is_some_and(|elements| elements.iter().all(valid_card_markdown))
}
fn valid_card(value: &Value) -> bool {
    card_keys(value, &["schema", "config", "header", "body"])
        && value.get("config").is_none_or(valid_card_config)
        && value.get("header").is_none_or(valid_card_header)
        && valid_card_body(&value["body"])
}
fn message_card(body: &Value) -> Option<Value> {
    body.get("content").and_then(|content| {
        content
            .as_str()
            .and_then(|value| serde_json::from_str(value).ok())
            .or_else(|| content.is_object().then(|| content.clone()))
    })
}
fn valid_card_config(value: &Value) -> bool {
    card_keys(value, &["update_multi", "width_mode", "summary"])
        && value
            .get("summary")
            .is_none_or(|summary| card_keys(summary, &["content"]))
}
fn valid_card_header(value: &Value) -> bool {
    card_keys(value, &["title", "template", "subtitle"])
        && value
            .get("title")
            .is_none_or(|title| card_keys(title, &["tag", "content"]))
}
fn valid_card_element(value: &Value) -> bool {
    match value["tag"].as_str() {
        Some("markdown") => valid_card_markdown(value),
        Some("collapsible_panel") => valid_card_panel(value),
        Some("button") => valid_card_button(value),
        _ => false,
    }
}
fn valid_card_body(value: &Value) -> bool {
    card_keys(
        value,
        &[
            "elements",
            "padding",
            "vertical_spacing",
            "direction",
            "horizontal_spacing",
            "horizontal_align",
            "vertical_align",
        ],
    ) && value["elements"]
        .as_array()
        .is_some_and(|elements| elements.iter().all(valid_card_element))
}
fn invalid_card_request(method: &str, path: &str, body: &Value) -> bool {
    let post = method == "POST"
        && path.contains("/messages")
        && !path.contains("/reactions")
        && body["msg_type"] == "interactive"
        && message_card(body).is_some_and(|card| !valid_card(&card));
    let patch = method == "PATCH"
        && path.contains("/messages/")
        && message_card(body).is_some_and(|card| !valid_card(&card));
    post || patch
}
fn mock_response(method: &str, path: &str, body: &Value) -> (u16, Value) {
    if invalid_card_request(method, path, body) {
        return (
            400,
            json!({"code":230099,"msg":"ErrCode: 200621 unknown property"}),
        );
    }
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
fn mock_feishu() -> (String, Arc<Mutex<Vec<(String, String, Value)>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let captured = requests.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(32) {
            let Ok(mut stream) = stream else { continue };
            let Some((method, path, body)) = parse_request(stream.try_clone().unwrap()) else {
                continue;
            };
            captured
                .lock()
                .unwrap()
                .push((method.clone(), path.clone(), body.clone()));
            let (status, response) = mock_response(&method, &path, &body);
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

#[tokio::test]
async fn p93_outbound_cjk_period_stripper_and_footer_modes() {
    let (base, requests) = mock_feishu();
    unsafe {
        std::env::set_var("WORKSHOP_FEISHU_API_BASE", &base);
    }
    let env = setup_env();
    let group = env
        .post(
            "groups",
            json!({"title":"Secretary","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let group_id = text(&group, "/group/id");
    env.patch("settings/secretary", json!({"group_id":group_id}), 200)
        .await;
    let agent = env
        .post(
            &format!("groups/{group_id}/agents"),
            json!({"name":"Envoy","tags":["secretary:envoy"],"harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let token = text(&agent, "/lease_token");
    let channel = env
        .post(
            "channels",
            json!({"name":"p93","mode":"ingress_and_delivery","delivery_policy":"secretary_only"}),
            201,
        )
        .await;
    assert_eq!(channel["channel"]["footer_mode"], "card_only");
    let id = text(&channel, "/channel/id");
    let onboard = env
        .post(&format!("channels/{id}/onboard"), json!({}), 201)
        .await;
    let interaction = text(&onboard, "/interaction/id");
    env.post(
        &format!("interactions/{interaction}/resolve"),
        json!({"payload":{"app_id":"app","app_secret":"secret"}}),
        200,
    )
    .await;
    let body = json!({"idempotency_key":"p93-default","action":{"action":"send_message","receive_id_type":"chat_id","receive_id":"oc_1","msg_type":"text","content":"{\"text\":\"第一句。第二句。\\n- 要点。\"}"}});
    let response = env
        .send_raw(
            env.client
                .post(format!("{}/channels/{id}/deliver", env.api))
                .bearer_auth(&token)
                .json(&body),
        )
        .await;
    assert_eq!(response.0, 200, "{}", response.1);
    let sent = || {
        requests
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|(method, path, _)| {
                method == "POST" && path.contains("/messages") && !path.contains("/reactions")
            })
            .expect("mock Feishu message request")
            .2
            .clone()
    };
    let first = sent();
    assert_eq!(first["msg_type"], "text");
    assert_eq!(
        serde_json::from_str::<Value>(first["content"].as_str().unwrap()).unwrap()["text"],
        "第一句。第二句\n- 要点"
    );
    env.patch(
        &format!("channels/{id}"),
        json!({"footer_mode":"auto"}),
        200,
    )
    .await;
    let body = json!({"idempotency_key":"p93-auto","action":{"action":"send_message","receive_id_type":"chat_id","receive_id":"oc_6","msg_type":"text","content":"{\"text\":\"第一句。第二句。\\n- 要点。\"}"}});
    let response = env
        .send_raw(
            env.client
                .post(format!("{}/channels/{id}/deliver", env.api))
                .bearer_auth(&token)
                .json(&body),
        )
        .await;
    assert_eq!(response.0, 200, "{}", response.1);
    let first = sent();
    assert_eq!(first["msg_type"], "interactive");
    let card: Value = serde_json::from_str(first["content"].as_str().unwrap()).unwrap();
    assert!(card.get("header").is_none());
    assert!(
        card["config"]["summary"]["content"]
            .as_str()
            .is_some_and(|v| !v.is_empty())
    );
    assert!(
        card["body"]["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["text_size"] == "notation"
                && v["content"].as_str().unwrap().contains("Envoy"))
    );
    let raw = json!({"idempotency_key":"p93-raw","raw_text":true,"preserve_periods":true,"action":{"action":"send_message","receive_id_type":"chat_id","receive_id":"oc_2","msg_type":"text","content":"{\"text\":\"保留句号。\"}"}});
    let response = env
        .send_raw(
            env.client
                .post(format!("{}/channels/{id}/deliver", env.api))
                .bearer_auth(&token)
                .json(&raw),
        )
        .await;
    assert_eq!(response.0, 200, "{}", response.1);
    let raw_sent = sent();
    assert_eq!(raw_sent["msg_type"], "text");
    assert_eq!(
        serde_json::from_str::<Value>(raw_sent["content"].as_str().unwrap()).unwrap()["text"],
        "保留句号。"
    );
    env.patch(
        &format!("channels/{id}"),
        json!({"footer_mode":"card_only"}),
        200,
    )
    .await;
    let response = env.send_raw(env.client.post(format!("{}/channels/{id}/deliver", env.api)).bearer_auth(&token).json(&json!({"idempotency_key":"p93-card-text","action":{"action":"send_message","receive_id_type":"chat_id","receive_id":"oc_3","msg_type":"text","content":"{\"text\":\"测试。\"}"}}))).await;
    assert_eq!(response.0, 200);
    let card_text = sent();
    assert_eq!(card_text["msg_type"], "text");
    assert_eq!(
        serde_json::from_str::<Value>(card_text["content"].as_str().unwrap()).unwrap()["text"],
        "测试"
    );
    let card = json!({"schema":"2.0","body":{"elements":[{"tag":"markdown","content":"卡片。"}]}});
    let response = env.send_raw(env.client.post(format!("{}/channels/{id}/deliver", env.api)).bearer_auth(&token).json(&json!({"idempotency_key":"p93-card-card","action":{"action":"send_message","receive_id_type":"chat_id","receive_id":"oc_4","msg_type":"interactive","content":card.to_string()}}))).await;
    assert_eq!(response.0, 200);
    let card_sent: Value = serde_json::from_str(sent()["content"].as_str().unwrap()).unwrap();
    assert_eq!(card_sent["body"]["elements"][0]["content"], "卡片");
    assert!(
        card_sent["body"]["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["text_size"] == "notation"
                && v["content"].as_str().unwrap().contains("Envoy"))
    );
    env.patch(&format!("channels/{id}"), json!({"footer_mode":"off"}), 200)
        .await;
    let card = json!({"schema":"2.0","body":{"elements":[{"tag":"markdown","content":"关闭。"}]}});
    let response = env.send_raw(env.client.post(format!("{}/channels/{id}/deliver", env.api)).bearer_auth(&token).json(&json!({"idempotency_key":"p93-off-card","action":{"action":"send_message","receive_id_type":"chat_id","receive_id":"oc_5","msg_type":"interactive","content":card.to_string()}}))).await;
    assert_eq!(response.0, 200);
    let off_card: Value = serde_json::from_str(sent()["content"].as_str().unwrap()).unwrap();
    assert_eq!(off_card["body"]["elements"][0]["content"], "关闭");
    assert!(
        !off_card["body"]["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["text_size"] == "notation")
    );
}

async fn wait_live(env: &Env, channel: &str, external: &str) -> Value {
    let result = tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let event = find_ingress(env, channel, external).await;
            if event
                .as_ref()
                .is_some_and(|value| value["live_message_id"] == "om_live_1")
            {
                return event.unwrap();
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await;
    match result {
        Ok(event) => event,
        Err(_) => panic!(
            "live timeout: {}",
            get_json(env, &format!("channels/ingress?channel_id={channel}")).await
        ),
    }
}

#[tokio::test]
async fn p92_live_status_stage0_patch_dispatch_and_overwrite_ingress() {
    let (base, requests) = mock_feishu();
    unsafe {
        std::env::set_var("WORKSHOP_FEISHU_API_BASE", &base);
    }
    let (env, tx) = setup_env_with_ingress();
    let secretary = make_group(&env, "Secretary").await;
    env.patch("settings/secretary", json!({"group_id": secretary.0}), 200)
        .await;
    let channel = env.post("channels", json!({"name":"live","mode":"ingress_and_delivery","delivery_policy":"secretary_only","app_id":"app-live","bot_open_id":"bot-live","admin_open_id":"admin-live"}), 201).await;
    let channel_id = channel["channel"]["id"].as_str().unwrap().to_string();
    let onboard = env
        .post(&format!("channels/{channel_id}/onboard"), json!({}), 201)
        .await;
    let interaction = onboard["interaction"]["id"].as_str().unwrap();
    env.post(
        &format!("interactions/{interaction}/resolve"),
        json!({"payload":{"app_id":"app-live","app_secret":"secret-live"}}),
        200,
    )
    .await;
    let route = env.post(&format!("channels/{channel_id}/routes"), json!({"target_group_id":secretary.0,"feed_mode":"post_and_wake","allow_wake":true,"live_status":true,"burst_window_ms":0}), 201).await;
    assert_eq!(route["route"]["live_status"], true);
    tx.send(raw_envelope(
        1,
        channel_id.parse().unwrap(),
        "om_input",
        "ou_live",
        "review this",
    ))
    .unwrap();
    let event = wait_live(&env, &channel_id, "om_input").await;
    let ingress = event["id"].as_str().unwrap();
    let initial = requests
        .lock()
        .unwrap()
        .iter()
        .find(|(method, path, _)| {
            method == "POST" && path.contains("/messages/") && !path.contains("/reactions")
        })
        .cloned()
        .unwrap();
    assert_eq!(initial.0, "POST");
    let initial_card: Value = serde_json::from_str(initial.2["content"].as_str().unwrap()).unwrap();
    assert_eq!(initial_card["schema"], "2.0");
    assert_eq!(initial_card["header"]["template"], "turquoise");
    env.post(
        &format!("channels/{channel_id}/im/status"),
        json!({"ingress_id":ingress,"stage":"Reviewing context"}),
        200,
    )
    .await;
    let specialist = make_group(&env, "Specialist").await;
    env.post("secretary/dispatches", json!({"target_group_id":specialist.0,"summary":"Review","body":"Please review","trigger":"immediate","auto_deliver":true,"wake_target":false,"source_ingress_id":ingress}), 201).await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    let patches = requests
        .lock()
        .unwrap()
        .iter()
        .filter(|(method, path, _)| method == "PATCH" && path.ends_with("/messages/om_live_1"))
        .count();
    assert!(patches >= 2, "patches={patches}");
    let card = json!({"schema":"2.0","config":{"update_multi":true,"width_mode":"default"},"header":{"title":{"tag":"plain_text","content":"Diagnosis"},"template":"red"},"body":{"elements":[{"tag":"markdown","content":"Final"} ]}});
    let result = env.post(&format!("channels/{channel_id}/deliver"), json!({"idempotency_key":"final-live","overwrite_ingress":ingress,"action":{"action":"send_message","receive_id_type":"chat_id","receive_id":"oc_live","msg_type":"interactive","content":card.to_string()}}), 200).await;
    assert_eq!(result["intent"]["outcome"]["state"], "applied");
    tokio::time::sleep(Duration::from_millis(100)).await;
    let final_card = requests
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(method, path, _)| method == "PATCH" && path.ends_with("/messages/om_live_1"))
        .unwrap()
        .2["content"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        serde_json::from_str::<Value>(&final_card).unwrap()["header"]["template"],
        "red"
    );
    let closed = env
        .post(
            &format!("channels/{channel_id}/im/status"),
            json!({"ingress_id":ingress,"stage":"Late stage"}),
            200,
        )
        .await;
    assert_eq!(closed["status"], false);
}
