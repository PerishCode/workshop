use super::*;

#[tokio::test]
async fn p67_identity_org_reserved_names_and_compat() {
    let env = setup_env();
    let cfg = json!({"harness": "codex", "model": "gpt-5.4"});
    let mut gbody = cfg.clone();
    gbody["title"] = json!("IdentityOps");
    let gid = text(&env.post("groups", gbody, 201).await, "/group/id");
    let mut wbody = cfg.clone();
    wbody["name"] = json!("Scout");
    let worker = env.post(&format!("groups/{gid}/agents"), wbody, 201).await;
    let (wid, wtok) = (text(&worker, "/agent/id"), text(&worker, "/lease_token"));
    let names = [
        "hanyuanxi",
        "hanyuanxi#human",
        "Operator",
        "human",
        "system",
        "ALL",
    ];
    for bad in names {
        let mut body = cfg.clone();
        body["name"] = json!(bad);
        env.post(&format!("groups/{gid}/agents"), body, 400).await;
        let url = format!("{}/groups/{gid}/agents/{wid}", env.api);
        assert_eq!(
            env.send_raw(env.client.patch(url).json(&json!({"name": bad})))
                .await
                .0,
            400
        );
    }
    let op_id = env
        .send(env.client.get(format!("{}/identity", env.api)), 200)
        .await;
    assert_eq!(op_id["kind"], "human");
    assert_eq!(op_id["tag"], "hanyuanxi#human");
    assert_eq!(op_id["display"], "hanyuanxi");
    let aid = env
        .send(authed(&env, Method::GET, "identity", &wtok), 200)
        .await;
    assert_eq!(aid["kind"], "agent");
    assert_eq!(aid["tag"], "Scout#agent");
    assert_eq!(aid["role"], "worker");
    assert_eq!(aid["group_title"], "IdentityOps");
    let org = env.send(authed(&env, Method::GET, "org", &wtok), 200).await;
    assert_eq!(org["principal"]["tag"], "hanyuanxi#human");
    assert!(!org.to_string().contains("token_hash") && !org.to_string().contains(&wtok));
    let groups = org["groups"].as_array().unwrap();
    assert!(
        groups
            .iter()
            .any(|g| g["id"] == gid && g["agents"].as_array().unwrap().len() == 2)
    );
    let post = env
        .post(
            &format!("groups/{gid}/posts"),
            json!({"author_label": "Operator", "body": "ok"}),
            201,
        )
        .await;
    assert_eq!(post["post"]["author_label"], "hanyuanxi");
    let req = authed(&env, Method::POST, "interactions", &wtok).json(&json!({
        "title": "Approve", "target": "operator", "route": "direct",
        "schema": {"type": "object", "properties": {"ok": {"type": "boolean"}}}
    }));
    assert_eq!(
        env.send(req, 201).await["interaction"]["target"],
        "hanyuanxi#human"
    );
    let url = format!("{}/interactions?target=operator", env.api);
    assert_eq!(
        env.send(env.client.get(url), 200).await["interactions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn p72_model_policy_and_fork_sanitization() {
    let env = setup_env();
    let regular = group(&env, "Regular").await;
    let regular_id = text(&regular, "/group/id");
    let regular_tok = text(&regular, "/lease_token");
    let worker = env
        .post(
            &format!("groups/{regular_id}/agents"),
            json!({"name": "Worker", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let worker_id = text(&worker, "/agent/id");
    let blocked_rebind = env
        .send_raw(
            authed(
                &env,
                Method::POST,
                &format!("groups/{regular_id}/agents/{worker_id}/rebind"),
                &regular_tok,
            )
            .json(&json!({"model": "carbon-high"})),
        )
        .await;
    assert_eq!(blocked_rebind.0, 400, "{}", blocked_rebind.1);
    let blocked_spawn = env
        .post_raw(
            &format!("groups/{regular_id}/agents"),
            json!({"name": "Carbon", "harness": "codex", "model": "carbon-high"}),
        )
        .await;
    assert_eq!(blocked_spawn.0, 400, "{}", blocked_spawn.1);
    let blocked_group = env
        .post_raw(
            "groups",
            json!({"title": "Carbon Group", "harness": "codex", "model": "carbon-high"}),
        )
        .await;
    assert_eq!(blocked_group.0, 400, "{}", blocked_group.1);
    let normal = env
        .send_raw(
            authed(
                &env,
                Method::POST,
                &format!("groups/{regular_id}/agents/{worker_id}/rebind"),
                &regular_tok,
            )
            .json(&json!({"model": "gpt-5.4"})),
        )
        .await;
    assert_eq!(normal.0, 200, "{}", normal.1);

    let frontier = env
        .post(
            "groups",
            json!({"title": "Frontier", "labels": ["research:frontier"], "harness": "codex", "model": "carbon-high"}),
            201,
        )
        .await;
    let frontier_id = text(&frontier, "/group/id");
    env.post(
        &format!("groups/{frontier_id}/agents"),
        json!({"name": "Researcher", "harness": "codex", "model": "carbon-high"}),
        201,
    )
    .await;

    let secretary = group(&env, "Secretary").await;
    let secretary_id = text(&secretary, "/group/id");
    let secretary_leader = text(&secretary, "/leader/id");
    env.patch("settings/secretary", json!({"group_id": secretary_id}), 200)
        .await;
    let rebind_url = format!(
        "{}/groups/{secretary_id}/agents/{secretary_leader}/rebind",
        env.api
    );
    let carbon = env
        .send_raw(
            env.client
                .post(rebind_url)
                .json(&json!({"model": "carbon-high"})),
        )
        .await;
    assert_eq!(carbon.0, 200, "{}", carbon.1);
    let fork = env
        .post(
            "groups",
            json!({"title": "Secretary Fork", "fork_from_agent_id": secretary_leader}),
            201,
        )
        .await;
    assert!(
        !fork["leader"]["model"]
            .as_str()
            .unwrap()
            .to_ascii_lowercase()
            .contains("carbon-high")
    );

    let codex_fork = env
        .post(
            "groups",
            json!({"title": "Codex Fork", "fork_from_agent_id": regular["leader"]["id"]}),
            201,
        )
        .await;
    assert_eq!(codex_fork["leader"]["harness"], "codex");
}

#[tokio::test]
async fn p72_regular_leader_rebind_still_authorized() {
    let env = setup_env();
    let created = group(&env, "Rebind").await;
    let gid = text(&created, "/group/id");
    let token = text(&created, "/lease_token");
    let worker = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "Worker", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let aid = text(&worker, "/agent/id");
    let result = env
        .send_raw(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/agents/{aid}/rebind"),
                &token,
            )
            .json(&json!({"model": "gpt-5.4"})),
        )
        .await;
    assert_eq!(result.0, 200, "{}", result.1);
}

#[tokio::test]
async fn p72_contiguous_cursor_does_not_jump_gaps() {
    let env = setup_env();
    let created = group(&env, "CursorGap").await;
    let gid = text(&created, "/group/id");
    env.post(
        &format!("groups/{gid}/posts"),
        json!({"body": "before"}),
        201,
    )
    .await;
    let worker = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "Cursor", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let aid: AgentId = text(&worker, "/agent/id").parse().unwrap();
    let token = text(&worker, "/lease_token");
    env.post(&format!("groups/{gid}/posts"), json!({"body": "gap"}), 201)
        .await;
    env.send(
        authed(&env, Method::POST, &format!("groups/{gid}/posts"), &token)
            .json(&json!({"body": "agent post"})),
        201,
    )
    .await;
    let db = Store::open(env.state.join("workshop.db")).unwrap();
    assert_eq!(db.get_cursor(aid).unwrap().unwrap().last_seq, 1);

    let clean = group(&env, "CursorClean").await;
    let clean_id = text(&clean, "/group/id");
    let clean_worker = env
        .post(
            &format!("groups/{clean_id}/agents"),
            json!({"name": "CursorClean", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let clean_id_agent: AgentId = text(&clean_worker, "/agent/id").parse().unwrap();
    let clean_token = text(&clean_worker, "/lease_token");
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{clean_id}/posts"),
            &clean_token,
        )
        .json(&json!({"body": "clean post"})),
        201,
    )
    .await;
    let db = Store::open(env.state.join("workshop.db")).unwrap();
    assert_eq!(db.get_cursor(clean_id_agent).unwrap().unwrap().last_seq, 1);
}

#[tokio::test]
async fn p79_scout_fanout_auth_validation_and_spawn() {
    let env = setup_env();
    env.post(
        "templates",
        json!({"name":"pi-test","harness":"pi","tier":"micro","model":"deepseek-flash"}),
        201,
    )
    .await;
    let leader = group(&env, "Fanout Leader").await;
    let gid = text(&leader, "/group/id");
    let token = text(&leader, "/lease_token");
    let invalid = env
        .send_raw(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/scouts/fanout"),
                &token,
            )
            .json(&json!({"targets":["one"]})),
        )
        .await;
    assert_eq!(invalid.0, 400, "{}", invalid.1);
    let created = env
        .send_raw(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/scouts/fanout"),
                &token,
            )
            .json(&json!({"targets":["one","two"]})),
        )
        .await;
    assert_eq!(created.0, 201, "{}", created.1);
    let body: Value = serde_json::from_str(&created.1).unwrap();
    assert_eq!(body["scouts"].as_array().unwrap().len(), 2);
    let worker = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name":"Leaf","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let leaf_token = text(&worker, "/lease_token");
    let denied = env
        .send_raw(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/scouts/fanout"),
                &leaf_token,
            )
            .json(&json!({"targets":["one","two"]})),
        )
        .await;
    assert_eq!(denied.0, 403, "{}", denied.1);
}

#[tokio::test]
async fn p72_secretary_deputy_rebind_scope() {
    let env = setup_env();
    let secretary = group(&env, "Deputy Secretary").await;
    let secretary_id = text(&secretary, "/group/id");
    let secretary_leader = text(&secretary, "/leader/id");
    env.patch("settings/secretary", json!({"group_id": secretary_id}), 200)
        .await;
    let deputy = env
        .post(
            &format!("groups/{secretary_id}/agents"),
            json!({"name": "Deputy", "tags": ["secretary:deputy"], "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let deputy_tok = text(&deputy, "/lease_token");
    let sibling = env
        .post(
            &format!("groups/{secretary_id}/agents"),
            json!({"name": "Sibling", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let sibling_id = text(&sibling, "/agent/id");
    let l1 = group(&env, "Deputy L1").await;
    let l1_id = text(&l1, "/group/id");
    let worker = env
        .post(
            &format!("groups/{l1_id}/agents"),
            json!({"name": "L1Worker", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let worker_id = text(&worker, "/agent/id");
    for (gid, aid) in [(l1_id, worker_id), (secretary_id.clone(), sibling_id)] {
        let path = format!("groups/{gid}/agents/{aid}/rebind");
        let reply = env
            .send_raw(
                authed(&env, Method::POST, &path, &deputy_tok).json(&json!({"model": "gpt-5.4"})),
            )
            .await;
        assert_eq!(reply.0, 200, "{}", reply.1);
    }
    let forbidden = env
        .send_raw(
            authed(
                &env,
                Method::POST,
                &format!("groups/{secretary_id}/agents/{secretary_leader}/rebind"),
                &deputy_tok,
            )
            .json(&json!({"model": "gpt-5.4"})),
        )
        .await;
    assert_eq!(forbidden.0, 403, "{}", forbidden.1);
}

#[tokio::test]
async fn p74_group_prompt_roles_and_dedup() {
    let env = setup_env();
    let secretary = group(&env, "Prompt Secretary").await;
    let sec_id = text(&secretary, "/group/id");
    let sec_tok = text(&secretary, "/lease_token");
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let l1 = group(&env, "Prompt L1").await;
    let l1_id = text(&l1, "/group/id");
    let l1_tok = text(&l1, "/lease_token");

    let sec_prompt = env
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
    let chief = sec_prompt["prompts"]["leader"].as_str().unwrap();
    let deputy = sec_prompt["prompts"]["deputy"].as_str().unwrap();
    let sec_worker = sec_prompt["prompts"]["worker"].as_str().unwrap();
    let (chief_head, chief_bylaws) = chief.split_once("\n\n[Group Bylaws").unwrap();
    let (deputy_head, deputy_bylaws) = deputy.split_once("\n\n[Group Bylaws").unwrap();
    let (sec_worker_head, sec_worker_bylaws) = sec_worker.split_once("\n\n[Group Bylaws").unwrap();
    assert!(chief_head.contains("role: Secretary Chief"));
    assert_eq!(chief_head.matches("<= 5 tool calls").count(), 1);
    assert!(!chief.contains("[Secretary Boundary]"));
    assert!(deputy_head.contains("role: Secretary Deputy"));
    assert!(!deputy_head.contains("role: Worker"));
    assert!(!deputy_head.contains("workshop task submit"));
    assert_eq!(deputy_head.matches("<= 5 tool calls").count(), 1);
    assert_eq!(
        deputy_head.matches("workshop secretary dispatch").count(),
        1
    );
    assert!(!deputy.contains("[Secretary Boundary]"));
    assert!(sec_worker_head.contains("role: Leaf Worker"));
    assert!(sec_worker_head.contains("workshop task submit"));
    assert!(!sec_worker_head.contains("workshop secretary dispatch"));
    for bylaws in [chief_bylaws, deputy_bylaws, sec_worker_bylaws] {
        assert!(bylaws.contains("Efficiency / Quota Deputy"));
        assert!(!bylaws.contains("(No group bylaws configured.)"));
    }
    let deputy_only = env
        .send(
            authed(
                &env,
                Method::GET,
                &format!("groups/{sec_id}/prompt?role=deputy"),
                &sec_tok,
            ),
            200,
        )
        .await;
    assert_eq!(deputy_only["role"], "deputy");
    assert!(
        deputy_only["prompt"]
            .as_str()
            .unwrap()
            .contains("role: Secretary Deputy")
    );

    let l1_prompt = env
        .send(
            authed(
                &env,
                Method::GET,
                &format!("groups/{l1_id}/prompt"),
                &l1_tok,
            ),
            200,
        )
        .await;
    let leader = l1_prompt["prompts"]["leader"].as_str().unwrap();
    let worker = l1_prompt["prompts"]["worker"].as_str().unwrap();
    assert!(l1_prompt["prompts"].get("deputy").is_none());
    assert!(leader.contains("role: Group Leader"));
    assert!(leader.contains("workshop task verify --settle"));
    assert!(!leader.contains("role: Secretary Chief"));
    assert!(!leader.contains("<= 5 tool calls"));
    assert!(!leader.contains("[Secretary Boundary]"));
    assert!(worker.contains("role: Leaf Worker"));
    assert!(worker.contains("workshop task submit"));
    assert!(!worker.contains("workshop secretary dispatch"));
    assert!(!worker.contains("[Secretary Boundary]"));
    let (bad_status, _) = env
        .send_raw(authed(
            &env,
            Method::GET,
            &format!("groups/{l1_id}/prompt?role=deputy"),
            &l1_tok,
        ))
        .await;
    assert_eq!(bad_status, 400);
}
