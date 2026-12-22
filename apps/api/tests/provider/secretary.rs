use super::*;

fn authed(env: &Env, method: reqwest::Method, path: &str, token: &str) -> RequestBuilder {
    env.client
        .request(method, format!("{}/{path}", env.api))
        .bearer_auth(token)
}

#[tokio::test]
async fn secretary_config_authority_dispatch_wakes_radar_and_retire() {
    let env = setup_env();
    let sec = env
        .post(
            "groups",
            json!({"title":"Chief Desk","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let sec_id = sec["group"]["id"].as_str().unwrap().to_string();
    let sec_tok = sec["lease_token"].as_str().unwrap().to_string();

    let cfg = env
        .patch(
            "settings/secretary",
            json!({"group_id": sec_id, "alert_on_decide": true}),
            200,
        )
        .await;
    assert_eq!(cfg["secretary"]["group_id"], sec_id);

    let l1 = env
        .send(
            authed(&env, reqwest::Method::POST, "groups", &sec_tok).json(&json!({
                "title": "Platform L1",
                "harness": "codex",
                "model": "gpt-5"
            })),
            201,
        )
        .await;
    let l1_id = l1["group"]["id"].as_str().unwrap().to_string();
    let l1_leader_id = l1["leader"]["id"].as_str().unwrap().to_string();
    let l1_tok = l1["lease_token"].as_str().unwrap().to_string();
    assert!(l1["group"]["parent_group_id"].is_null());

    let (non_sec_radar, _) = env
        .send_raw(authed(
            &env,
            reqwest::Method::GET,
            "secretary/radar",
            &l1_tok,
        ))
        .await;
    assert_eq!(non_sec_radar, 403);

    let l2 = env
        .send(
            authed(&env, reqwest::Method::POST, "groups", &l1_tok).json(&json!({
                "title": "Platform L2",
                "harness": "codex",
                "model": "gpt-5"
            })),
            201,
        )
        .await;
    let l2_id = l2["group"]["id"].as_str().unwrap().to_string();
    assert_eq!(l2["group"]["parent_group_id"], l1_id);

    let (sec_read_l2, _) = env
        .send_raw(authed(
            &env,
            reqwest::Method::GET,
            &format!("groups/{l2_id}"),
            &sec_tok,
        ))
        .await;
    assert_eq!(sec_read_l2, 403);

    let (sec_retire_l1, _) = env
        .send_raw(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{l1_id}/retire"),
                &sec_tok,
            )
            .json(&json!({})),
        )
        .await;
    assert_eq!(sec_retire_l1, 409);

    let posted = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{l1_id}/posts"),
                &sec_tok,
            )
            .json(&json!({"body": "Sync from desk", "mentions": [], "wake": false})),
            201,
        )
        .await;
    assert_eq!(posted["post"]["author_label"], "Secretary · Chief Desk");

    env.send(
        authed(
            &env,
            reqwest::Method::POST,
            &format!("groups/{l1_id}/agents/{l1_leader_id}/prompt"),
            &sec_tok,
        )
        .json(&json!({"text": "Quick check", "steer": true})),
        200,
    )
    .await;

    let future = "2099-01-01T00:00:00Z";
    let queued = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                "secretary/dispatches",
                &sec_tok,
            )
            .json(&json!({
                "target_group_id": l1_id,
                "summary": "Deferred ask",
                "body": "Ship after freeze",
                "trigger": "scheduled",
                "deliver_after": future,
                "auto_deliver": true,
                "wake_target": false
            })),
            201,
        )
        .await;
    let did = queued["dispatch"]["id"].as_str().unwrap().to_string();
    assert_eq!(queued["dispatch"]["status"], "queued");

    let listed = env
        .send(
            authed(
                &env,
                reqwest::Method::GET,
                "secretary/dispatches?status=queued",
                &sec_tok,
            ),
            200,
        )
        .await;
    assert_eq!(listed["dispatches"].as_array().unwrap().len(), 1);

    let delivered = env
        .send(
            authed(
                &env,
                reqwest::Method::PATCH,
                &format!("secretary/dispatches/{did}"),
                &sec_tok,
            )
            .json(&json!({"deliver_after": null, "action": "deliver"})),
            200,
        )
        .await;
    assert_eq!(delivered["dispatch"]["status"], "delivered");
    assert!(delivered["dispatch"]["deliver_after"].is_null());

    let alarm = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                &format!("groups/{sec_id}/wakes"),
                &sec_tok,
            )
            .json(&json!({"delay_secs": 300, "note": "Check L1 status"})),
            201,
        )
        .await;
    let wid = alarm["alarm"]["id"].as_str().unwrap().to_string();
    assert_eq!(alarm["alarm"]["status"], "pending");

    env.send(
        authed(
            &env,
            reqwest::Method::POST,
            &format!("groups/{l1_id}/posts"),
            &l1_tok,
        )
        .json(&json!({"body": "Need @operator call", "mentions": ["operator"], "wake": false})),
        201,
    )
    .await;

    let radar = env
        .send(
            authed(&env, reqwest::Method::GET, "secretary/radar", &sec_tok),
            200,
        )
        .await;
    assert_eq!(radar["secretary_group_id"], sec_id);
    assert_eq!(radar["groups"].as_array().unwrap().len(), 1);
    assert!(radar["groups"][0]["active_agents"].is_number());
    assert!(radar["groups"][0]["last_activity_at"].as_str().is_some());
    assert!(
        radar["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["kind"] == "operator_mention" && d["created_at"].is_string())
    );
    assert_eq!(radar["alarms"].as_array().unwrap().len(), 1);

    env.post(&format!("groups/{sec_id}/retire"), json!({}), 200)
        .await;
    let cleared = env
        .send(
            env.client.get(format!("{}/settings/secretary", env.api)),
            200,
        )
        .await;
    assert!(cleared["secretary"]["group_id"].is_null());
    let wakes = env
        .send(
            env.client.get(format!("{}/groups/{sec_id}/wakes", env.api)),
            200,
        )
        .await;
    assert_eq!(wakes["alarms"][0]["id"], wid);
    assert_eq!(wakes["alarms"][0]["status"], "cancelled");
}

async fn status(
    env: &Env,
    method: reqwest::Method,
    path: &str,
    tok: &str,
    body: Option<Value>,
) -> u16 {
    let mut req = authed(env, method, path, tok);
    if let Some(body) = body {
        req = req.json(&body);
    }
    env.send_raw(req).await.0
}

#[tokio::test]
async fn secretary_worker_reads_but_cannot_write() {
    let env = setup_env();
    let sec = env
        .post(
            "groups",
            json!({"title":"Desk","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let sec_id = sec["group"]["id"].as_str().unwrap().to_string();
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let worker = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({"name":"Aide","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let wtok = worker["lease_token"].as_str().unwrap().to_string();
    let l1 = env
        .post(
            "groups",
            json!({"title":"Platform","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let l1_id = l1["group"]["id"].as_str().unwrap().to_string();
    let l1_leader = l1["leader"]["id"].as_str().unwrap().to_string();
    let l1_tok = l1["lease_token"].as_str().unwrap().to_string();
    let l2 = env
        .send(
            authed(&env, reqwest::Method::POST, "groups", &l1_tok)
                .json(&json!({"title":"Child","harness":"codex","model":"gpt-5"})),
            201,
        )
        .await;
    let l2_id = l2["group"]["id"].as_str().unwrap().to_string();
    let other = env
        .post(
            &format!("groups/{l1_id}/agents"),
            json!({"name":"Helper","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let other_tok = other["lease_token"].as_str().unwrap().to_string();
    env.post(
        &format!("groups/{l1_id}/materials"),
        json!({"name":"notes","kind":"note","content":"SECRET-CONTENT"}),
        201,
    )
    .await;
    let long = format!("line one\n\n  line   two {}", "x".repeat(400));
    env.post(
        &format!("groups/{l1_id}/posts"),
        json!({"body": long, "mentions": [], "wake": false}),
        201,
    )
    .await;
    let signal = env
        .post(
            "signals",
            json!({"kind":"gap","title":"Gap","detail":"d"}),
            201,
        )
        .await;
    let sid = signal["signal"]["id"].as_str().unwrap().to_string();

    let get = reqwest::Method::GET;
    let radar = env
        .send(
            authed(
                &env,
                get.clone(),
                "secretary/radar?include_quota=true",
                &wtok,
            ),
            200,
        )
        .await;
    assert_eq!(radar["open_signals"], 1);
    assert!(radar["quota"].is_object());
    let plain = env
        .send(authed(&env, get.clone(), "secretary/radar", &wtok), 200)
        .await;
    assert!(plain.get("quota").is_none());
    for path in [
        "secretary/dispatches".to_string(),
        "signals".to_string(),
        "dashboard".to_string(),
        format!("dashboard?group_id={l1_id}"),
        format!("groups/{l1_id}"),
        format!("groups/{l1_id}/posts"),
        format!("groups/{l1_id}/turns"),
        format!("groups/{l1_id}/tasks"),
        format!("groups/{l1_id}/materials"),
        format!("groups/{l1_id}/project"),
        format!("groups/{l1_id}/items"),
        format!("groups/{l1_id}/checkouts"),
        format!("groups/{l1_id}/agents"),
        format!("groups/{l1_id}/wakes"),
    ] {
        assert_eq!(
            status(&env, get.clone(), &path, &wtok, None).await,
            200,
            "{path}"
        );
    }
    let groups = env
        .send(authed(&env, get.clone(), "groups", &wtok), 200)
        .await;
    let ids: Vec<&str> = groups["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&l1_id.as_str()));
    assert!(!ids.contains(&l2_id.as_str()));

    let brief = env
        .send(
            authed(
                &env,
                get.clone(),
                &format!("groups/{l1_id}?brief=true"),
                &wtok,
            ),
            200,
        )
        .await;
    assert_eq!(brief["brief"], true);
    assert_eq!(brief["group"]["id"], l1_id);
    assert_eq!(brief["children"][0]["id"], l2_id);
    assert_eq!(brief["counts"]["materials"], 1);
    assert_eq!(brief["counts"]["total_agents"], 2);
    assert!(brief.get("materials").is_none());
    assert!(brief.get("leases").is_none());
    assert!(brief.get("cursors").is_none());
    let text = brief.to_string();
    assert!(!text.contains("SECRET-CONTENT"));
    let post = brief["posts"].as_array().unwrap().last().unwrap();
    let body = post["body"].as_str().unwrap();
    assert!(body.starts_with("line one line two x"));
    assert!(body.ends_with('…'));
    assert!(body.chars().count() <= 200);
    assert!(!body.contains('\n'));
    for turn in brief["turns"].as_array().unwrap() {
        assert!(turn.get("output").is_none() && turn.get("tools").is_none());
        assert!(turn["output_chars"].is_number() && turn["tool_count"].is_number());
    }
    let full = env
        .send(
            authed(&env, get.clone(), &format!("groups/{l1_id}"), &wtok),
            200,
        )
        .await;
    assert!(full.get("leases").is_some() && full.get("brief").is_none());

    let dash = env
        .send(authed(&env, get.clone(), "dashboard", &other_tok), 200)
        .await;
    let own = env
        .send(authed(&env, get.clone(), "dashboard", &wtok), 200)
        .await;
    assert_ne!(dash["dashboard"], own["dashboard"]);

    let post = reqwest::Method::POST;
    let writes = [
        (
            post.clone(),
            "secretary/dispatches".to_string(),
            json!({"target_group_id":l1_id,"summary":"s","body":"b"}),
        ),
        (
            post.clone(),
            "groups".to_string(),
            json!({"title":"Root","harness":"codex","model":"gpt-5"}),
        ),
        (
            post.clone(),
            format!("groups/{l1_id}/posts"),
            json!({"body":"hi","mentions":[],"wake":false}),
        ),
        (
            post.clone(),
            format!("groups/{l1_id}/agents/{l1_leader}/prompt"),
            json!({"text":"hi"}),
        ),
        (
            post.clone(),
            format!("groups/{l1_id}/materials"),
            json!({"name":"n","kind":"note","content":"c"}),
        ),
        (
            post.clone(),
            format!("groups/{l1_id}/items"),
            json!({"title":"i"}),
        ),
        (
            reqwest::Method::PATCH,
            format!("signals/{sid}"),
            json!({"status":"dismissed"}),
        ),
    ];
    for (method, path, body) in writes {
        assert_eq!(
            status(&env, method, &path, &wtok, Some(body)).await,
            403,
            "{path}"
        );
    }
    for path in [format!("groups/{l2_id}"), format!("groups/{l2_id}/posts")] {
        assert_eq!(
            status(&env, get.clone(), &path, &wtok, None).await,
            403,
            "{path}"
        );
    }
    for path in [
        "secretary/radar".to_string(),
        "secretary/dispatches".to_string(),
        "signals".to_string(),
        format!("groups/{sec_id}"),
    ] {
        assert_eq!(
            status(&env, get.clone(), &path, &other_tok, None).await,
            403,
            "{path}"
        );
    }
}
