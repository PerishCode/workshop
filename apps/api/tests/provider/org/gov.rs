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

async fn as_post(env: &Env, tok: &str, path: &str, body: Value) -> u16 {
    env.send_raw(authed(env, Method::POST, path, tok).json(&body))
        .await
        .0
}

async fn group(env: &Env, title: &str) -> Value {
    let body = json!({"title":title,"harness":"codex","model":"gpt-5"});
    env.post("groups", body, 201).await
}

async fn assign(env: &Env, gid: &str, leader: &str, title: &str) -> String {
    let body = json!({
        "kind": "implement",
        "assignee_agent_id": leader,
        "title": title,
        "summary": "x".repeat(300),
        "steps": ["one", "two"],
    });
    let made = env.post(&format!("groups/{gid}/tasks"), body, 201).await;
    text(&made, "/task/id")
}

async fn step(env: &Env, gid: &str, tid: &str, body: Value, status: u16) -> Value {
    let path = format!("groups/{gid}/tasks/{tid}/transition");
    env.post(&path, body, status).await
}

#[tokio::test]
async fn verified_is_not_open_work_and_task_api_filters() {
    let env = setup_env();
    let sec = group(&env, "Desk").await;
    let sec_id = text(&sec, "/group/id");
    let sec_tok = text(&sec, "/lease_token");
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let g = group(&env, "Delivery").await;
    let gid = text(&g, "/group/id");
    let leader = text(&g, "/leader/id");

    let verified = assign(&env, &gid, &leader, "verified").await;
    step(&env, &gid, &verified, json!({"action":"submit"}), 200).await;
    step(&env, &gid, &verified, json!({"action":"verify"}), 200).await;

    let radar = env
        .send(authed(&env, Method::GET, "secretary/radar", &sec_tok), 200)
        .await;
    let row = radar["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == gid)
        .unwrap()
        .clone();
    assert_eq!(row["has_open_work"], false);
    let brief = env
        .send(
            env.client
                .get(format!("{}/groups/{gid}?brief=true", env.api)),
            200,
        )
        .await;
    assert!(brief["tasks"].as_array().unwrap().is_empty());

    let open = assign(&env, &gid, &leader, "open").await;
    let settled = assign(&env, &gid, &leader, "settled").await;
    let cancelled = assign(&env, &gid, &leader, "cancelled").await;
    step(&env, &gid, &cancelled, json!({"action":"cancel"}), 200).await;
    let one = step(&env, &gid, &settled, json!({"action":"submit"}), 200).await;
    assert_eq!(one["task"]["status"], "submitted");
    let done = step(
        &env,
        &gid,
        &settled,
        json!({"action":"verify","settle":true,"verdict":"good"}),
        200,
    )
    .await;
    assert_eq!(done["task"]["status"], "settled");
    assert_eq!(done["task"]["verdict"], "good");
    let again = step(
        &env,
        &gid,
        &verified,
        json!({"action":"verify","settle":true}),
        200,
    )
    .await;
    assert_eq!(again["task"]["status"], "settled");
    let (code, _) = env
        .post_raw(
            &format!("groups/{gid}/tasks/{open}/transition"),
            json!({"action":"cancel","settle":true}),
        )
        .await;
    assert_eq!(code, 400);

    let listing = env
        .send(
            env.client.get(format!(
                "{}/groups/{gid}/tasks?open=true&brief=true",
                env.api
            )),
            200,
        )
        .await;
    let tasks = listing["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 1);
    let t = &tasks[0];
    assert_eq!(t["id"], open);
    assert!(t.get("summary").is_none() && t.get("steps").is_none());
    assert_eq!(t["summary_bytes"], 300);
    assert_eq!(t["step_count"], 2);
    assert_eq!(t["steps_done"], 0);

    let all = env
        .send(
            env.client
                .get(format!("{}/groups/{gid}/tasks?brief=true", env.api)),
            200,
        )
        .await;
    assert_eq!(all["tasks"].as_array().unwrap().len(), 4);
    let full = env
        .send(
            env.client
                .get(format!("{}/groups/{gid}/tasks?open=true", env.api)),
            200,
        )
        .await;
    assert!(full["tasks"][0]["steps"].is_array());

    let worker = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name":"Aide","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let wtok = text(&worker, "/lease_token");
    let ok = json!({"type":"object","properties":{"ok":{"type":"boolean"}}});
    let made = env
        .send(
            authed(&env, Method::POST, "interactions", &wtok).json(&json!({
                "title": "call",
                "schema": ok,
                "route": "hierarchical"
            })),
            201,
        )
        .await;
    assert_eq!(made["interaction"]["route"], "escalate");
}

#[tokio::test]
async fn secretary_zero_token_l1_governance() {
    let env = setup_env();
    let sec = group(&env, "Desk").await;
    let sec_id = text(&sec, "/group/id");
    let sec_tok = text(&sec, "/lease_token");
    let sec_leader = text(&sec, "/leader/id");
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let aide = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({"name":"Aide","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let aide_tok = text(&aide, "/lease_token");
    let aide_id = text(&aide, "/agent/id");

    let l1 = group(&env, "Platform").await;
    let l1_id = text(&l1, "/group/id");
    let l1_tok = text(&l1, "/lease_token");
    let l1_leader = text(&l1, "/leader/id");
    let l1_worker = env
        .post(
            &format!("groups/{l1_id}/agents"),
            json!({"name":"Hand","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let l1_worker_id = text(&l1_worker, "/agent/id");
    let l2 = env
        .send(
            authed(&env, Method::POST, "groups", &l1_tok)
                .json(&json!({"title":"Child","harness":"codex","model":"gpt-5"})),
            201,
        )
        .await;
    let l2_id = text(&l2, "/group/id");
    let l2_leader = text(&l2, "/leader/id");

    let hint = format!("groups/{l1_id}/hint");
    for body in [
        json!({"action":"mute"}),
        json!({"action":"unmute"}),
        json!({"action":"snooze","snooze_mins":30}),
        json!({"cadence":"1h"}),
    ] {
        assert_eq!(as_post(&env, &sec_tok, &hint, body.clone()).await, 200);
        assert_eq!(as_post(&env, &aide_tok, &hint, body).await, 403);
    }
    let l2_hint = format!("groups/{l2_id}/hint");
    assert_eq!(
        as_post(&env, &sec_tok, &l2_hint, json!({"action":"mute"})).await,
        403
    );

    let tpl = json!({"name":"custom","harness":"codex","model":"gpt-5"});
    let made = env
        .send(
            authed(&env, Method::POST, "templates", &sec_tok).json(&tpl),
            201,
        )
        .await;
    let tid = text(&made, "/template/id");
    assert_eq!(as_post(&env, &l1_tok, "templates", tpl.clone()).await, 403);
    assert_eq!(as_post(&env, &aide_tok, "templates", tpl).await, 403);
    let path = format!("templates/{tid}");
    let patched = env
        .send(
            authed(&env, Method::PATCH, &path, &sec_tok).json(&json!({"model":"gpt-5-mini"})),
            200,
        )
        .await;
    assert_eq!(patched["template"]["model"], "gpt-5-mini");
    for tok in [&l1_tok, &aide_tok] {
        let (code, _) = env
            .send_raw(authed(&env, Method::PATCH, &path, tok).json(&json!({"model":"x"})))
            .await;
        assert_eq!(code, 403);
        let (code, _) = env.send_raw(authed(&env, Method::DELETE, &path, tok)).await;
        assert_eq!(code, 403);
    }

    let listed = env
        .send(env.client.get(format!("{}/templates", env.api)), 200)
        .await;
    let builtin = listed["templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["builtin"] == true)
        .map(|t| text(t, "/id"));
    if let Some(bid) = builtin {
        let bpath = format!("templates/{bid}");
        let (code, _) = env
            .send_raw(authed(&env, Method::PATCH, &bpath, &sec_tok).json(&json!({"model":"x"})))
            .await;
        assert_eq!(code, 403);
        let (code, _) = env
            .send_raw(authed(&env, Method::DELETE, &bpath, &sec_tok))
            .await;
        assert_eq!(code, 409);
    }

    let (code, _) = env
        .send_raw(authed(&env, Method::DELETE, &path, &sec_tok))
        .await;
    assert_eq!(code, 200);

    let rebind = |gid: &str, aid: &str| format!("groups/{gid}/agents/{aid}/rebind");
    let body = json!({"model":"gpt-5-mini"});
    for aid in [&l1_leader, &l1_worker_id] {
        let path = rebind(&l1_id, aid);
        assert_eq!(as_post(&env, &sec_tok, &path, body.clone()).await, 200);
        assert_eq!(as_post(&env, &aide_tok, &path, body.clone()).await, 403);
    }
    let l2_path = rebind(&l2_id, &l2_leader);
    assert_eq!(as_post(&env, &sec_tok, &l2_path, body.clone()).await, 403);
    let own = rebind(&sec_id, &sec_leader);
    assert_eq!(as_post(&env, &sec_tok, &own, body.clone()).await, 403);
    let aide_path = rebind(&sec_id, &aide_id);
    assert_eq!(as_post(&env, &sec_tok, &aide_path, body).await, 200);
    let stop_l1 = format!("groups/{l1_id}/agents/{l1_worker_id}/stop");
    assert_eq!(as_post(&env, &sec_tok, &stop_l1, json!({})).await, 403);
    let cancel_l1 = format!("groups/{l1_id}/agents/{l1_worker_id}/cancel");
    assert_eq!(as_post(&env, &sec_tok, &cancel_l1, json!({})).await, 403);
}

#[tokio::test]
async fn finished_leaf_lifecycle_regression() {
    let env = setup_env();
    let g = group(&env, "Leaf lifecycle").await;
    let gid = text(&g, "/group/id");
    let worker = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name":"Worker","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let worker_id = text(&worker, "/agent/id");
    let task = env
        .post(
            &format!("groups/{gid}/tasks"),
            json!({"kind":"implement","assignee_agent_id":worker_id,"title":"leaf","summary":"x"}),
            201,
        )
        .await;
    let tid = text(&task, "/task/id");
    step(&env, &gid, &tid, json!({"action":"submit"}), 200).await;
    let agents = env
        .send(env.client.get(format!("{}/groups/{gid}", env.api)), 200)
        .await;
    assert!(
        agents["agents"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == worker_id && a["retired_at"].is_null())
    );
    step(
        &env,
        &gid,
        &tid,
        json!({"action":"verify","settle":true,"keep_agent":true}),
        200,
    )
    .await;
    let dry = env
        .post(
            &format!("groups/{gid}/agents/prune"),
            json!({"dry_run":true,"idle_mins":1}),
            200,
        )
        .await;
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["pruned"].as_array().unwrap().len(), 0);
    let pruned = env
        .post(
            &format!("groups/{gid}/agents/prune"),
            json!({"dry_run":false,"idle_mins":0}),
            200,
        )
        .await;
    assert_eq!(pruned["pruned"].as_array().unwrap().len(), 1);
    let leader = text(&g, "/leader/id");
    let secretary = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name":"Deputy","harness":"codex","model":"gpt-5","tags":["secretary:deputy"]}),
            201,
        )
        .await;
    let persistent = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name":"Standing","harness":"codex","model":"gpt-5","tags":["persistent"]}),
            201,
        )
        .await;
    let result = env
        .post(
            &format!("groups/{gid}/agents/prune"),
            json!({"dry_run":false,"idle_mins":0}),
            200,
        )
        .await;
    assert_eq!(result["pruned"].as_array().unwrap().len(), 0);
    let current = env
        .send(env.client.get(format!("{}/groups/{gid}", env.api)), 200)
        .await;
    for id in [
        leader,
        text(&secretary, "/agent/id"),
        text(&persistent, "/agent/id"),
    ] {
        assert!(
            current["agents"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["id"] == id && a["retired_at"].is_null())
        );
    }
}
