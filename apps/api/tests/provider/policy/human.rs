use super::*;
use time::Duration;

#[tokio::test]
async fn p71b_human_decision_hint_covers_prompt_and_steer_in_interact_and_snapshot() {
    let env = setup_env();
    let cfg = json!({"harness": "codex", "model": "gpt-5.4"});
    let mut sec_body = cfg.clone();
    sec_body["title"] = json!("SecretaryHub");
    let sec = env.post("groups", sec_body, 201).await;
    let sec_gid = text(&sec, "/group/id");
    let sec_tok = text(&sec, "/lease_token");
    env.patch("settings/secretary", json!({"group_id": sec_gid}), 200)
        .await;

    let mut child_body = cfg.clone();
    child_body["title"] = json!("DataInfra");
    let child = env.post("groups", child_body, 201).await;
    let child_gid: GroupId = text(&child, "/group/id").parse().unwrap();
    let leader_id: AgentId = text(&child, "/leader/id").parse().unwrap();
    let leader_lease: LeaseId = text(&child, "/lease/id").parse().unwrap();
    let leader_tok = text(&child, "/lease_token");

    let now = OffsetDateTime::now_utc();
    let dispatch_at = now - Duration::minutes(10);
    let prompt_at = now - Duration::minutes(4);
    let steer_at = now - Duration::minutes(1);

    {
        let db = Store::open(&env.state.join("workshop.db")).unwrap();
        db.create_dispatch(&Dispatch {
            id: DispatchId::new(),
            target_group_id: child_gid,
            summary: "Policy".into(),
            body: "Old policy".into(),
            source_ingress_id: None,
            material_ids: Vec::new(),
            trigger: DispatchTrigger::Immediate,
            deliver_after: None,
            auto_deliver: true,
            wake_target: true,
            status: DispatchStatus::Delivered,
            note: None,
            delivered_post_id: None,
            issuer_group_id: None,
            issuer_agent_id: None,
            completed_at: None,
            created_at: dispatch_at,
            updated_at: dispatch_at,
            delivered_at: Some(dispatch_at),
            preauthorized_reply: false,
            reply_agent_id: None,
            direct_readonly: false,
            readonly_template: None,
            direct_agent_id: None,
            direct_task_id: None,
        })
        .unwrap();
        db.create_turn(&Turn {
            id: TurnId::new(),
            group_id: child_gid,
            agent_id: leader_id,
            lease_id: leader_lease,
            template_id: None,
            harness: HarnessKind::Codex,
            model: "gpt-5.4".into(),
            state: TurnState::Completed,
            origin: TurnOrigin::Human,
            source_label: None,
            source_ref: None,
            trigger_task_id: None,
            prompt: "Approved direct migration window for today".into(),
            steers: Vec::new(),
            output: String::new(),
            tools: Vec::new(),
            tool_outputs: Vec::new(),
            tool_count: 0,
            stdout_bytes: 0,
            usage: TokenUsage::default(),
            started_at: prompt_at,
            ended_at: Some(prompt_at),
            ops_summary: None,
            error: None,
        })
        .unwrap();
    }

    let created = env
        .send(
            authed(&env, Method::POST, "interactions", &leader_tok).json(&json!({
                "title": "Proceed with migration",
                "route": "hierarchical",
                "schema": {"type": "object", "properties": {"ok": {"type": "boolean"}}}
            })),
            201,
        )
        .await;
    let iid = text(&created, "/interaction/id");

    let shown = env
        .send(
            authed(&env, Method::GET, &format!("interactions/{iid}"), &sec_tok),
            200,
        )
        .await;
    let ctx = &shown["source_group_context"];
    assert_eq!(ctx["group_title"], "DataInfra");
    assert_eq!(ctx["human_newer_than_dispatch"], true);
    assert_eq!(ctx["recent_human_2h"], true);
    assert!(ctx["last_human_at"].is_string());
    assert!(ctx["last_dispatch_at"].is_string());
    assert!(
        ctx["alert"]
            .as_str()
            .unwrap()
            .contains("latest_human_decision")
    );
    assert_eq!(ctx["latest_human_decision"]["surface"], "agentchat");
    assert_eq!(ctx["latest_human_decision"]["agent_name"], "Leader");
    assert_eq!(
        ctx["latest_human_decision"]["excerpt"],
        "Approved direct migration window for today"
    );

    let snap = env
        .send(
            authed(&env, Method::GET, "secretary/snapshot", &sec_tok),
            200,
        )
        .await;
    let row = snap["unread"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["group_id"] == child_gid.to_string())
        .unwrap();
    assert_eq!(row["human_newer_than_dispatch"], true);
    assert_eq!(row["latest_human_decision"]["surface"], "agentchat");
    assert_eq!(
        row["latest_human_decision"]["excerpt"],
        "Approved direct migration window for today"
    );

    {
        let db = Store::open(&env.state.join("workshop.db")).unwrap();
        let mut turn = db.list_turns(Some(child_gid)).unwrap().pop().unwrap();
        turn.steers.push(TurnSteer {
            id: TurnId::new().to_string(),
            origin: TurnOrigin::Human,
            source_label: None,
            source_ref: None,
            text: "Steer update: execute now with canary first".into(),
            sent_at: steer_at,
            output_offset: Some(0),
            tool_index: 0,
        });
        db.update_turn(&turn).unwrap();
    }

    let shown2 = env
        .send(
            authed(&env, Method::GET, &format!("interactions/{iid}"), &sec_tok),
            200,
        )
        .await;
    let ctx2 = &shown2["source_group_context"];
    assert_eq!(ctx2["human_newer_than_dispatch"], true);
    assert_eq!(ctx2["latest_human_decision"]["surface"], "agentchat");
    assert_eq!(
        ctx2["latest_human_decision"]["excerpt"],
        "Steer update: execute now with canary first"
    );

    let snap2 = env
        .send(
            authed(&env, Method::GET, "secretary/snapshot", &sec_tok),
            200,
        )
        .await;
    let row2 = snap2["unread"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["group_id"] == child_gid.to_string())
        .unwrap();
    assert_eq!(row2["human_newer_than_dispatch"], true);
    assert_eq!(
        row2["latest_human_decision"]["excerpt"],
        "Steer update: execute now with canary first"
    );
}

fn submitted_post(show: &Value, id: TaskId) -> &Value {
    let key = id.to_string();
    show["posts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| {
            p["system_event"] == "task_submitted" && p["body"].as_str().unwrap_or("").contains(&key)
        })
        .unwrap()
}

#[tokio::test]
async fn p73_task_submit_wakes_issuer_snapshot_budget_and_tree_routing() {
    let env = setup_env();
    let cfg = json!({"harness": "codex", "model": "gpt-5.4"});
    let mut sec_body = cfg.clone();
    sec_body["title"] = json!("SecretaryP73");
    let sec = env.post("groups", sec_body, 201).await;
    let sec_gid = text(&sec, "/group/id");
    let sec_leader_id = text(&sec, "/leader/id");
    let sec_tok = text(&sec, "/lease_token");
    env.patch("settings/secretary", json!({"group_id": sec_gid}), 200)
        .await;

    let deputy = env
        .post(
            &format!("groups/{sec_gid}/agents"),
            json!({"name": "Deputy", "tags": ["secretary:deputy"], "harness": "codex", "model": "gpt-5.4"}),
            201,
        )
        .await;
    let deputy_id = text(&deputy, "/agent/id");
    let deputy_lease: LeaseId = text(&deputy, "/lease/id").parse().unwrap();
    let worker = env
        .post(
            &format!("groups/{sec_gid}/agents"),
            json!({"name": "Scout", "harness": "codex", "model": "gpt-5.4"}),
            201,
        )
        .await;
    let worker_id = text(&worker, "/agent/id");
    let worker_tok = text(&worker, "/lease_token");

    let t1 = env
        .post(
            &format!("groups/{sec_gid}/tasks"),
            json!({"title": "Check logs", "summary": "audit", "kind": "investigate", "assignee_agent_id": worker_id}),
            201,
        )
        .await;
    let t1_id: TaskId = text(&t1, "/task/id").parse().unwrap();
    {
        let db = Store::open(&env.state.join("workshop.db")).unwrap();
        let mut task = db.get_task(t1_id).unwrap().unwrap();
        task.issuer_agent_id = Some(deputy_id.parse().unwrap());
        db.update_task(&task).unwrap();
    }
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{sec_gid}/tasks/{t1_id}/transition"),
            &worker_tok,
        )
        .json(&json!({"action": "submit", "wake": true, "verdict": "done"})),
        200,
    )
    .await;
    let show = env
        .send(env.client.get(format!("{}/groups/{sec_gid}", env.api)), 200)
        .await;
    let p1 = submitted_post(&show, t1_id);
    assert_eq!(p1["woke_agent_ids"], json!([deputy_id]));

    env.post(
        &format!("groups/{sec_gid}/agents/{deputy_id}/retire"),
        json!({}),
        200,
    )
    .await;
    let t2 = env
        .post(
            &format!("groups/{sec_gid}/tasks"),
            json!({"title": "Fallback check", "summary": "audit", "kind": "investigate", "assignee_agent_id": worker_id}),
            201,
        )
        .await;
    let t2_id: TaskId = text(&t2, "/task/id").parse().unwrap();
    {
        let db = Store::open(&env.state.join("workshop.db")).unwrap();
        let mut task = db.get_task(t2_id).unwrap().unwrap();
        task.issuer_agent_id = Some(deputy_id.parse().unwrap());
        db.update_task(&task).unwrap();
    }
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{sec_gid}/tasks/{t2_id}/transition"),
            &worker_tok,
        )
        .json(&json!({"action": "submit", "wake": true, "verdict": "done2"})),
        200,
    )
    .await;
    let show2 = env
        .send(env.client.get(format!("{}/groups/{sec_gid}", env.api)), 200)
        .await;
    let p2 = submitted_post(&show2, t2_id);
    assert_eq!(p2["woke_agent_ids"], json!([sec_leader_id]));

    let now = OffsetDateTime::now_utc();
    {
        let db = Store::open(&env.state.join("workshop.db")).unwrap();
        db.create_turn(&Turn {
            id: TurnId::new(),
            group_id: sec_gid.parse().unwrap(),
            agent_id: deputy_id.parse().unwrap(),
            lease_id: deputy_lease,
            template_id: None,
            harness: HarnessKind::Codex,
            model: "gpt-5.4".into(),
            state: TurnState::Completed,
            origin: TurnOrigin::Human,
            source_label: None,
            source_ref: None,
            trigger_task_id: None,
            prompt: "heavy".into(),
            steers: Vec::new(),
            output: String::new(),
            tools: Vec::new(),
            tool_outputs: Vec::new(),
            tool_count: 72,
            stdout_bytes: 0,
            usage: TokenUsage::default(),
            started_at: now,
            ended_at: Some(now),
            ops_summary: None,
            error: None,
        })
        .unwrap();
    }
    let snap = env
        .send(
            authed(&env, Method::GET, "secretary/snapshot", &sec_tok),
            200,
        )
        .await;
    let budget = &snap["non_leaf_step_budget"];
    assert_eq!(budget["window"], "24h");
    assert!(budget["total_turns"].as_u64().unwrap() >= 1);
    assert!(budget["over_5_turns"].as_u64().unwrap() >= 1);
    assert!(budget["over_10_turns"].as_u64().unwrap() >= 1);
    assert_eq!(budget["max_tool_count"], 72);

    env.post(
        "templates",
        json!({"name": "agy-neon-standard", "harness": "antigravity", "tier": "standard", "model": "gemini-4-neon-high", "effort": "high"}),
        201,
    )
    .await;
    let auto_group = env
        .post("groups", json!({"title": "AutoLeader"}), 201)
        .await;
    assert_eq!(auto_group["leader"]["model"], "gemini-4-neon-high");
    let auto_gid = text(&auto_group, "/group/id");
    let leaf_code = env
        .post(
            &format!("groups/{auto_gid}/agents"),
            json!({"name": "Coder", "task_kind": "implement"}),
            201,
        )
        .await;
    assert_ne!(leaf_code["agent"]["model"], "gemini-4-neon-high");
    let leaf_read = env
        .post(
            &format!("groups/{auto_gid}/agents"),
            json!({"name": "Reader", "task_kind": "investigate"}),
            201,
        )
        .await;
    assert_eq!(leaf_read["agent"]["tier"], "light");
}

#[tokio::test]
async fn p76_critical_priority_preserves_explicit_route_and_target() {
    let env = setup_env();
    let sec = env
        .post(
            "groups",
            json!({"title": "Desk", "harness": "codex", "model": "gpt-5.4"}),
            201,
        )
        .await;
    let sec_gid = text(&sec, "/group/id");
    env.patch("settings/secretary", json!({"group_id": sec_gid}), 200)
        .await;
    let group = env
        .post(
            "groups",
            json!({"title": "Ops", "harness": "codex", "model": "gpt-5.4"}),
            201,
        )
        .await;
    let gid = text(&group, "/group/id");
    let leader_tok = text(&group, "/lease_token");
    let worker = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "Worker", "harness": "codex", "model": "gpt-5.4"}),
            201,
        )
        .await;
    let worker_tok = text(&worker, "/lease_token");
    let schema = json!({
        "type": "object",
        "required": ["decision"],
        "properties": {
            "decision": {"type": "string", "enum": ["approve", "reject"]},
            "note": {"type": "string"}
        }
    });

    for route in ["hierarchical", "escalate"] {
        let body = json!({
            "title": "Urgent review",
            "route": route,
            "target": "secretary",
            "priority": "critical",
            "schema": schema
        });
        let req = authed(&env, Method::POST, "interactions", &leader_tok).json(&body);
        let item = env.send(req, 201).await;
        assert_eq!(item["interaction"]["target"], "secretary");
        assert_eq!(item["interaction"]["route"], "escalate");
        assert_eq!(item["interaction"]["priority"], "critical");
    }

    let to_leader = env
        .send(
            authed(&env, Method::POST, "interactions", &worker_tok).json(&json!({
                "title": "Urgent leader call",
                "route": "hierarchical",
                "target": "leader",
                "priority": "critical",
                "schema": schema
            })),
            201,
        )
        .await;
    assert_eq!(to_leader["interaction"]["target"], "leader");
    assert_eq!(to_leader["interaction"]["holder_group_id"], gid);
    assert_eq!(to_leader["interaction"]["route"], "escalate");
    assert_eq!(to_leader["interaction"]["priority"], "critical");

    let direct = env
        .send(
            authed(&env, Method::POST, "interactions", &leader_tok).json(&json!({
                "title": "Explicit direct",
                "route": "direct",
                "priority": "critical",
                "schema": schema
            })),
            201,
        )
        .await;
    assert_eq!(direct["interaction"]["route"], "direct");
    assert_eq!(direct["interaction"]["priority"], "critical");
}
