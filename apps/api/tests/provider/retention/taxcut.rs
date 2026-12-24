use super::*;

async fn post_dispatch(env: &Env, token: &str, body: Value) -> (u16, String) {
    env.send_raw(
        env.client
            .post(format!("{}/secretary/dispatches", env.api))
            .bearer_auth(token)
            .json(&body),
    )
    .await
}

async fn count_leader_wakes(env: &Env, gid: &str, leader_id: &str) -> usize {
    let detail = env
        .send(env.client.get(format!("{}/groups/{gid}", env.api)), 200)
        .await;
    detail["posts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| {
            p["woke_agent_ids"]
                .as_array()
                .is_some_and(|w| w.iter().any(|v| v == leader_id))
        })
        .count()
}

#[tokio::test]
async fn direct_readonly_dispatch_runs_without_waking_target_leader() {
    let env = setup_env();
    let sec = env
        .post(
            "groups",
            json!({"title": "Secretary", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let sec_id = sec["group"]["id"].as_str().unwrap().to_string();
    let sec_leader_id = sec["leader"]["id"].as_str().unwrap().to_string();
    let sec_token = sec["lease_token"].as_str().unwrap().to_string();
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;

    let target = env
        .post(
            "groups",
            json!({"title": "Core", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let target_id = target["group"]["id"].as_str().unwrap().to_string();
    let target_leader_id = target["leader"]["id"].as_str().unwrap().to_string();

    for bad_tpl in ["agy-standard", "codex-standard"] {
        let payload = json!({
            "target_group_id": target_id,
            "summary": "Bad template",
            "body": "Should fail",
            "direct_readonly": true,
            "readonly_template": bad_tpl,
            "auto_deliver": true
        });
        let (code, _) = post_dispatch(&env, &sec_token, payload).await;
        assert_eq!(code, 400, "expected 400 for {bad_tpl}");
    }

    let missing_flag = json!({
        "target_group_id": target_id,
        "summary": "Missing flag",
        "body": "Should fail",
        "direct_readonly": false,
        "readonly_template": "pi-light",
        "auto_deliver": true
    });
    let (no_flag_code, _) = post_dispatch(&env, &sec_token, missing_flag).await;
    assert_eq!(no_flag_code, 400);

    let payload = json!({
        "target_group_id": target_id,
        "summary": "Inspect status",
        "body": "Read-only check only",
        "direct_readonly": true,
        "readonly_template": "pi-light",
        "auto_deliver": true
    });
    let (code, raw) = post_dispatch(&env, &sec_token, payload).await;
    assert_eq!(code, 201, "{raw}");
    let created: Value = serde_json::from_str(&raw).unwrap();
    let dispatch = &created["dispatch"];
    assert_eq!(dispatch["status"], "delivered");
    assert_eq!(dispatch["direct_readonly"], true);
    assert_eq!(dispatch["readonly_template"], "pi-light");
    let dispatch_id = dispatch["id"].as_str().unwrap().to_string();
    let leaf_id = dispatch["direct_agent_id"].as_str().unwrap().to_string();
    let task_id = dispatch["direct_task_id"].as_str().unwrap().to_string();

    assert_eq!(
        count_leader_wakes(&env, &target_id, &target_leader_id).await,
        0
    );
    let target_before = env
        .send(
            env.client.get(format!("{}/groups/{target_id}", env.api)),
            200,
        )
        .await;
    assert!(target_before["posts"].as_array().unwrap().iter().any(|p| {
        p["system_event"] == "dispatch_direct_readonly"
            && p["woke_agent_ids"].as_array().is_some_and(|w| w.is_empty())
    }));

    let submitted = env
        .post(
            &format!("groups/{target_id}/tasks/{task_id}/transition"),
            json!({"action": "submit", "wake": true, "verdict": "audit clean"}),
            200,
        )
        .await;
    assert_eq!(submitted["auto_settled"], true);
    assert_eq!(submitted["task"]["status"], "settled");

    assert_eq!(
        count_leader_wakes(&env, &target_id, &target_leader_id).await,
        0
    );
    let target_after = env
        .send(
            env.client.get(format!(
                "{}/groups/{target_id}?include_retired=true",
                env.api
            )),
            200,
        )
        .await;
    let leaf = target_after["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == leaf_id.as_str())
        .unwrap();
    assert!(!leaf["retired_at"].is_null());

    let list = env
        .send(
            env.client
                .get(format!("{}/secretary/dispatches", env.api))
                .bearer_auth(&sec_token),
            200,
        )
        .await;
    let done = list["dispatches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == dispatch_id.as_str())
        .unwrap();
    assert!(!done["completed_at"].is_null());

    let sec_detail = env
        .send(env.client.get(format!("{}/groups/{sec_id}", env.api)), 200)
        .await;
    let completed_post = sec_detail["posts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["system_event"] == "dispatch_completed")
        .unwrap();
    assert!(
        completed_post["body"]
            .as_str()
            .unwrap()
            .contains("audit clean")
    );
    assert!(
        completed_post["woke_agent_ids"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == sec_leader_id.as_str())
    );
}
