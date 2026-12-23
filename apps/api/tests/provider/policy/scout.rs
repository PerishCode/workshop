use super::*;

async fn spawn(env: &Env, gid: &str, token: &str, name: &str) -> String {
    let reply = env
        .send_raw(
            authed(env, Method::POST, &format!("groups/{gid}/agents"), token).json(&json!({
                "name": name,
                "template": "pi-light",
                "task_kind": "investigate",
                "tags": ["scout", "read-only"],
                "worktree": false
            })),
        )
        .await;
    assert_eq!(reply.0, 201, "{}", reply.1);
    let body: Value = serde_json::from_str(&reply.1).unwrap();
    text(&body, "/agent/id")
}

async fn assign(env: &Env, gid: &str, token: &str, aid: &str) {
    let reply = env
        .send_raw(
            authed(env, Method::POST, &format!("groups/{gid}/tasks"), token).json(&json!({
                "kind": "investigate",
                "assignee_agent_id": aid,
                "title": "scout",
                "summary": "read-only scout",
                "wake": true
            })),
        )
        .await;
    assert_eq!(reply.0, 201, "{}", reply.1);
}

async fn retire(env: &Env, gid: &str, token: &str, aid: &str) {
    let reply = env
        .send_raw(
            authed(
                env,
                Method::POST,
                &format!("groups/{gid}/agents/{aid}/retire"),
                token,
            )
            .json(&json!({})),
        )
        .await;
    assert_eq!(reply.0, 200, "{}", reply.1);
}

#[tokio::test]
async fn p78_scout_full_flow_and_boundaries() {
    let env = setup_env();
    let secretary = group(&env, "Scout Secretary").await;
    let secretary_id = text(&secretary, "/group/id");
    env.patch("settings/secretary", json!({"group_id": secretary_id}), 200)
        .await;
    env.post(
        "templates",
        json!({"name": "pi-test", "harness": "pi", "tier": "micro", "model": "deepseek-flash"}),
        201,
    )
    .await;
    let deputy = env
        .post(
            &format!("groups/{secretary_id}/agents"),
            json!({"name": "Scout Deputy", "tags": ["secretary:deputy"], "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let deputy_token = text(&deputy, "/lease_token");
    let deputy_id = text(&deputy, "/agent/id");
    let member = env
        .post(
            &format!("groups/{secretary_id}/agents"),
            json!({"name": "Scout Member", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let member_token = text(&member, "/lease_token");
    for (token, name) in [
        (&deputy_token, "deputy-scout"),
        (&member_token, "member-scout"),
    ] {
        let aid = spawn(&env, &secretary_id, token, name).await;
        assign(&env, &secretary_id, token, &aid).await;
        retire(&env, &secretary_id, token, &aid).await;
    }
    let regular = group(&env, "Scout Leader").await;
    let regular_id = text(&regular, "/group/id");
    let regular_token = text(&regular, "/lease_token");
    let aid = spawn(&env, &regular_id, &regular_token, "leader-scout").await;
    assign(&env, &regular_id, &regular_token, &aid).await;
    retire(&env, &regular_id, &regular_token, &aid).await;
    let ordinary = group(&env, "Scout Ordinary").await;
    let ordinary_id = text(&ordinary, "/group/id");
    let ordinary_worker = env
        .post(
            &format!("groups/{ordinary_id}/agents"),
            json!({"name": "Ordinary", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let ordinary_token = text(&ordinary_worker, "/lease_token");
    let denied = env
        .send_raw(
            authed(
                &env,
                Method::POST,
                &format!("groups/{ordinary_id}/agents"),
                &ordinary_token,
            )
            .json(&json!({"name": "nested", "template": "pi-light", "task_kind": "investigate", "tags": ["scout", "read-only"]})),
        )
        .await;
    assert_eq!(denied.0, 403, "{}", denied.1);
    let bad_worktree = env
        .send_raw(
            authed(
                &env,
                Method::POST,
                &format!("groups/{secretary_id}/agents"),
                &deputy_token,
            )
            .json(&json!({"name": "bad-worktree", "template": "pi-light", "task_kind": "investigate", "tags": ["scout", "read-only"], "worktree": true})),
        )
        .await;
    assert_eq!(bad_worktree.0, 403, "{}", bad_worktree.1);
    let bad_tags = env
        .send_raw(
            authed(
                &env,
                Method::POST,
                &format!("groups/{secretary_id}/agents"),
                &deputy_token,
            )
            .json(&json!({"name": "bad-tags", "template": "pi-light", "task_kind": "investigate", "tags": ["scout"]})),
        )
        .await;
    assert_eq!(bad_tags.0, 403, "{}", bad_tags.1);
    let denied_retire = env
        .send_raw(
            authed(
                &env,
                Method::POST,
                &format!("groups/{secretary_id}/agents/{deputy_id}/retire"),
                &member_token,
            )
            .json(&json!({})),
        )
        .await;
    assert_eq!(denied_retire.0, 403, "{}", denied_retire.1);
    let stopped = env
        .send_raw(
            authed(
                &env,
                Method::POST,
                &format!("groups/{secretary_id}/agents/{deputy_id}/stop"),
                &member_token,
            )
            .json(&json!({"retire": true})),
        )
        .await;
    assert_eq!(stopped.0, 403, "{}", stopped.1);
}

#[tokio::test]
async fn p78b_neon_sync_guard_and_task_kind_routing() {
    let env = setup_env();
    let created = env
        .post(
            "templates",
            json!({
                "name": "agy-neon-standard",
                "harness": "antigravity",
                "tier": "standard",
                "model": "gemini-4-neon-high",
                "effort": "high",
                "description": "Standard Antigravity Neon preset for seats."
            }),
            201,
        )
        .await;
    let neon_id = text(&created, "/template/id");
    {
        let db = Store::open(env.state.join("workshop.db")).unwrap();
        let synced = db.find_template("agy-neon-standard").unwrap().unwrap();
        assert_eq!(synced.id.to_string(), neon_id);
        assert_eq!(synced.tier, Tier::Heavy);
        assert_eq!(synced.model, "gemini-4-neon-high");
        assert!(synced.description.contains("Secretary Deputies"));
        let std = db.find_template("agy-standard").unwrap().unwrap();
        assert_eq!(std.tier, Tier::Standard);
        assert_eq!(std.model, "gemini-helium-high");
    }

    let pi = env
        .post(
            "templates",
            json!({"name": "pi-test", "harness": "pi", "tier": "micro", "model": "deepseek-flash"}),
            201,
        )
        .await;
    let pi_id = text(&pi, "/template/id");

    let auto_group = env
        .post("groups", json!({"title": "NeonLeader"}), 201)
        .await;
    let gid = text(&auto_group, "/group/id");
    let leader_id = text(&auto_group, "/leader/id");
    assert_eq!(auto_group["leader"]["model"], "gemini-4-neon-high");
    assert_eq!(auto_group["leader"]["template_id"], neon_id);

    for body in [
        json!({"name": "LeafByName", "template": "agy-neon-standard"}),
        json!({"name": "LeafById", "template_id": neon_id}),
        json!({"name": "LeafByUuid", "template": neon_id}),
    ] {
        let (code, raw) = env.post_raw(&format!("groups/{gid}/agents"), body).await;
        assert_eq!(code, 400, "{raw}");
        assert!(raw.contains("agy-standard"), "{raw}");
        assert!(raw.contains("codex-standard"), "{raw}");
    }

    let deputy = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "Deputy", "template": "agy-neon-standard", "tags": ["secretary:deputy"]}),
            201,
        )
        .await;
    let deputy_id = text(&deputy, "/agent/id");
    assert_eq!(deputy["agent"]["model"], "gemini-4-neon-high");

    for aid in [leader_id, deputy_id] {
        let rebound = env
            .post(
                &format!("groups/{gid}/agents/{aid}/rebind"),
                json!({"template": "agy-neon-standard"}),
                200,
            )
            .await;
        assert_eq!(rebound["agent"]["model"], "gemini-4-neon-high");
    }

    for (name, kind) in [("ReadInv", "investigate"), ("ReadVer", "verify")] {
        let mut request = json!({"name": name, "template": "pi-test", "task_kind": kind});
        if kind == "verify" {
            request["tier_reason"] = json!("single command poll");
        }
        let spawned = env
            .post(&format!("groups/{gid}/agents"), request, 201)
            .await;
        assert_eq!(spawned["agent"]["template_id"], pi_id);
        assert_eq!(spawned["agent"]["harness"], "pi");
    }

    let (std_agy, std_codex) = {
        let db = Store::open(env.state.join("workshop.db")).unwrap();
        (
            db.find_template("agy-standard")
                .unwrap()
                .unwrap()
                .id
                .to_string(),
            db.find_template("codex-standard")
                .unwrap()
                .unwrap()
                .id
                .to_string(),
        )
    };
    for (name, kind) in [("CodeImp", "implement"), ("CodeRep", "repair")] {
        let spawned = env
            .post(
                &format!("groups/{gid}/agents"),
                json!({"name": name, "template": "agy-standard", "task_kind": kind, "tier_reason": "multi module implementation"}),
                201,
            )
            .await;
        let tid = text(&spawned, "/agent/template_id");
        assert!(
            tid == std_agy || tid == std_codex,
            "unexpected template {tid}"
        );
        assert_ne!(spawned["agent"]["model"], "gemini-4-neon-high");
    }
}

fn seed_usage_turn(env: &Env, gid: &str, aid: &str, lid: &str, usage: TokenUsage) {
    let now = OffsetDateTime::now_utc();
    let db = Store::open(env.state.join("workshop.db")).unwrap();
    db.create_turn(&Turn {
        id: TurnId::new(),
        group_id: gid.parse().unwrap(),
        agent_id: aid.parse().unwrap(),
        lease_id: lid.parse().unwrap(),
        template_id: None,
        harness: HarnessKind::Codex,
        model: "gpt-5".into(),
        state: TurnState::Completed,
        origin: TurnOrigin::Human,
        source_label: None,
        source_ref: None,
        trigger_task_id: None,
        prompt: "work".into(),
        steers: Vec::new(),
        output: String::new(),
        tools: Vec::new(),
        tool_outputs: Vec::new(),
        tool_count: 0,
        stdout_bytes: 0,
        usage,
        started_at: now,
        ended_at: Some(now),
        ops_summary: None,
        error: None,
    })
    .unwrap();
}

async fn make_task(env: &Env, gid: &str, tok: &str, aid: &str, title: &str) -> String {
    let reply = env
        .send_raw(
            authed(env, Method::POST, &format!("groups/{gid}/tasks"), tok).json(&json!({
                "kind": "implement",
                "assignee_agent_id": aid,
                "title": title,
                "summary": title,
                "wake": false
            })),
        )
        .await;
    assert_eq!(reply.0, 201, "{}", reply.1);
    let body: Value = serde_json::from_str(&reply.1).unwrap();
    text(&body, "/task/id")
}

async fn submit_task(env: &Env, gid: &str, tok: &str, tid: &str, wake: bool) -> Value {
    env.send(
        authed(
            env,
            Method::POST,
            &format!("groups/{gid}/tasks/{tid}/transition"),
            tok,
        )
        .json(&json!({"action": "submit", "wake": wake, "verdict": "done"})),
        200,
    )
    .await
}

#[tokio::test]
async fn p79_pricing_card_and_no_submit_context_fatigue() {
    let env = setup_env();
    let grp = group(&env, "P79").await;
    let gid = text(&grp, "/group/id");
    let leader_id = text(&grp, "/leader/id");
    let leader_lease = text(&grp, "/lease/id");
    let leader_tok = text(&grp, "/lease_token");

    let prompt = env
        .send(
            authed(
                &env,
                Method::GET,
                &format!("groups/{gid}/prompt?role=leader"),
                &leader_tok,
            ),
            200,
        )
        .await;
    let leader_prompt = text(&prompt, "/prompt");
    for needle in [
        "codex-light",
        "agy-light",
        "agy-standard",
        "codex-standard",
        "gpt-6.3-astra",
        "--from-material",
        "~70%",
    ] {
        assert!(leader_prompt.contains(needle), "missing {needle}");
    }

    let worker = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "Leaf", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let worker_id = text(&worker, "/agent/id");
    let worker_lease = text(&worker, "/lease/id");
    let worker_tok = text(&worker, "/lease_token");

    let resident = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "Patrol", "harness": "pi", "model": "gpt-5", "tags": ["scout", "read-only"]}),
            201,
        )
        .await;
    let resident_id = text(&resident, "/agent/id");
    let resident_lease = text(&resident, "/lease/id");
    let resident_tok = text(&resident, "/lease_token");

    let deputy = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "Dep", "tags": ["secretary:deputy"], "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let deputy_id = text(&deputy, "/agent/id");
    let deputy_lease = text(&deputy, "/lease/id");
    let deputy_tok = text(&deputy, "/lease_token");

    for (aid, lid, tok, label, used) in [
        (&worker_id, &worker_lease, &worker_tok, "leaf-low", 40_000),
        (
            &worker_id,
            &worker_lease,
            &worker_tok,
            "leaf-heavy",
            120_000,
        ),
        (
            &worker_id,
            &worker_lease,
            &worker_tok,
            "leaf-very-heavy",
            190_000,
        ),
        (
            &resident_id,
            &resident_lease,
            &resident_tok,
            "resident",
            190_000,
        ),
        (&leader_id, &leader_lease, &leader_tok, "leader", 190_000),
        (&deputy_id, &deputy_lease, &deputy_tok, "deputy", 190_000),
    ] {
        seed_usage_turn(
            &env,
            &gid,
            aid,
            lid,
            TokenUsage {
                input: 900_000,
                context_used: used,
                context_limit: 200_000,
                ..Default::default()
            },
        );
        let tid = make_task(&env, &gid, &leader_tok, aid, label).await;
        let res = submit_task(&env, &gid, tok, &tid, label == "leaf-heavy").await;
        let guide = text(&res, "/guidance");
        assert!(guide.contains("codex-light") && guide.contains("agy-light"));
        assert!(guide.contains("--from-material") && guide.contains("~70%"));
        let lower = guide.to_ascii_lowercase();
        for forbidden in ["context is getting heavy", "55%", "retire", "fatigue"] {
            assert!(!lower.contains(forbidden), "{label} leaked {forbidden}");
        }
        assert!(res.get("handoff_hint").is_none(), "{label} got hint");
    }

    let posts = env
        .send(
            authed(&env, Method::GET, &format!("groups/{gid}"), &leader_tok),
            200,
        )
        .await;
    let submitted_body = posts["posts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["system_event"] == "task_submitted")
        .and_then(|p| p["body"].as_str())
        .unwrap();
    assert!(submitted_body.contains("codex-light"));
    assert!(submitted_body.contains("--from-material"));
    assert!(!submitted_body.to_ascii_lowercase().contains("retire"));
}
