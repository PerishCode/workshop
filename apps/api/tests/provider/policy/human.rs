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
            trigger: DispatchTrigger::Immediate,
            deliver_after: None,
            auto_deliver: true,
            wake_target: true,
            status: DispatchStatus::Delivered,
            note: None,
            delivered_post_id: None,
            created_at: dispatch_at,
            updated_at: dispatch_at,
            delivered_at: Some(dispatch_at),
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
            prompt: "Approved direct migration window for today".into(),
            steers: Vec::new(),
            output: String::new(),
            tools: Vec::new(),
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
