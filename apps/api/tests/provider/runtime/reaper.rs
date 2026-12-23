use super::*;
use reqwest::Method;

fn authed(env: &Env, method: Method, path: &str, token: &str) -> RequestBuilder {
    env.client
        .request(method, format!("{}/{path}", env.api))
        .bearer_auth(token)
}

fn text(v: &Value, key: &str) -> String {
    v.pointer(key).unwrap().as_str().unwrap().to_string()
}

#[tokio::test]
async fn settle_fallback_dirty_guard_and_paginated_agent_query() {
    let env = setup_env();
    let group = env
        .post(
            "groups",
            json!({"title": "ReaperE2E", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let gid = text(&group, "/group/id");
    let leader_tok = text(&group, "/lease_token");

    let w_settle = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "AlphaLeaf", "harness": "codex", "model": "gpt-5", "tags": ["wave:one"]}),
            201,
        )
        .await;
    let ws_id = text(&w_settle, "/agent/id");
    let ws_tok = text(&w_settle, "/lease_token");

    let t1 = env
        .send(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/tasks"),
                &leader_tok,
            )
            .json(&json!({
                "kind": "implement",
                "assignee_agent_id": ws_id,
                "title": "SpecialTokenTask",
                "summary": "work"
            })),
            201,
        )
        .await;
    let t1_id = text(&t1, "/task/id");
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{gid}/tasks/{t1_id}/transition"),
            &ws_tok,
        )
        .json(&json!({"action": "submit", "verdict": "done"})),
        200,
    )
    .await;
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{gid}/tasks/{t1_id}/transition"),
            &leader_tok,
        )
        .json(&json!({"action": "verify", "settle": true})),
        200,
    )
    .await;

    let w_keep = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "KeepLeaf", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let wk_id = text(&w_keep, "/agent/id");
    let wk_tok = text(&w_keep, "/lease_token");
    let t2 = env
        .send(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/tasks"),
                &leader_tok,
            )
            .json(&json!({
                "kind": "implement",
                "assignee_agent_id": wk_id,
                "title": "KeepTask",
                "summary": "keep"
            })),
            201,
        )
        .await;
    let t2_id = text(&t2, "/task/id");
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{gid}/tasks/{t2_id}/transition"),
            &wk_tok,
        )
        .json(&json!({"action": "submit"})),
        200,
    )
    .await;
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{gid}/tasks/{t2_id}/transition"),
            &leader_tok,
        )
        .json(&json!({"action": "verify", "settle": true, "keep_agent": true})),
        200,
    )
    .await;

    let w_res = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({
                "name": "ResidentHelper",
                "harness": "codex",
                "model": "gpt-5",
                "tags": ["resident"]
            }),
            201,
        )
        .await;
    let wr_id = text(&w_res, "/agent/id");
    let wr_tok = text(&w_res, "/lease_token");
    let t3 = env
        .send(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/tasks"),
                &leader_tok,
            )
            .json(&json!({
                "kind": "implement",
                "assignee_agent_id": wr_id,
                "title": "ResidentTask",
                "summary": "stay"
            })),
            201,
        )
        .await;
    let t3_id = text(&t3, "/task/id");
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{gid}/tasks/{t3_id}/transition"),
            &wr_tok,
        )
        .json(&json!({"action": "submit"})),
        200,
    )
    .await;
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{gid}/tasks/{t3_id}/transition"),
            &leader_tok,
        )
        .json(&json!({"action": "verify", "settle": true})),
        200,
    )
    .await;

    let dirty_dir = env.root.join("dirty_wt");
    fs::create_dir_all(&dirty_dir).unwrap();
    assert!(
        Command::new("git")
            .args(["init"])
            .current_dir(&dirty_dir)
            .output()
            .unwrap()
            .status
            .success()
    );
    fs::write(dirty_dir.join("wip.rs"), "dirty").unwrap();
    let w_dirty = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "DirtyLeaf", "harness": "codex", "model": "gpt-5", "cwd": dirty_dir}),
            201,
        )
        .await;
    let wd_id = text(&w_dirty, "/agent/id");
    let wd_tok = text(&w_dirty, "/lease_token");
    {
        let db = workshop_store::Store::open(env.state.join("workshop.db")).unwrap();
        let mut agent = db.get_agent(wd_id.parse().unwrap()).unwrap().unwrap();
        agent.worktree_path = Some(dirty_dir.clone());
        db.update_agent(&agent).unwrap();
    }
    let t4 = env
        .send(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/tasks"),
                &leader_tok,
            )
            .json(&json!({
                "kind": "implement",
                "assignee_agent_id": wd_id,
                "title": "DirtyTask",
                "summary": "dirty"
            })),
            201,
        )
        .await;
    let t4_id = text(&t4, "/task/id");
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{gid}/tasks/{t4_id}/transition"),
            &wd_tok,
        )
        .json(&json!({"action": "submit"})),
        200,
    )
    .await;
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{gid}/tasks/{t4_id}/transition"),
            &leader_tok,
        )
        .json(&json!({"action": "verify", "settle": true})),
        200,
    )
    .await;

    let active_list = env
        .send(
            env.client.get(format!("{}/groups/{gid}/agents", env.api)),
            200,
        )
        .await;
    assert_eq!(active_list["retired_count"], 1);
    let active_ids: Vec<_> = active_list["agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap())
        .collect();
    assert!(!active_ids.contains(&ws_id.as_str()));
    assert!(active_ids.contains(&wk_id.as_str()));
    assert!(active_ids.contains(&wr_id.as_str()));
    assert!(active_ids.contains(&wd_id.as_str()));
    assert!(dirty_dir.join("wip.rs").exists());
    for a in active_list["agents"].as_array().unwrap() {
        assert!(a["last_turn_at"].is_string());
        assert!(a["tags"].is_array());
        assert!(a["turn_state"].is_string());
    }

    let retired_list = env
        .send(
            env.client
                .get(format!("{}/groups/{gid}/agents?status=retired", env.api)),
            200,
        )
        .await;
    assert_eq!(retired_list["retired_count"], 1);
    assert_eq!(retired_list["agents"].as_array().unwrap().len(), 1);
    assert_eq!(retired_list["agents"][0]["id"], ws_id);
    assert!(retired_list["agents"][0]["retired_at"].is_string());

    let by_task = env
        .send(
            env.client.get(format!(
                "{}/groups/{gid}/agents?include_retired=true&q=specialtokentask",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(by_task["agents"].as_array().unwrap().len(), 1);
    assert_eq!(by_task["agents"][0]["id"], ws_id);

    let by_tag = env
        .send(
            env.client.get(format!(
                "{}/groups/{gid}/agents?include_retired=true&q=wave:one",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(by_tag["agents"].as_array().unwrap().len(), 1);
    assert_eq!(by_tag["agents"][0]["id"], ws_id);

    let by_tid = env
        .send(
            env.client.get(format!(
                "{}/groups/{gid}/agents?include_retired=true&q={t1_id}",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(by_tid["agents"].as_array().unwrap().len(), 1);
    assert_eq!(by_tid["agents"][0]["id"], ws_id);

    let override_active = env
        .send(
            env.client.get(format!(
                "{}/groups/{gid}/agents?include_retired=true&status=active",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(override_active["retired_count"], 1);
    assert!(
        override_active["agents"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["retired_at"].is_null())
    );

    let p1 = env
        .send(
            env.client.get(format!(
                "{}/groups/{gid}/agents?include_retired=true&limit=2",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(p1["agents"].as_array().unwrap().len(), 2);
    assert_eq!(p1["has_more"], true);
    let next = p1["next_cursor"].as_str().unwrap();
    let p2 = env
        .send(
            env.client.get(format!(
                "{}/groups/{gid}/agents?include_retired=true&limit=2&before={next}",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(p2["agents"].as_array().unwrap().len(), 2);
    assert_eq!(p2["has_more"], true);

    let full_group = env
        .send(env.client.get(format!("{}/groups/{gid}", env.api)), 200)
        .await;
    assert_eq!(full_group["retired_agent_count"], 1);
    assert_eq!(full_group["agents"].as_array().unwrap().len(), 4);

    let full_with_ret = env
        .send(
            env.client
                .get(format!("{}/groups/{gid}?include_retired=true", env.api)),
            200,
        )
        .await;
    assert_eq!(full_with_ret["retired_agent_count"], 1);
    assert_eq!(full_with_ret["agents"].as_array().unwrap().len(), 5);

    let brief = env
        .send(
            env.client
                .get(format!("{}/groups/{gid}?brief=true", env.api)),
            200,
        )
        .await;
    assert_eq!(brief["retired_agent_count"], 1);
    assert!(
        brief["agents"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["retired_at"].is_null())
    );
}
