use super::*;
use reqwest::Method;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use workshop_core::IntakeId;
use workshop_store::Store;

fn auth(env: &Env, method: Method, path: &str) -> RequestBuilder {
    env.client.request(method, format!("{}/{path}", env.api))
}

fn feishu_mock() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = [0; 8192];
            let _ = stream.read(&mut request);
            let request = String::from_utf8_lossy(&request).to_string();
            let body = if request.contains("/messages") {
                json!({"code": 0, "data": {"message_id": "om_intake_test"}})
            } else if request.contains("/endpoint") {
                json!({"code": 0, "data": {"URL": "wss://127.0.0.1:1"}})
            } else {
                json!({"code": 0, "data": {"tenant_access_token": "token"}})
            };
            let body = body.to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    format!("http://{addr}")
}

async fn signed_submit(env: &Env, channel: &str, intake: &str, nonce: &str) -> (u16, String) {
    let body = json!({
        "event": {
            "operator": {"open_id": "ou_alice"},
            "action": {
                "value": {"intake_id": intake, "op": "submit", "nonce": nonce},
                "form_value": {"token": "secret-value"}
            }
        }
    });
    let raw = body.to_string();
    let mut hash = Sha256::new();
    for value in ["1700000000", "cbnonce", "enc_intake_test_key", &raw] {
        hash.update(value.as_bytes());
    }
    env.send_raw(
        env.client
            .post(format!("{}/channels/{channel}/callback", env.api))
            .header("content-type", "application/json")
            .header("x-lark-request-timestamp", "1700000000")
            .header("x-lark-request-nonce", "cbnonce")
            .header("x-lark-signature", hex::encode(hash.finalize()))
            .body(raw),
    )
    .await
}

#[tokio::test]
async fn intake_consumer_group_controls_secret_consumption() {
    let feishu = feishu_mock();
    let env = setup_env_with(&[("WORKSHOP_FEISHU_API_BASE", &feishu)]);
    let source = env
        .post(
            "groups",
            json!({"title":"Source","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let consumer = env
        .post(
            "groups",
            json!({"title":"Consumer","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let other = env
        .post(
            "groups",
            json!({"title":"Other","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let source_id = source["group"]["id"].as_str().unwrap();
    let consumer_id = consumer["group"]["id"].as_str().unwrap();
    let source_token = source["lease_token"].as_str().unwrap();
    let consumer_token = consumer["lease_token"].as_str().unwrap();
    let other_token = other["lease_token"].as_str().unwrap();
    env.patch("settings/secretary", json!({"group_id": source_id}), 200)
        .await;
    let channel = env
        .post("channels", json!({"name":"intake-test","mode":"ingress_and_delivery","delivery_policy":"secretary_only","app_id":"app_mock","bot_open_id":"ou_mock_bot","admin_open_id":"ou_alice"}), 201)
        .await;
    let channel_id = channel["channel"]["id"].as_str().unwrap();
    let onboard = env
        .post(&format!("channels/{channel_id}/onboard"), json!({}), 201)
        .await;
    let onboard_id = onboard["interaction"]["id"].as_str().unwrap();
    env.post(&format!("interactions/{onboard_id}/resolve"), json!({"payload":{"app_id":"app_mock","app_secret":"secret_mock","encrypt_key":"enc_intake_test_key"}}), 200).await;
    let intake = env
        .client
        .post(format!("{}/channels/{channel_id}/intakes", env.api))
        .bearer_auth(source_token)
        .json(&json!({"chat_id":"oc_test","target_open_id":"ou_alice","title":"Consumer test","summary":"Secret","consumer_group_id":consumer_id,"field_specs":["token:secret:SERVICE_TOKEN:required"],"ttl_secs":900}))
        .send()
        .await
        .unwrap();
    assert_eq!(intake.status(), 201);
    let intake: Value = intake.json().await.unwrap();
    let intake_id = intake["intake"]["id"].as_str().unwrap();
    let db = Store::open(&env.state.join("workshop.db")).unwrap();
    let nonce = db
        .get_intake(intake_id.parse::<IntakeId>().unwrap())
        .unwrap()
        .unwrap()
        .action_nonce;
    let (status, response) = signed_submit(&env, channel_id, intake_id, &nonce).await;
    assert_eq!(status, 200, "{response}");
    let callback: Value = serde_json::from_str(&response).unwrap();
    let interaction_id = callback["interaction_id"].as_str().unwrap().to_string();
    let path = format!("{}/interactions/{interaction_id}/consume-secrets", env.api);
    let (status, _) = env
        .send_raw(
            env.client
                .post(&path)
                .bearer_auth(other_token)
                .json(&json!({"paths":["$.token"]})),
        )
        .await;
    assert_eq!(status, 403);
    let consumed = env
        .send(
            env.client
                .post(&path)
                .bearer_auth(consumer_token)
                .json(&json!({"paths":["$.token"]})),
            200,
        )
        .await;
    assert_eq!(consumed["values"]["$.token"], "secret-value");
    let (status, _) = env
        .send_raw(
            env.client
                .post(&path)
                .bearer_auth(consumer_token)
                .json(&json!({"paths":["$.token"]})),
        )
        .await;
    assert_eq!(status, 410);
}

#[tokio::test]
async fn people_incremental_update_lookup_and_cursor_contract() {
    let env = setup_env();
    let created = env.send(auth(&env, Method::PUT, "people/alice").json(&json!({"name":"Alice","nickname":"ali","role":"qa","domains":["testing"],"email":"alice@example.test","feishu_open_id":"ou_alice_1","feishu_p2p_chat_id":"oc_alice_p2p"})), 200).await;
    assert_eq!(created["handle"], "alice");
    assert_eq!(created["nickname"], "ali");
    assert_eq!(created["trust"], "verified");

    let blocked = env
        .send(
            auth(&env, Method::PUT, "people/alice").json(&json!({
                "name": "Stale Inference",
                "nickname": "wrong",
                "role": "unknown",
                "clear_domains": true,
                "trust": "inferred"
            })),
            200,
        )
        .await;
    assert_eq!(blocked["name"], "Alice");
    assert_eq!(blocked["nickname"], "ali");
    assert_eq!(blocked["role"], "qa");
    assert_eq!(blocked["domains"], json!(["testing"]));
    assert_eq!(blocked["trust"], "verified");

    let updated = env
        .send(
            auth(&env, Method::PUT, "people/alice").json(&json!({"add_domains":["platform"]})),
            200,
        )
        .await;
    assert_eq!(updated["role"], "qa");
    assert!(
        updated["domains"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item == "platform")
    );
    let role_only = env
        .send(
            auth(&env, Method::PUT, "people/alice").json(&json!({"role": "lead"})),
            200,
        )
        .await;
    assert_eq!(role_only["nickname"], "ali");
    let cleared_role = env
        .send(
            auth(&env, Method::PUT, "people/alice")
                .json(&json!({"clear_nickname": true, "role": "lead"})),
            200,
        )
        .await;
    assert!(cleared_role["nickname"].is_null());
    let (status, _) = env
        .send_raw(auth(&env, Method::PUT, "people/alice").json(&json!({"name":" "})))
        .await;
    assert_eq!(status, 409);

    let cleared = env
        .send(
            auth(&env, Method::PATCH, "people/ou_alice_1").json(&json!({"nickname": null})),
            200,
        )
        .await;
    assert_eq!(cleared["handle"], "alice");
    assert!(cleared["nickname"].is_null());

    let auto_created = env
        .send(
            auth(&env, Method::POST, "people").json(&json!({
                "name": "Bob Example",
                "nickname": "bobby",
                "feishu_open_id": "ou_bob_1",
                "feishu_p2p_chat_id": "oc_bob_p2p"
            })),
            200,
        )
        .await;
    assert_eq!(auto_created["handle"], "bob-example");
    assert_eq!(auto_created["nickname"], "bobby");
    assert_eq!(auto_created["trust"], "verified");

    let auto_updated = env
        .send(
            auth(&env, Method::POST, "people").json(&json!({
                "feishu_open_id": "ou_bob_1",
                "role": "Backend"
            })),
            200,
        )
        .await;
    assert_eq!(auto_updated["handle"], "bob-example");
    assert_eq!(auto_updated["role"], "Backend");

    let by_nick = env
        .send(auth(&env, Method::GET, "people?q=bobby"), 200)
        .await;
    assert_eq!(by_nick["people"][0]["handle"], "bob-example");
    assert_eq!(by_nick["people"][0]["nickname"], "bobby");
    assert_eq!(by_nick["people"][0]["trust"], "verified");

    let by_email = env
        .send(auth(&env, Method::GET, "people/alice@example.test"), 200)
        .await;
    assert_eq!(by_email["handle"], "alice");
    let listed = env
        .send(auth(&env, Method::GET, "people?limit=1"), 200)
        .await;
    assert!(listed["people"].is_array());
}
