use super::*;

fn choice_schema() -> Value {
    json!({
        "type": "object",
        "properties": {"ok": {"type": "boolean"}},
        "required": ["ok"]
    })
}

#[tokio::test]
async fn escalate_to_operator_refreshes_human_ttl_and_hold() {
    let env = setup_env();
    let group = env
        .post(
            "groups",
            json!({"title": "Escalate Group", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let gid = group["group"]["id"].as_str().unwrap().to_string();
    let worker = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "Worker", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let worker_tok = worker["lease_token"].as_str().unwrap().to_string();

    let body = json!({
        "title": "Confirm deploy",
        "facts": ["short ttl source card"],
        "schema": choice_schema(),
        "route": "escalate",
        "ttl_secs": 600,
        "on_timeout": "expire"
    });
    let req = env
        .client
        .post(format!("{}/interactions", env.api))
        .bearer_auth(&worker_tok)
        .json(&body);
    let (code, created_raw) = env.send_raw(req).await;
    assert_eq!(code, 201, "create interaction: {created_raw}");
    let created: Value = serde_json::from_str(&created_raw).unwrap();
    let id = created["interaction"]["id"].as_str().unwrap().to_string();
    assert_eq!(created["interaction"]["target"], "leader");
    assert_eq!(created["interaction"]["ttl_secs"], 600);
    assert_eq!(created["interaction"]["on_timeout"], "expire");

    let before = time::OffsetDateTime::now_utc();
    let escalated = env
        .post(&format!("interactions/{id}/escalate"), json!({}), 200)
        .await;
    let item = &escalated["interaction"];
    assert_eq!(item["target"], workshop_core::HUMAN_TAG);
    assert_eq!(item["ttl_secs"], 14_400);
    assert_eq!(item["on_timeout"], "hold");
    let expires_at = time::OffsetDateTime::parse(
        item["expires_at"].as_str().unwrap(),
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    let delta_secs = (expires_at - before).whole_seconds();
    assert!(
        (14_340..=14_460).contains(&delta_secs),
        "expected ~4h expires_at, got {delta_secs}s"
    );

    let body2 = json!({
        "title": "Custom override",
        "facts": ["explicit ttl and policy"],
        "schema": choice_schema(),
        "route": "escalate",
        "ttl_secs": 600,
        "on_timeout": "expire"
    });
    let req2 = env
        .client
        .post(format!("{}/interactions", env.api))
        .bearer_auth(&worker_tok)
        .json(&body2);
    let (code2, created2_raw) = env.send_raw(req2).await;
    assert_eq!(code2, 201, "create second interaction: {created2_raw}");
    let created2: Value = serde_json::from_str(&created2_raw).unwrap();
    let id2 = created2["interaction"]["id"].as_str().unwrap().to_string();

    let overridden = env
        .post(
            &format!("interactions/{id2}/escalate"),
            json!({"ttl_secs": 1800, "on_timeout": "expire"}),
            200,
        )
        .await;
    assert_eq!(
        overridden["interaction"]["target"],
        workshop_core::HUMAN_TAG
    );
    assert_eq!(overridden["interaction"]["ttl_secs"], 1800);
    assert_eq!(overridden["interaction"]["on_timeout"], "expire");

    let direct_human = env
        .post(
            "interactions",
            json!({
                "title": "Direct operator review",
                "source_group_id": gid,
                "facts": ["operator default"],
                "schema": choice_schema(),
                "target": workshop_core::HUMAN_TAG,
                "route": "escalate"
            }),
            201,
        )
        .await;
    assert_eq!(
        direct_human["interaction"]["target"],
        workshop_core::HUMAN_TAG
    );
    assert_eq!(direct_human["interaction"]["ttl_secs"], 14_400);
    assert_eq!(direct_human["interaction"]["on_timeout"], "hold");
}

#[tokio::test]
async fn intermediate_callbacks_post_quietly_while_terminal_wakes() {
    let env = setup_env();
    let sec = env
        .post(
            "groups",
            json!({"title": "Secretary", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let sec_id = sec["group"]["id"].as_str().unwrap().to_string();
    let sec_tok = sec["lease_token"].as_str().unwrap().to_string();
    env.send(
        env.client
            .patch(format!("{}/settings/secretary", env.api))
            .json(&json!({"group_id": sec_id})),
        200,
    )
    .await;

    let work = env
        .post(
            "groups",
            json!({"title": "Worker Group", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let work_id = work["group"]["id"].as_str().unwrap().to_string();
    let work_tok = work["lease_token"].as_str().unwrap().to_string();

    let dispatch_body = json!({
        "target_group_id": work_id,
        "summary": "Check status",
        "body": "Report progress and finish",
        "trigger": "immediate"
    });
    let dispatch_req = env
        .client
        .post(format!("{}/secretary/dispatches", env.api))
        .bearer_auth(&sec_tok)
        .json(&dispatch_body);
    let (code, disp_raw) = env.send_raw(dispatch_req).await;
    assert_eq!(code, 201, "create dispatch: {disp_raw}");

    let (prog_code, prog_raw) = env
        .send_raw(
            env.client
                .post(format!("{}/groups/{work_id}/report", env.api))
                .bearer_auth(&work_tok)
                .json(&json!({"kind": "progress", "summary": "halfway", "wake": true})),
        )
        .await;
    assert_eq!(prog_code, 200, "progress report: {prog_raw}");

    let board_mid = env
        .send(
            env.client.get(format!("{}/groups/{sec_id}/posts", env.api)),
            200,
        )
        .await;
    let mid_posts = board_mid["posts"].as_array().unwrap();
    let prog_post = mid_posts
        .iter()
        .find(|p| {
            p["body"]
                .as_str()
                .unwrap_or("")
                .contains("[Dispatch progress]")
        })
        .expect("expected quiet progress post");
    assert!(
        prog_post["woke_agent_ids"].as_array().unwrap().is_empty(),
        "progress post must not wake leader/envoy: {prog_post}"
    );

    let (done_code, done_raw) = env
        .send_raw(
            env.client
                .post(format!("{}/groups/{work_id}/report", env.api))
                .bearer_auth(&work_tok)
                .json(&json!({"kind": "done", "summary": "all done"})),
        )
        .await;
    assert_eq!(done_code, 200, "done report: {done_raw}");

    let board_end = env
        .send(
            env.client.get(format!("{}/groups/{sec_id}/posts", env.api)),
            200,
        )
        .await;
    let end_posts = board_end["posts"].as_array().unwrap();
    let done_post = end_posts
        .iter()
        .find(|p| p["body"].as_str().unwrap_or("").contains("[Dispatch done]"))
        .expect("expected done post");
    assert!(
        !done_post["woke_agent_ids"].as_array().unwrap().is_empty(),
        "done post must wake leader/envoy: {done_post}"
    );
}
