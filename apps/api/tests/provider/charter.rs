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

async fn make_group(env: &Env, title: &str) -> Value {
    let body = json!({"title":title,"harness":"codex","model":"gpt-5"});
    env.post("groups", body, 201).await
}

#[tokio::test]
async fn charter_bylaws_prompt_sync_and_auth() {
    let env = setup_env();
    let sec = make_group(&env, "Desk").await;
    let sec_id = text(&sec, "/group/id");
    let sec_tok = text(&sec, "/lease_token");
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;

    let g = make_group(&env, "Platform").await;
    let gid = text(&g, "/group/id");
    let leader_id = text(&g, "/leader/id");
    let leader_tok = text(&g, "/lease_token");
    let worker = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name":"Worker","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let worker_tok = text(&worker, "/lease_token");

    let initial = env
        .send(authed(&env, Method::GET, "charter", &worker_tok), 200)
        .await;
    assert_eq!(initial["charter"]["rev"], 1);
    assert!(
        initial["charter"]["body"]
            .as_str()
            .unwrap()
            .contains("workshop interact create --route hierarchical")
    );

    let (code, _) = env
        .send_raw(authed(&env, Method::PATCH, "charter", &leader_tok).json(&json!({"body":"nope"})))
        .await;
    assert_eq!(code, 403);
    let (code, _) = env
        .send_raw(authed(&env, Method::PATCH, "charter", &sec_tok).json(&json!({"body":"   "})))
        .await;
    assert_eq!(code, 400);
    let (code, _) = env
        .send_raw(
            authed(&env, Method::PATCH, "charter", &sec_tok)
                .json(&json!({"body": "x".repeat(2001)})),
        )
        .await;
    assert_eq!(code, 400);

    let p0 = env
        .send(
            authed(
                &env,
                Method::GET,
                &format!("groups/{gid}/prompt"),
                &leader_tok,
            ),
            200,
        )
        .await;
    assert_eq!(p0["sync"]["in_sync"], 2);
    assert_eq!(p0["sync"]["stale"], 0);
    assert!(
        p0["prompts"]["leader"]
            .as_str()
            .unwrap()
            .contains("[Workshop Charter · rev 1]")
    );
    assert!(
        p0["prompts"]["worker"]
            .as_str()
            .unwrap()
            .contains("(No group bylaws configured.)")
    );

    let updated = env
        .send(
            authed(&env, Method::PATCH, "charter", &sec_tok)
                .json(&json!({"body": "Follow strict charter rules."})),
            200,
        )
        .await;
    assert_eq!(updated["charter"]["rev"], 2);
    let same = env
        .patch(
            "charter",
            json!({"body": "Follow strict charter rules."}),
            200,
        )
        .await;
    assert_eq!(same["charter"]["rev"], 2);

    let (code, _) = env
        .send_raw(
            authed(&env, Method::PATCH, &format!("groups/{gid}"), &worker_tok)
                .json(&json!({"scope": "blocked"})),
        )
        .await;
    assert_eq!(code, 403);

    let patched_sec = env
        .send(
            authed(&env, Method::PATCH, &format!("groups/{gid}"), &sec_tok).json(&json!({
                "scope": "Own platform runtime and API.",
                "bylaws": "Always run cargo test and pnpm guard."
            })),
            200,
        )
        .await;
    assert_eq!(patched_sec["group"]["bylaws_rev"], 1);
    assert_eq!(
        patched_sec["group"]["scope"],
        "Own platform runtime and API."
    );
    assert_eq!(
        patched_sec["group"]["goal"],
        "Always run cargo test and pnpm guard."
    );

    let noop = env
        .send(
            authed(&env, Method::PATCH, &format!("groups/{gid}"), &leader_tok).json(&json!({
                "scope": "Own platform runtime and API.",
                "goal": "Always run cargo test and pnpm guard."
            })),
            200,
        )
        .await;
    assert_eq!(noop["group"]["bylaws_rev"], 1);

    let patched_leader = env
        .send(
            authed(&env, Method::PATCH, &format!("groups/{gid}"), &leader_tok)
                .json(&json!({"bylaws": "Verify before merge and push."})),
            200,
        )
        .await;
    assert_eq!(patched_leader["group"]["bylaws_rev"], 2);

    let p1 = env
        .send(
            authed(
                &env,
                Method::GET,
                &format!("groups/{gid}/prompt?role=leader"),
                &sec_tok,
            ),
            200,
        )
        .await;
    assert_eq!(p1["role"], "leader");
    assert_eq!(p1["sync"]["in_sync"], 0);
    assert_eq!(p1["sync"]["stale"], 2);
    assert!(
        p1["prompt"]
            .as_str()
            .unwrap()
            .contains("[Group Bylaws · Platform · rev 2]")
    );
    assert!(
        p1["prompt"]
            .as_str()
            .unwrap()
            .contains("Scope: Own platform runtime and API.")
    );
    assert!(
        p1["prompt"]
            .as_str()
            .unwrap()
            .contains("Verify before merge and push.")
    );

    let brief = env
        .send(
            authed(
                &env,
                Method::GET,
                &format!("groups/{gid}?brief=true"),
                &sec_tok,
            ),
            200,
        )
        .await;
    assert_eq!(brief["group"]["scope"], "Own platform runtime and API.");
    assert_eq!(brief["group"]["bylaws_rev"], 2);
    assert_eq!(brief["counts"]["stale_leases"], 2);
    assert_eq!(brief["counts"]["in_sync_leases"], 0);

    let radar = env
        .send(authed(&env, Method::GET, "secretary/radar", &sec_tok), 200)
        .await;
    assert_eq!(radar["charter_rev"], 2);
    let row = radar["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == gid)
        .unwrap();
    assert_eq!(row["scope"], "Own platform runtime and API.");
    assert_eq!(row["bylaws_rev"], 2);
    assert_eq!(row["stale_leases"], 2);
    assert_eq!(row["in_sync_leases"], 0);

    env.post(
        &format!("groups/{gid}/agents/{leader_id}/rebind"),
        json!({"harness":"codex","model":"gpt-5"}),
        200,
    )
    .await;
    let p2 = env
        .send(
            authed(&env, Method::GET, &format!("groups/{gid}/prompt"), &sec_tok),
            200,
        )
        .await;
    assert_eq!(p2["sync"]["in_sync"], 1);
    assert_eq!(p2["sync"]["stale"], 1);
}

#[tokio::test]
async fn p61_rename_wake_deputy_and_local_open() {
    let env = setup_env();
    let sec = make_group(&env, "Sec").await;
    let sgid = text(&sec, "/group/id");
    let sec_lead_id = text(&sec, "/leader/id");
    env.patch("settings/secretary", json!({"group_id": sgid}), 200)
        .await;
    let deputy = env
        .post(
            &format!("groups/{sgid}/agents"),
            json!({"name":"deputy","harness":"codex","model":"gpt-5","tags":["secretary:deputy"]}),
            201,
        )
        .await;
    let deputy_id = text(&deputy, "/agent/id");
    let deputy_tok = text(&deputy, "/lease_token");
    let worker = env
        .post(
            &format!("groups/{sgid}/agents"),
            json!({"name":"echo","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let worker_id = text(&worker, "/agent/id");
    let worker_tok = text(&worker, "/lease_token");

    let rename_url = format!("groups/{sgid}/agents/{sec_lead_id}");
    let renamed = env
        .send(
            authed(&env, Method::PATCH, &rename_url, &deputy_tok).json(&json!({"name":"iris"})),
            200,
        )
        .await;
    assert_eq!(renamed["agent"]["name"], "iris");
    let conflict_url = format!("groups/{sgid}/agents/{worker_id}");
    env.send(
        authed(&env, Method::PATCH, &conflict_url, &deputy_tok).json(&json!({"name":"iris"})),
        409,
    )
    .await;

    let p = env
        .send(
            authed(
                &env,
                Method::GET,
                &format!("groups/{sgid}/prompt"),
                &deputy_tok,
            ),
            200,
        )
        .await;
    assert!(
        p["prompts"]["worker"]
            .as_str()
            .unwrap()
            .contains("--mention iris")
    );

    let post = env
        .post(
            &format!("groups/{sgid}/posts"),
            json!({"author_label":"Operator","body":"ping","mentions":["Leader"],"wake":true}),
            201,
        )
        .await;
    assert_eq!(post["post"]["woke_agent_ids"], json!([sec_lead_id]));

    let wake_url = format!("groups/{sgid}/wakes");
    let self_wake = env
        .send(
            authed(&env, Method::POST, &wake_url, &worker_tok)
                .json(&json!({"delay_secs":300,"note":"self","agent_id":worker_id})),
            201,
        )
        .await;
    assert_eq!(self_wake["alarm"]["agent_id"], worker_id);
    env.send(
        authed(&env, Method::POST, &wake_url, &worker_tok)
            .json(&json!({"delay_secs":300,"note":"other","agent_id":deputy_id})),
        403,
    )
    .await;

    let work = make_group(&env, "Ops").await;
    let wgid = text(&work, "/group/id");
    let dispatch = json!({"target_group_id":wgid,"summary":"Go","body":"Run"});
    env.send(
        authed(&env, Method::POST, "secretary/dispatches", &deputy_tok).json(&dispatch),
        201,
    )
    .await;

    let ch_body = json!({"name":"feishu-sec","kind":"feishu","mode":"ingress_and_delivery","delivery_policy":"secretary_only"});
    let ch = env.post("channels", ch_body, 201).await;
    let cid = text(&ch, "/channel/id");
    let deliver = json!({"idempotency_key":"k1","action":{"action":"send_message","receive_id_type":"chat_id","receive_id":"oc_1","msg_type":"text","content":"{}"}});
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("channels/{cid}/deliver"),
            &deputy_tok,
        )
        .json(&deliver),
        403,
    )
    .await;

    env.send(
        authed(&env, Method::POST, "local/open", &deputy_tok).json(&json!({"path":"/etc/hosts"})),
        403,
    )
    .await;
    env.post("local/open", json!({"path":"../secret"}), 400)
        .await;
    env.post("local/open", json!({"path":"/nonexistent/path/xyz"}), 404)
        .await;
}

#[tokio::test]
async fn p81_secretary_bylaws_seed_and_fallback() {
    let env = setup_env();
    let sec = make_group(&env, "Office").await;
    let sec_id = text(&sec, "/group/id");
    let sec_tok = text(&sec, "/lease_token");
    assert!(sec["group"]["goal"].is_null());
    assert_eq!(sec["group"]["bylaws_rev"], 0);

    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let seeded = env
        .send(
            authed(
                &env,
                Method::GET,
                &format!("groups/{sec_id}?brief=true"),
                &sec_tok,
            ),
            200,
        )
        .await;
    assert_eq!(seeded["group"]["bylaws_rev"], 1);
    assert_eq!(
        seeded["group"]["goal"],
        workshop_core::default_secretary_bylaws()
    );

    env.send(
        authed(&env, Method::PATCH, &format!("groups/{sec_id}"), &sec_tok)
            .json(&json!({"bylaws": ""})),
        200,
    )
    .await;
    let preview = env
        .send(
            authed(
                &env,
                Method::GET,
                &format!("groups/{sec_id}/prompt"),
                &sec_tok,
            ),
            200,
        )
        .await;
    for role in ["leader", "deputy", "worker"] {
        let rendered = preview["prompts"][role].as_str().unwrap();
        assert!(rendered.contains("Efficiency / Quota Deputy"));
        assert!(!rendered.contains("(No group bylaws configured.)"));
    }

    let custom = "Custom secretary rules.";
    env.send(
        authed(&env, Method::PATCH, &format!("groups/{sec_id}"), &sec_tok)
            .json(&json!({"bylaws": custom})),
        200,
    )
    .await;
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let kept = env
        .send(
            authed(
                &env,
                Method::GET,
                &format!("groups/{sec_id}?brief=true"),
                &sec_tok,
            ),
            200,
        )
        .await;
    assert_eq!(kept["group"]["goal"], custom);
}
