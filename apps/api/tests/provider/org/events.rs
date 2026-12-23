use super::*;
use workshop_store::Store;

fn authed(env: &Env, method: reqwest::Method, path: &str, token: &str) -> RequestBuilder {
    env.client
        .request(method, format!("{}/{path}", env.api))
        .bearer_auth(token)
}

#[tokio::test]
async fn dispatch_completion_wakes_issuer_on_report_and_item_done() {
    let env = setup_env();
    let sec = env
        .post(
            "groups",
            json!({"title": "Desk", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let sec_id = sec["group"]["id"].as_str().unwrap().to_string();
    let sec_leader_id = sec["leader"]["id"].as_str().unwrap().to_string();
    let sec_tok = sec["lease_token"].as_str().unwrap().to_string();
    env.patch(
        "settings/secretary",
        json!({"group_id": sec_id, "alert_on_decide": false}),
        200,
    )
    .await;

    let deputy = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{sec_id}/agents"),
                &sec_tok,
            )
            .json(&json!({
                "name": "deputy-one",
                "harness": "codex",
                "model": "gpt-5",
                "tags": ["secretary:deputy"]
            })),
            201,
        )
        .await;
    let deputy_id = deputy["agent"]["id"].as_str().unwrap().to_string();
    let deputy_tok = deputy["lease_token"].as_str().unwrap().to_string();

    let l1 = env
        .send(
            authed(&env, reqwest::Method::POST, "groups", &sec_tok).json(&json!({
                "title": "Core",
                "harness": "codex",
                "model": "gpt-5"
            })),
            201,
        )
        .await;
    let l1_id = l1["group"]["id"].as_str().unwrap().to_string();
    let l1_leader_id = l1["leader"]["id"].as_str().unwrap().to_string();
    let l1_tok = l1["lease_token"].as_str().unwrap().to_string();

    let wake_cross = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{l1_id}/wakes"),
                &deputy_tok,
            )
            .json(&json!({"delay_secs": 300, "note": "cross check"})),
            201,
        )
        .await;
    assert_eq!(wake_cross["alarm"]["agent_id"], l1_leader_id);
    assert!(wake_cross["alarm"]["triggered_turn_id"].is_null());

    let wake_self = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{sec_id}/wakes"),
                &deputy_tok,
            )
            .json(&json!({"delay_secs": 300, "note": "self check"})),
            201,
        )
        .await;
    assert_eq!(wake_self["alarm"]["agent_id"], deputy_id);

    let first = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                "secretary/dispatches",
                &deputy_tok,
            )
            .json(&json!({
                "target_group_id": l1_id,
                "summary": "Ship feature",
                "body": "Report back when done",
                "trigger": "immediate",
                "auto_deliver": true,
                "wake_target": true
            })),
            201,
        )
        .await;
    let d1 = first["dispatch"]["id"].as_str().unwrap().to_string();
    assert_eq!(first["dispatch"]["issuer_group_id"], sec_id);
    assert_eq!(first["dispatch"]["issuer_agent_id"], deputy_id);
    assert!(first["dispatch"]["completed_at"].is_null());

    let reported = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{l1_id}/report"),
                &l1_tok,
            )
            .json(&json!({
                "kind": "done",
                "summary": "Feature shipped",
                "detail": "All gates green"
            })),
            200,
        )
        .await;
    assert_eq!(reported["woke_dispatch_issuers"], true);

    let (dup_status, _) = env
        .send_raw(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{l1_id}/report"),
                &l1_tok,
            )
            .json(&json!({"kind": "done", "summary": "Duplicate"})),
        )
        .await;
    assert_eq!(dup_status, 400);

    let board = env
        .send(env.client.get(format!("{}/groups/{sec_id}", env.api)), 200)
        .await;
    let done_posts: Vec<_> = board["posts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["system_event"] == "dispatch_completed")
        .collect();
    assert_eq!(done_posts.len(), 1);
    assert_eq!(done_posts[0]["woke_agent_ids"], json!([deputy_id]));
    assert!(done_posts[0]["body"].as_str().unwrap().contains(&d1));

    let db_check = Store::open(env.state.join("workshop.db")).unwrap();
    let stored_d1 = db_check.get_dispatch(d1.parse().unwrap()).unwrap().unwrap();
    assert!(stored_d1.completed_at.is_some());
    drop(db_check);

    let second = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                "secretary/dispatches",
                &sec_tok,
            )
            .json(&json!({
                "target_group_id": l1_id,
                "summary": "Close item",
                "body": "Move item to done",
                "trigger": "immediate",
                "auto_deliver": true,
                "wake_target": true
            })),
            201,
        )
        .await;
    assert_eq!(second["dispatch"]["issuer_agent_id"], sec_leader_id);
    let d2 = second["dispatch"]["id"].as_str().unwrap().to_string();

    let item = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{l1_id}/items"),
                &l1_tok,
            )
            .json(&json!({"title": "Item one", "lane": "in_progress"})),
            201,
        )
        .await;
    let iid = item["item"]["id"].as_str().unwrap().to_string();
    env.send(
        authed(
            &env,
            reqwest::Method::PATCH,
            &format!("groups/{l1_id}/items/{iid}"),
            &l1_tok,
        )
        .json(&json!({"lane": "done"})),
        200,
    )
    .await;

    let board2 = env
        .send(env.client.get(format!("{}/groups/{sec_id}", env.api)), 200)
        .await;
    let done_posts2: Vec<_> = board2["posts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["system_event"] == "dispatch_completed")
        .collect();
    assert_eq!(done_posts2.len(), 2);
    assert_eq!(done_posts2[1]["woke_agent_ids"], json!([sec_leader_id]));
    let body2 = done_posts2[1]["body"].as_str().unwrap();
    assert!(body2.contains("[Dispatch item_done]"));
    assert!(body2.contains(&d2));

    let db_check2 = Store::open(env.state.join("workshop.db")).unwrap();
    let stored_d2 = db_check2
        .get_dispatch(d2.parse().unwrap())
        .unwrap()
        .unwrap();
    assert!(stored_d2.completed_at.is_none());
    drop(db_check2);

    let final_report = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{l1_id}/report"),
                &l1_tok,
            )
            .json(&json!({"kind": "done", "summary": "All items complete"})),
            200,
        )
        .await;
    assert_eq!(final_report["woke_dispatch_issuers"], true);

    let db_check3 = Store::open(env.state.join("workshop.db")).unwrap();
    let closed_d2 = db_check3
        .get_dispatch(d2.parse().unwrap())
        .unwrap()
        .unwrap();
    assert!(closed_d2.completed_at.is_some());
}
