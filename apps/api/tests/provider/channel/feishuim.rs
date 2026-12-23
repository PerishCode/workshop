use super::*;
use reqwest::Method as M;
use serde_json::json;
use std::{
    io::{Read, Write},
    net::TcpListener,
};

fn mock_response(path: &str) -> (&'static str, Vec<u8>) {
    if path.contains("tenant_access_token") {
        let b = json!({"code":0,"tenant_access_token":"mock-im-tok","expire":7200});
        return ("application/json", b.to_string().into_bytes());
    }
    if path.contains("/resources/") {
        return ("application/octet-stream", b"mock-resource-bytes".to_vec());
    }
    let body = if path.contains("/endpoint") {
        json!({"code":0,"data":{"URL":"wss://127.0.0.1:1"}})
    } else if path.contains("/messages/mget") {
        json!({"code":0,"data":{"items":[{"message_id":"om_m1","chat_id":"oc_im_chat","sender":{"id":"ou_peer_a","sender_type":"user"}}]}})
    } else if path.contains("/chats/oc_im_chat/members") {
        json!({"code":0,"data":{"items":[{"member_id":"ou_peer_a","name":"Peer Alpha"}]}})
    } else if path.contains("/chats/search") {
        json!({"code":0,"data":{"items":[{"chat_id":"oc_im_chat","name":"Release Room"}]}})
    } else if path.contains("/search/v2/message") {
        json!({"code":0,"data":{"items":["om_m1"]}})
    } else if path.contains("/messages") {
        json!({"code":0,"data":{"message_id":"om_feishu_ok"}})
    } else {
        json!({"code":0,"data":{}})
    };
    ("application/json", body.to_string().into_bytes())
}

fn spawn_mock_feishu_im() -> String {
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
            let (ct, payload) = mock_response(path);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.write_all(&payload);
        }
    });
    format!("http://{addr}")
}

fn setup_im_env() -> Env {
    let base = spawn_mock_feishu_im();
    unsafe {
        std::env::set_var("WORKSHOP_FEISHU_API_BASE", &base);
    }
    setup_env()
}

async fn setup_im_channel(env: &Env) -> String {
    let ch = env
        .post(
            "channels",
            json!({
                "name": "feishu-im-ch",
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

fn deliver_text(key: &str, chat_id: &str, actor: &str) -> Value {
    json!({
        "idempotency_key": key,
        "actor_kind": actor,
        "identity_mode": actor,
        "action": {
            "action": "send_message",
            "receive_id_type": "chat_id",
            "receive_id": chat_id,
            "msg_type": "text",
            "content": format!("msg {key}")
        }
    })
}

#[tokio::test]
async fn feishu_im_reads_user_lock_and_thread_actor_contract() {
    let env = setup_im_env();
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
    let cid = setup_im_channel(&env).await;

    let chats = env
        .post(
            &format!("channels/{cid}/im/read"),
            json!({"query": {"action": "search_chats", "query": "Release"}}),
            200,
        )
        .await;
    assert_eq!(chats["data"]["data"]["items"][0]["chat_id"], "oc_im_chat");

    let mget = env
        .post(
            &format!("channels/{cid}/im/read"),
            json!({"query": {"action": "batch_get_messages", "message_ids": ["om_m1"]}}),
            200,
        )
        .await;
    assert_eq!(
        mget["data"]["data"]["items"][0]["sender_name"],
        "Peer Alpha"
    );

    let search = env
        .post(
            &format!("channels/{cid}/im/read"),
            json!({"query": {"action": "search_messages", "query": "release"}}),
            200,
        )
        .await;
    assert_eq!(search["data"]["data"]["items"][0], "om_m1");

    let dl = env
        .post(
            &format!("channels/{cid}/im/read"),
            json!({"query": {"action": "download_resource", "message_id": "om_m1", "file_key": "file_k", "resource_type": "file"}}),
            200,
        )
        .await;
    assert_eq!(dl["data"]["byte_len"], 19);
    assert!(dl["data"]["sha256"].as_str().is_some_and(|s| s.len() == 64));

    let (deny_code, deny_body) = bearer_req(
        &env,
        M::POST,
        &format!("channels/{cid}/deliver"),
        &deputy_tok,
        Some(deliver_text("im-dep-user", "oc_im_deny", "user")),
    )
    .await;
    assert_eq!(deny_code, 403, "{deny_body}");
    assert!(deny_body.contains("user_identity_write_non_delegable"));

    env.post(
        &format!("channels/{cid}/deliver"),
        deliver_text("im-bot-1", "oc_im_bot", "bot"),
        200,
    )
    .await;
    let (ok_code, ok_body) = bearer_req(
        &env,
        M::POST,
        &format!("channels/{cid}/deliver"),
        &sec_leader_tok,
        Some(deliver_text("im-user-1", "oc_im_user", "user")),
    )
    .await;
    assert_eq!(ok_code, 200, "{ok_body}");

    let all_threads = get_json(&env, &format!("channels/{cid}/threads")).await;
    let threads = all_threads["threads"].as_array().unwrap();
    let user_thread = threads
        .iter()
        .find(|t| t["chat_id"] == "oc_im_user")
        .unwrap();
    assert_eq!(user_thread["has_user_actor"], true);
    assert_eq!(user_thread["user_actor_count"], 1);
    let bot_thread = threads
        .iter()
        .find(|t| t["chat_id"] == "oc_im_bot")
        .unwrap();
    assert_eq!(bot_thread["has_user_actor"], false);
    assert_eq!(bot_thread["user_actor_count"], 0);

    let only_user = get_json(&env, &format!("channels/{cid}/threads?actor=user")).await;
    assert_eq!(only_user["threads"].as_array().unwrap().len(), 1);
    assert_eq!(only_user["threads"][0]["chat_id"], "oc_im_user");

    let only_bot = get_json(&env, &format!("channels/{cid}/threads?actor=bot")).await;
    assert_eq!(only_bot["threads"].as_array().unwrap().len(), 1);
    assert_eq!(only_bot["threads"][0]["chat_id"], "oc_im_bot");

    let bad = env
        .client
        .get(format!("{}/channels/{cid}/threads?actor=invalid", env.api));
    assert_eq!(env.send_raw(bad).await.0, 400);

    let tl = get_json(&env, &format!("channels/{cid}/threads/oc_im_user")).await;
    let out = &tl["items"].as_array().unwrap()[0];
    assert_eq!(out["kind"], "outbound");
    assert_eq!(out["actor_kind"], "user");
    assert!(out["delegated_by"].as_str().is_some_and(|s| !s.is_empty()));

    let tl_bot = get_json(
        &env,
        &format!("channels/{cid}/threads/oc_im_user?actor=bot"),
    )
    .await;
    assert!(tl_bot["items"].as_array().unwrap().is_empty());
}
