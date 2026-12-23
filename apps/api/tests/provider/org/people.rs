use super::*;
use reqwest::Method;

fn auth(env: &Env, method: Method, path: &str) -> RequestBuilder {
    env.client.request(method, format!("{}/{path}", env.api))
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
