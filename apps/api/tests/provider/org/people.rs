use super::*;
use reqwest::Method;

fn auth(env: &Env, method: Method, path: &str) -> RequestBuilder {
    env.client.request(method, format!("{}/{path}", env.api))
}

#[tokio::test]
async fn people_incremental_update_lookup_and_cursor_contract() {
    let env = setup_env();
    let created = env.send(auth(&env, Method::PUT, "people/alice").json(&json!({"name":"Alice","role":"qa","domains":["testing"],"email":"alice@example.test"})), 200).await;
    assert_eq!(created["handle"], "alice");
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
    let by_email = env
        .send(auth(&env, Method::GET, "people/alice@example.test"), 200)
        .await;
    assert_eq!(by_email["handle"], "alice");
    let listed = env
        .send(auth(&env, Method::GET, "people?limit=1"), 200)
        .await;
    assert!(listed["people"].is_array());
}
