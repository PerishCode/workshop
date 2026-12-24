use super::*;

#[tokio::test]
async fn p89_spawn_contract_matrix() {
    let env = setup_env();
    let group = group(&env, "P89").await;
    let gid = text(&group, "/group/id");
    let missing = env
        .post_raw(&format!("groups/{gid}/agents"), json!({"name": "Missing"}))
        .await;
    assert_eq!(missing.0, 400);
    assert!(missing.1.contains("micro: pi-light"));
    assert!(missing.1.contains("live 7d remaining: Codex"));
    assert!(missing.1.contains("next light:"));
    for kind in ["implement", "repair", "verify"] {
        let response = env
            .post_raw(
                &format!("groups/{gid}/agents"),
                json!({"name": format!("Bad{kind}"), "template": "pi-light", "task_kind": kind}),
            )
            .await;
        assert_eq!(response.0, 400);
    }
    let allowed = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "Poll", "template": "pi-light", "task_kind": "investigate"}),
            201,
        )
        .await;
    assert_eq!(allowed["agent"]["tier"], "micro");
    for (name, template) in [("CodexInv", "codex-light"), ("AgyInv", "agy-light")] {
        env.post(
            &format!("groups/{gid}/agents"),
            json!({"name": name, "template": template, "task_kind": "investigate"}),
            201,
        )
        .await;
    }
    let denied = env
        .post_raw(
            &format!("groups/{gid}/agents"),
            json!({"name": "StdInv", "template": "agy-standard", "task_kind": "investigate"}),
        )
        .await;
    assert_eq!(denied.0, 400);
    env.post(
        &format!("groups/{gid}/agents"),
        json!({"name": "StdInvOk", "template": "agy-standard", "task_kind": "investigate", "tier_reason": "multi module analysis"}),
        201,
    )
    .await;
    let heavy = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "HeavyOk", "template": "codex-standard", "task_kind": "implement", "tier_reason": "heavy backend surgery"}),
            201,
        )
        .await;
    assert!(
        heavy["routing_hint"]
            .as_str()
            .is_some_and(|s| s.contains("recommend"))
    );
}
async fn call(
    env: &Env,
    token: Option<&str>,
    method: Method,
    path: &str,
    body: Value,
) -> (u16, String) {
    let request = env
        .client
        .request(method, format!("{}/{path}", env.api))
        .json(&body);
    let request = match token {
        Some(value) => request.bearer_auth(value),
        None => request,
    };
    env.send_raw(request).await
}

async fn assert_forbidden(env: &Env, token: &str, pid: &str) {
    for (method, path, body) in [
        (
            Method::POST,
            "providers",
            json!({"name":"denied","base_url":"https://127.0.0.1:1","api_key":"secret"}),
        ),
        (
            Method::PATCH,
            &format!("providers/{pid}"),
            json!({"name":"denied-patch"}),
        ),
        (
            Method::POST,
            &format!("providers/{pid}/test"),
            json!({"timeout_secs":1}),
        ),
        (Method::DELETE, &format!("providers/{pid}"), json!({})),
    ] {
        let (status, _) = call(env, Some(token), method.clone(), path, body).await;
        assert_eq!(status, 403, "{method} {path}");
    }
}

#[tokio::test]
async fn provider_crud_and_probe_allow_only_operator_and_secretary_leader() {
    let env = setup_env();
    let secretary = group(&env, "Secretary").await;
    let secretary_id = text(&secretary, "/group/id");
    let secretary_token = text(&secretary, "/lease_token");
    env.patch("settings/secretary", json!({"group_id": secretary_id}), 200)
        .await;
    let deputy = env
        .post(
            &format!("groups/{secretary_id}/agents"),
            json!({"name":"Deputy","tags":["secretary:deputy"],"harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let deputy_token = text(&deputy, "/lease_token");
    let regular = group(&env, "Regular").await;
    let regular_id = text(&regular, "/group/id");
    let regular_leader_token = text(&regular, "/lease_token");
    let worker = env
        .post(
            &format!("groups/{regular_id}/agents"),
            json!({"name":"Worker","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let worker_token = text(&worker, "/lease_token");

    let (status, created) = call(&env, None, Method::POST, "providers", json!({"name":"operator-provider","base_url":"https://127.0.0.1:1","api_key":"operator-secret"})).await;
    assert_eq!(status, 201);
    assert!(!created.contains("operator-secret"));
    let pid = serde_json::from_str::<Value>(&created).unwrap()["provider"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (status, body) = call(&env, Some(&secretary_token), Method::POST, "providers", json!({"name":"secretary-provider","base_url":"https://127.0.0.1:1","api_key":"secretary-secret"})).await;
    assert_eq!(status, 201);
    assert!(!body.contains("secretary-secret"));
    let secretary_pid = serde_json::from_str::<Value>(&body).unwrap()["provider"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, body) = call(
        &env,
        Some(&secretary_token),
        Method::PATCH,
        &format!("providers/{secretary_pid}"),
        json!({"name":"secretary-updated"}),
    )
    .await;
    assert_eq!(status, 200);
    assert!(!body.contains("secretary-secret"));
    let (status, _) = call(
        &env,
        Some(&secretary_token),
        Method::POST,
        &format!("providers/{secretary_pid}/test"),
        json!({"timeout_secs":1}),
    )
    .await;
    assert_eq!(status, 200);
    let (status, _) = call(
        &env,
        Some(&secretary_token),
        Method::DELETE,
        &format!("providers/{secretary_pid}"),
        json!({}),
    )
    .await;
    assert_eq!(status, 200);

    assert_forbidden(&env, &deputy_token, &pid).await;
    assert_forbidden(&env, &regular_leader_token, &pid).await;
    assert_forbidden(&env, &worker_token, &pid).await;
    let (status, _) = call(
        &env,
        None,
        Method::PATCH,
        &format!("providers/{pid}"),
        json!({"name":"operator-updated"}),
    )
    .await;
    assert_eq!(status, 200);
    let (status, _) = call(
        &env,
        None,
        Method::POST,
        &format!("providers/{pid}/test"),
        json!({"timeout_secs":1}),
    )
    .await;
    assert_eq!(status, 200);
    let (status, _) = call(
        &env,
        None,
        Method::DELETE,
        &format!("providers/{pid}"),
        json!({}),
    )
    .await;
    assert_eq!(status, 200);
}
