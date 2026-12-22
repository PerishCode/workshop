use super::*;
use reqwest::Method;

fn event(detail: &str) -> Value {
    json!({"at":"2026-12-22T00:00:00Z","kind":"freeze","route":"/safe?token=hidden","detail":detail})
}

#[tokio::test]
async fn diagnostics_ingest_redacts_and_limits() {
    let env = setup_env();
    let body = json!({"session_id":"client","events":[event("Bearer abc123 password=hunter2") ]});
    let result = env.post("diagnostics/client", body, 200).await;
    assert_eq!(result["accepted"], 1);
    let raw = fs::read_to_string(env.state.join("diagnostics/client-freeze.jsonl")).unwrap();
    assert!(!raw.contains("abc123"));
    assert!(!raw.contains("hunter2"));
    assert!(!raw.contains("token=hidden"));
    let result = env
        .send(
            env.client.get(format!(
                "{}/diagnostics/client?limit=1&kind=freeze",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(result["count"], 1);
    assert_eq!(result["entries"][0]["session_id"], "client");
    assert!(result["entries"][0]["received_at"].is_string());
    let events = (0..100).map(|_| event("bounded")).collect::<Vec<_>>();
    for _ in 0..21 {
        env.post(
            "diagnostics/client",
            json!({"session_id":"bulk","events":events}),
            200,
        )
        .await;
    }
    let raw = fs::read_to_string(env.state.join("diagnostics/client-freeze.jsonl")).unwrap();
    assert!(raw.lines().count() <= 2_000);
    assert!(raw.len() <= 2 * 1024 * 1024);
}

#[tokio::test]
async fn diagnostics_rejects_bad_input_and_ordinary_lease() {
    let env = setup_env();
    let (code, _) = env
        .post_raw(
            "diagnostics/client",
            json!({"session_id":"client","events":[event("x")],"extra":true}),
        )
        .await;
    assert_eq!(code, 200);
    let (code, _) = env
        .post_raw(
            "diagnostics/client",
            json!({"session_id":"client","events":[{"at":"now","kind":"unknown"}]}),
        )
        .await;
    assert_eq!(code, 400);
    let group = env
        .post(
            "groups",
            json!({"title":"Worker","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let token = group["lease_token"].as_str().unwrap();
    let response = env
        .client
        .request(Method::GET, format!("{}/diagnostics/client", env.api))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 403);
}

#[tokio::test]
async fn quota_snapshots_policy_allows_operator_and_secretary() {
    let env = setup_env();
    let operator = env
        .send(
            env.client
                .get(format!("{}/quota/snapshots?limit=1", env.api)),
            200,
        )
        .await;
    assert_eq!(operator["count"].as_u64(), Some(0));
    let secretary = group(&env, "Secretary").await;
    let secretary_id = text(&secretary, "/group/id");
    let secretary_token = text(&secretary, "/lease_token");
    env.patch("settings/secretary", json!({"group_id": secretary_id}), 200)
        .await;
    assert_eq!(
        env.send(
            authed(
                &env,
                Method::GET,
                "quota/snapshots?limit=1",
                &secretary_token
            ),
            200
        )
        .await["count"]
            .as_u64(),
        Some(0)
    );
    let worker = group(&env, "Worker").await;
    let worker_token = text(&worker, "/lease_token");
    let (code, _) = env
        .send_raw(authed(
            &env,
            Method::GET,
            "quota/snapshots?limit=1",
            &worker_token,
        ))
        .await;
    assert_eq!(code, 403);
}
