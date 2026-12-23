use super::*;

#[tokio::test]
async fn hierarchy_depth_report_and_retirement_guards() {
    let env = setup_env();
    let parent = env
        .post(
            "groups",
            json!({"title": "Parent", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let parent_id = parent["group"]["id"].as_str().unwrap();
    let child = env
        .post(
            "groups",
            json!({"title": "Child", "parent_group_id": parent_id, "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let child_id = child["group"]["id"].as_str().unwrap();
    let too_deep = env
        .post_raw(
            "groups",
            json!({"title": "Too deep", "parent_group_id": child_id, "harness": "codex", "model": "gpt-5"}),
        )
        .await;
    assert_eq!(too_deep.0, 400);
    let report = env
        .post(
            &format!("groups/{child_id}/report"),
            json!({"kind": "progress", "summary": "Started"}),
            200,
        )
        .await;
    assert_eq!(report["parent_group_id"], parent_id);
    assert_eq!(report["woke_parent_leader"], false);
    let done = env
        .post(
            &format!("groups/{child_id}/report"),
            json!({"kind": "done", "summary": "Finished"}),
            200,
        )
        .await;
    assert_eq!(done["post"]["system_event"], "child_done");
    let parent_posts = env
        .send(
            env.client
                .get(format!("{}/groups/{parent_id}/posts", env.api)),
            200,
        )
        .await;
    assert!(
        parent_posts["posts"][1]["body"]
            .as_str()
            .unwrap()
            .contains(child_id)
    );
    let blocked = env
        .post_raw(&format!("groups/{parent_id}/retire"), json!({}))
        .await;
    assert_eq!(blocked.0, 409);
    env.post(&format!("groups/{child_id}/retire"), json!({}), 200)
        .await;
    env.post(&format!("groups/{parent_id}/retire"), json!({}), 200)
        .await;
}

fn read_pi_primer(root: &std::path::Path) -> String {
    let raw = fs::read_to_string(root.join("pi_spawns.jsonl")).unwrap();
    let rec: Value = serde_json::from_str(raw.lines().last().unwrap()).unwrap();
    let args = rec["args"].as_array().unwrap();
    let path = args
        .windows(2)
        .find(|w| w[0].as_str() == Some("--append-system-prompt"))
        .and_then(|w| w[1].as_str())
        .unwrap();
    fs::read_to_string(path).unwrap()
}

fn authed(env: &Env, method: reqwest::Method, path: &str, token: &str) -> RequestBuilder {
    env.client
        .request(method, format!("{}/{path}", env.api))
        .bearer_auth(token)
}

#[tokio::test]
async fn l1_lease_delegates_steers_and_isolates_l2() {
    let env = setup_env();
    let l1 = env
        .post(
            "groups",
            json!({"title": "Platform L1", "harness": "pi", "model": "deepseek-chat"}),
            201,
        )
        .await;
    let l1_id = l1["group"]["id"].as_str().unwrap().to_string();
    let l1_tok = l1["lease_token"].as_str().unwrap().to_string();
    let l1_primer = read_pi_primer(&env.root);
    assert!(l1_primer.contains("workshop group create"));

    let worker = env
        .post(
            &format!("groups/{l1_id}/agents"),
            json!({"name": "Helper", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let worker_tok = worker["lease_token"].as_str().unwrap().to_string();

    let (worker_spawn, _) = env
        .send_raw(
            authed(&env, reqwest::Method::POST, "groups", &worker_tok)
                .json(&json!({"title": "Nope", "harness": "codex", "model": "gpt-5"})),
        )
        .await;
    assert_eq!(worker_spawn, 403);

    let l2 = env
        .send(
            authed(&env, reqwest::Method::POST, "groups", &l1_tok).json(&json!({
                "title": "Squad L2",
                "harness": "pi",
                "model": "deepseek-chat",
                "prompt": "Deliver bounded slice"
            })),
            201,
        )
        .await;
    let l2_id = l2["group"]["id"].as_str().unwrap().to_string();
    let l2_leader_id = l2["leader"]["id"].as_str().unwrap().to_string();
    let l2_tok = l2["lease_token"].as_str().unwrap().to_string();
    assert_eq!(l2["group"]["parent_group_id"], l1_id);
    let l2_primer = read_pi_primer(&env.root);
    assert!(l2_primer.contains("workshop group report-up"));
    assert!(l2_primer.contains(&l1_id));

    let (l3_status, _) = env
        .send_raw(
            authed(&env, reqwest::Method::POST, "groups", &l2_tok)
                .json(&json!({"title": "Depth 3", "harness": "codex", "model": "gpt-5"})),
        )
        .await;
    assert_eq!(l3_status, 403);

    let (l2_read_l1, _) = env
        .send_raw(authed(
            &env,
            reqwest::Method::GET,
            &format!("groups/{l1_id}/posts"),
            &l2_tok,
        ))
        .await;
    assert_eq!(l2_read_l1, 403);

    let listed = env
        .send(
            authed(
                &env,
                reqwest::Method::GET,
                &format!("groups?status=active&parent_id={l1_id}"),
                &l1_tok,
            ),
            200,
        )
        .await;
    assert_eq!(listed["groups"].as_array().unwrap().len(), 1);
    assert_eq!(listed["groups"][0]["id"], l2_id);

    let shown = env
        .send(
            authed(
                &env,
                reqwest::Method::GET,
                &format!("groups/{l2_id}"),
                &l1_tok,
            ),
            200,
        )
        .await;
    assert_eq!(shown["group"]["id"], l2_id);

    let (worker_show, _) = env
        .send_raw(authed(
            &env,
            reqwest::Method::GET,
            &format!("groups/{l2_id}"),
            &worker_tok,
        ))
        .await;
    assert_eq!(worker_show, 403);

    let posted = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{l2_id}/posts"),
                &l1_tok,
            )
            .json(&json!({"body": "Tighten verification", "mentions": ["Leader"], "wake": true})),
            201,
        )
        .await;
    assert_eq!(posted["post"]["author_label"], "Parent · Platform L1");

    let (self_prompt, _) = env
        .send_raw(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{l2_id}/agents/{l2_leader_id}/prompt"),
                &l2_tok,
            )
            .json(&json!({"text": "Self prompt", "steer": true})),
        )
        .await;
    assert_eq!(self_prompt, 403);

    let (worker_prompt, _) = env
        .send_raw(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{l2_id}/agents/{l2_leader_id}/prompt"),
                &worker_tok,
            )
            .json(&json!({"text": "Worker prompt", "steer": true})),
        )
        .await;
    assert_eq!(worker_prompt, 403);

    env.send(
        authed(
            &env,
            reqwest::Method::POST,
            &format!("groups/{l2_id}/agents/{l2_leader_id}/prompt"),
            &l1_tok,
        )
        .json(&json!({"text": "Status update?", "steer": true})),
        200,
    )
    .await;

    let report = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{l2_id}/report"),
                &l2_tok,
            )
            .json(&json!({"kind": "done", "summary": "Verified commit ready"})),
            200,
        )
        .await;
    assert_eq!(report["woke_parent_leader"], true);

    env.send(
        authed(
            &env,
            reqwest::Method::POST,
            &format!("groups/{l2_id}/retire"),
            &l1_tok,
        )
        .json(&json!({"reason": "merged"})),
        200,
    )
    .await;
    let parent_posts = env
        .send(
            env.client.get(format!("{}/groups/{l1_id}/posts", env.api)),
            200,
        )
        .await;
    let events: Vec<&str> = parent_posts["posts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["system_event"].as_str())
        .collect();
    assert!(events.contains(&"child_created"));
    assert!(events.contains(&"child_done"));
    assert!(events.contains(&"child_retired"));
}
