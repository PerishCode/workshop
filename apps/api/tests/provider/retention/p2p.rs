use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
};
use workshop_core::{ChannelId, ChatKind, ChatProfilePatch, GroupId, PersonUpsert, ProfileTrust};
use workshop_store::Store;

fn spawn_mock_feishu_p2p() -> String {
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
                json!({"code":0,"tenant_access_token":"mock-p2p-tok","expire":7200})
            } else if path.contains("/endpoint") {
                json!({"code":0,"data":{"URL":"wss://127.0.0.1:1"}})
            } else if path.contains("/messages") {
                json!({"code":0,"data":{"message_id":"om_p2p_1","chat_id":"oc_p2p_alice"}})
            } else {
                json!({"code":0,"data":{}})
            };
            let payload = body.to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    format!("http://{addr}")
}

fn open_store(state: &std::path::Path) -> Store {
    let path = state.join("workshop.db");
    for _ in 0..80 {
        match Store::open(&path) {
            Ok(db) => return db,
            Err(err) if err.to_string().contains("locked") => {
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(err) => panic!("failed to open store: {err}"),
        }
    }
    Store::open(&path).unwrap()
}

#[tokio::test]
async fn open_id_send_persists_chat_id_and_backfills_p2p_metadata() {
    let base = spawn_mock_feishu_p2p();
    let env = setup_env_with(&[("WORKSHOP_FEISHU_API_BASE", &base)]);
    let sec = env
        .post(
            "groups",
            json!({"title": "Desk", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let sec_id = sec["group"]["id"].as_str().unwrap();
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let ch = env
        .post(
            "channels",
            json!({
                "name": "p2p-e2e",
                "mode": "ingress_and_delivery",
                "delivery_policy": "secretary_only",
                "app_id": "app_mock",
                "bot_open_id": "ou_mock_bot",
                "admin_open_id": "ou_mock_admin"
            }),
            201,
        )
        .await;
    let cid_str = ch["channel"]["id"].as_str().unwrap();
    let cid: ChannelId = cid_str.parse().unwrap();
    let onboard = env
        .post(&format!("channels/{cid_str}/onboard"), json!({}), 201)
        .await;
    let iid = onboard["interaction"]["id"].as_str().unwrap();
    env.post(
        &format!("interactions/{iid}/resolve"),
        json!({"payload": {"app_id": "app_mock", "app_secret": "secret_mock"}}),
        200,
    )
    .await;

    let gid = GroupId::new();
    {
        let mut db = open_store(&env.state);
        db.set_chat_profile(
            cid,
            "oc_p2p_alice",
            &ChatProfilePatch {
                kind: Some(Some(ChatKind::Project)),
                purpose: Some(Some("status".into())),
                tags: Some(vec!["core".into()]),
                linked_group_id: Some(Some(gid)),
                trust: Some(ProfileTrust::Verified),
            },
            ProfileTrust::Verified,
        )
        .unwrap();
        db.upsert_person(
            "alice",
            &PersonUpsert {
                name: Some("Alice".into()),
                nickname: Some("ali".into()),
                role: Some("staff".into()),
                domains: Some(vec!["kernel".into()]),
                feishu_open_id: Some("ou_alice".into()),
                trust: Some(ProfileTrust::Verified),
                ..Default::default()
            },
        )
        .unwrap();
    }

    let payload = json!({
        "idempotency_key": "p2p-open-id-1",
        "actor_kind": "bot",
        "action": {
            "action": "send_message",
            "receive_id_type": "open_id",
            "receive_id": "ou_alice",
            "msg_type": "text",
            "content": "{\"text\":\"hello alice\"}"
        }
    });
    let delivered = env
        .post(&format!("channels/{cid_str}/deliver"), payload, 200)
        .await;
    assert_eq!(delivered["intent"]["outcome"]["state"], "applied");
    assert_eq!(delivered["intent"]["outcome"]["chat_id"], "oc_p2p_alice");
    assert_eq!(delivered["intent"]["receipt"]["chat_id"], "oc_p2p_alice");

    let db = open_store(&env.state);
    let row = db
        .get_channel_delivery_by_key(cid, "p2p-open-id-1")
        .unwrap()
        .unwrap();
    assert_eq!(row.data["chat_id"], "oc_p2p_alice");
    assert_eq!(row.data["receive_id_type"], "open_id");
    assert_eq!(row.data["receive_id"], "ou_alice");

    let chat = db.get_channel_chat(cid, "oc_p2p_alice").unwrap().unwrap();
    assert_eq!(chat.chat_type.as_deref(), Some("p2p"));
    assert_eq!(chat.peer_open_id.as_deref(), Some("ou_alice"));
    assert_eq!(chat.tags, vec!["core"]);
    assert_eq!(chat.purpose.as_deref(), Some("status"));
    assert_eq!(chat.trust, ProfileTrust::Verified);

    let person = db.get_person("alice").unwrap().unwrap();
    assert_eq!(person.feishu_p2p_chat_id.as_deref(), Some("oc_p2p_alice"));
    assert_eq!(person.nickname.as_deref(), Some("ali"));
    assert_eq!(person.role.as_deref(), Some("staff"));
    assert_eq!(person.domains, vec!["kernel"]);
    assert_eq!(person.trust, ProfileTrust::Verified);

    let threads = env
        .send(
            env.client.get(format!(
                "{}/channels/{cid_str}/threads?chat_type=p2p&q=Alice",
                env.api
            )),
            200,
        )
        .await;
    let list = threads["threads"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["chat_id"], "oc_p2p_alice");
    assert_eq!(list[0]["chat_type"], "p2p");
    assert_eq!(list[0]["peer_open_id"], "ou_alice");
    assert_eq!(list[0]["display_name"], "Alice");
}
