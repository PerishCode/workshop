use super::*;
mod diagnostics;
mod envoy;
mod onboard;
mod p89;
use reqwest::Method;
use time::OffsetDateTime;
use workshop_core::*;
use workshop_store::Store;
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
#[tokio::test]
async fn p41_policy_retire_radar_and_last_human() {
    let env = setup_env();
    let sec = group(&env, "Desk").await;
    let sec_id = text(&sec, "/group/id");
    let sec_tok = text(&sec, "/lease_token");
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    for bad in [
        "claude-sonnet-5-5-medium",
        "gemini-4-hydrogen-high",
        "gemini-4-neon-",
    ] {
        let (code, _) = env
            .post_raw(
                "templates",
                json!({"name": format!("bad-{bad}"), "harness": "antigravity", "model": bad}),
            )
            .await;
        assert_eq!(code, 400);
        let (code, _) = env
            .post_raw(
                "groups",
                json!({"title": "Bad", "harness": "antigravity", "model": bad}),
            )
            .await;
        assert_eq!(code, 400);
    }
    let ok_tpl = env
        .post(
            "templates",
            json!({"name": "agy-ok", "harness": "antigravity", "model": "gemini-helium-high"}),
            201,
        )
        .await;
    let tid = text(&ok_tpl, "/template/id");
    let (code, _) = env
        .send_raw(
            env.client
                .patch(format!("{}/templates/{tid}", env.api))
                .json(&json!({"model": "claude-opus-5-5-high"})),
        )
        .await;
    assert_eq!(code, 400);
    let l1 = group(&env, "Ops").await;
    let l1_id = text(&l1, "/group/id");
    let l1_tok = text(&l1, "/lease_token");
    let l1_leader = text(&l1, "/leader/id");
    for bad in ["claude-sonnet-5-5-medium", "gemini-4-hydrogen-medium"] {
        let (code, _) = env
            .post_raw(
                &format!("groups/{l1_id}/agents"),
                json!({"name": "BadAgy", "harness": "antigravity", "model": bad}),
            )
            .await;
        assert_eq!(code, 400);
        let (code, _) = env
            .post_raw(
                &format!("groups/{l1_id}/agents/{l1_leader}/rebind"),
                json!({"harness": "antigravity", "model": bad}),
            )
            .await;
        assert_eq!(code, 400);
    }
    let worker = env
        .post(
            &format!("groups/{l1_id}/agents"),
            json!({"name": "Scout", "harness": "antigravity", "model": "gemini-helium-medium"}),
            201,
        )
        .await;
    let worker_id = text(&worker, "/agent/id");
    {
        let db = Store::open(env.state.join("workshop.db")).unwrap();
        let legacy_id = AgentId::new();
        let now = OffsetDateTime::now_utc();
        let retired = Agent {
            id: legacy_id,
            group_id: l1_id.parse().unwrap(),
            template_id: None,
            provider_id: None,
            name: "LegacyClaude".into(),
            tags: vec![SYSTEM_WORKER.into()],
            harness: HarnessKind::Antigravity,
            tier: Tier::Standard,
            model: "claude-sonnet-5-5-medium".into(),
            effort: Effort::Medium,
            context: None,
            cwd: None,
            repo_root: None,
            base_branch: None,
            worktree_path: None,
            branch: None,
            active_lease: None,
            turn_state: TurnState::Completed,
            created_at: now,
            retired_at: Some(now),
            retire_reason: Some("retired".into()),
        };
        db.create_agent(&retired).unwrap();
        let mut streaming = db.get_agent(worker_id.parse().unwrap()).unwrap().unwrap();
        streaming.turn_state = TurnState::Streaming;
        db.update_agent(&streaming).unwrap();
    }
    let all_agents = env
        .send(
            env.client.get(format!(
                "{}/groups/{l1_id}/agents?include_retired=true",
                env.api
            )),
            200,
        )
        .await;
    assert!(
        all_agents["agents"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["name"] == "LegacyClaude" && a["model"] == "claude-sonnet-5-5-medium")
    );
    env.post(
        &format!("groups/{l1_id}/posts"),
        json!({"body": "human ping"}),
        201,
    )
    .await;
    let radar = env
        .send(authed(&env, Method::GET, "secretary/radar", &sec_tok), 200)
        .await;
    let row = radar["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == l1_id)
        .unwrap();
    assert_eq!(row["busy"], true);
    let seats = row["active_seats"].as_array().unwrap();
    assert_eq!(seats.len(), 2);
    assert!(seats.iter().any(|s| {
        s["id"] == worker_id
            && s["name"] == "Scout"
            && s["harness"] == "antigravity"
            && s["model"] == "gemini-helium-medium"
            && s["turn_state"] == "streaming"
    }));
    let full = env
        .send(env.client.get(format!("{}/groups/{l1_id}", env.api)), 200)
        .await;
    let brief = env
        .send(
            env.client
                .get(format!("{}/groups/{l1_id}?brief=true", env.api)),
            200,
        )
        .await;
    assert!(row["last_human_at"].is_string());
    assert_eq!(full["group"]["last_human_at"], row["last_human_at"]);
    assert_eq!(brief["group"]["last_human_at"], row["last_human_at"]);
    let l1_child = env
        .send(
            authed(&env, Method::POST, "groups", &l1_tok)
                .json(&json!({"title": "OpsChild", "harness": "codex", "model": "gpt-5"})),
            201,
        )
        .await;
    let l1_child_id = text(&l1_child, "/group/id");
    assert_eq!(
        as_post(
            &env,
            &sec_tok,
            &format!("groups/{sec_id}/retire"),
            json!({})
        )
        .await,
        403
    );
    assert_eq!(
        as_post(
            &env,
            &sec_tok,
            &format!("groups/{l1_child_id}/retire"),
            json!({})
        )
        .await,
        403
    );
    let sec_child = env
        .send(
            authed(&env, Method::POST, "groups", &sec_tok).json(&json!({
                "title": "DeskChild",
                "parent_group_id": sec_id,
                "harness": "codex",
                "model": "gpt-5"
            })),
            201,
        )
        .await;
    let sec_child_id = text(&sec_child, "/group/id");
    assert_eq!(
        as_post(
            &env,
            &sec_tok,
            &format!("groups/{sec_child_id}/retire"),
            json!({})
        )
        .await,
        200
    );
    let other = group(&env, "RetiredTarget").await;
    let other_id = text(&other, "/group/id");
    assert_eq!(
        as_post(
            &env,
            &sec_tok,
            &format!("groups/{other_id}/retire"),
            json!({})
        )
        .await,
        200
    );
}
#[tokio::test]
async fn p44_preferences_pulse_dispatch_and_slim_group() {
    let env = setup_env();
    let sec = group(&env, "Secretary").await;
    let sec_id = text(&sec, "/group/id");
    let sec_tok = text(&sec, "/lease_token");
    env.send(
        env.client
            .patch(format!("{}/settings/secretary", env.api))
            .json(&json!({"group_id": sec_id})),
        200,
    )
    .await;
    let l1 = group(&env, "Ops").await;
    let l1_id = text(&l1, "/group/id");
    let l1_tok = text(&l1, "/lease_token");
    let initial = env
        .send(env.client.get(format!("{}/preferences", env.api)), 200)
        .await;
    assert_eq!(initial["preferences"]["theme"], "dark");
    assert_eq!(
        env.client
            .patch(format!("{}/preferences", env.api))
            .header("authorization", format!("Bearer {l1_tok}"))
            .json(&json!({"theme": "light"}))
            .send()
            .await
            .unwrap()
            .status()
            .as_u16(),
        403
    );
    let patched = env
        .send(
            env.client
                .patch(format!("{}/preferences", env.api))
                .json(&json!({"theme": "system"})),
            200,
        )
        .await;
    assert_eq!(patched["preferences"]["theme"], "system");
    let read_back = env
        .send(authed(&env, Method::GET, "preferences", &l1_tok), 200)
        .await;
    assert_eq!(read_back["preferences"]["theme"], "system");
    env.post(
        &format!("groups/{l1_id}/materials"),
        json!({"name": "big", "kind": "report", "content": "x".repeat(4000)}),
        201,
    )
    .await;
    let slim = env
        .send(
            env.client
                .get(format!("{}/groups/{l1_id}?slim=true", env.api)),
            200,
        )
        .await;
    assert_eq!(slim["materials"][0]["content"], "");
    assert_eq!(slim["materials"][0]["content_bytes"], 4000);
    assert!(slim["materials"][0]["created_at"].is_string());
    let with_mat = env
        .send(
            env.client.get(format!(
                "{}/groups/{l1_id}?slim=true&include_materials=true",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(
        with_mat["materials"][0]["content"].as_str().unwrap().len(),
        4000
    );
    env.post(
        &format!("groups/{l1_id}/posts"),
        json!({"body": "live human chat"}),
        201,
    )
    .await;
    let created = env
        .send(
            authed(&env, Method::POST, "secretary/dispatches", &sec_tok).json(&json!({
                "target_group_id": l1_id,
                "summary": "Check",
                "body": "Body",
                "trigger": "when_idle",
                "auto_deliver": false
            })),
            201,
        )
        .await;
    assert_eq!(created["active_human_chat"], true);
    assert!(created["last_human_at"].is_string());

    env.post(
        &format!("groups/{sec_id}/posts"),
        json!({"body": "pulse ping"}),
        201,
    )
    .await;
    let pulse = env
        .send(
            authed(
                &env,
                Method::GET,
                "secretary/pulse?ack=true&include_quota=false",
                &sec_tok,
            ),
            200,
        )
        .await;
    assert!(serde_json::to_vec(&pulse).unwrap().len() < 12_288);
    assert_eq!(pulse["unread_posts"].as_array().unwrap().len(), 1);
    assert_eq!(pulse["unread_posts"][0]["author_label"], "hanyuanxi");
    assert!(pulse["unread_posts"][0]["created_at"].is_string());
    assert!(pulse["acked_seq"].as_i64().unwrap() >= 1);
    assert!(pulse["daemon"]["boot_id"].is_string());
    let second = env
        .send(
            authed(
                &env,
                Method::GET,
                "secretary/pulse?include_quota=false",
                &sec_tok,
            ),
            200,
        )
        .await;
    assert!(second["unread_posts"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn p45_fork_spinout_decouples_identity_and_delivers_boundary() {
    let env = setup_env();
    let parent = group(&env, "Core").await;
    let parent_id = text(&parent, "/group/id");
    let parent_agent = text(&parent, "/leader/id");
    let parent_tok = text(&parent, "/lease_token");
    let spun = env
        .post(
            "groups",
            json!({
                "title": "Strike",
                "fork_from_agent_id": parent_agent,
                "prompt": "Fix outage",
                "wake": true
            }),
            201,
        )
        .await;
    let child_id = text(&spun, "/group/id");
    let child_agent = text(&spun, "/leader/id");
    let child_tok = text(&spun, "/lease_token");
    let child_cwd = text(&spun, "/leader/cwd");
    assert_ne!(child_id, parent_id);
    assert_ne!(child_agent, parent_agent);
    assert_ne!(child_tok, parent_tok);
    assert_ne!(parent["leader"]["cwd"], spun["leader"]["cwd"]);
    assert!(child_cwd.contains(&child_id));
    assert!(spun["group"]["parent_group_id"].is_null());
    assert_eq!(spun["fork"]["source_group_id"], parent_id);
    assert_eq!(spun["fork"]["source_agent_id"], parent_agent);
    assert!(matches!(
        spun["fork"]["fork_mode"].as_str(),
        Some("native" | "snapshot")
    ));
    let shown = env
        .send(
            env.client.get(format!("{}/groups/{child_id}", env.api)),
            200,
        )
        .await;
    let turns = shown["turns"].as_array().unwrap();
    assert!(!turns.is_empty());
    let first_input = turns[0]["prompt"].as_str().unwrap();
    assert!(first_input.contains("<workshop-system event=\"session_forked\""));
    assert!(first_input.contains(&parent_id));
    assert!(first_input.contains("Fix outage"));
    assert!(!first_input.contains("<workshop-fork-thread>"));
}

fn seed_telemetry(path: &std::path::Path, gid: GroupId, aid: AgentId, lid: LeaseId) {
    let db = Store::open(path).unwrap();
    let now = OffsetDateTime::now_utc();
    let fmt = |d: i64| {
        (now - time::Duration::seconds(d))
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap()
    };
    for (age, dur, ctx, ops, reads) in [
        (1200, 150, 160_000, 8, 5),
        (900, 140, 32_000, 7, 4),
        (600, 130, 40_000, 7, 4),
        (300, 125, 45_000, 7, 4),
    ] {
        let item: Turn = serde_json::from_value(json!({
            "id": TurnId::new(), "group_id": gid, "agent_id": aid, "lease_id": lid,
            "template_id": null, "harness": "codex", "model": "gpt-5", "state": "completed",
            "origin": "human", "usage": {"input":0,"output":0,"cached":0,"total":0,"context_used":ctx},
            "started_at": fmt(age), "ended_at": fmt(age - dur), "error": null,
            "ops_summary": {"total_ops": ops, "edit_ops": 0, "streaks": [{"category":"read","ops":reads,"serial_waves":1,"duration_ms":1000}]}
        })).unwrap();
        db.create_turn(&item).unwrap();
    }
}

#[tokio::test]
async fn p48b_dashboard_and_pulse_control_telemetry() {
    let env = setup_env();
    let sec = group(&env, "Sec").await;
    let (sec_id, sec_tok) = (text(&sec, "/group/id"), text(&sec, "/lease_token"));
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let l1 = group(&env, "Core").await;
    let (gid, aid, lid) = (
        text(&l1, "/group/id").parse().unwrap(),
        text(&l1, "/leader/id").parse().unwrap(),
        text(&l1, "/leader/active_lease").parse().unwrap(),
    );
    seed_telemetry(&env.state.join("workshop.db"), gid, aid, lid);
    let url = format!("{}/dashboard?window=24h", env.api);
    let dash = env.send(env.client.get(url), 200).await;
    let d = &dash["dashboard"];
    assert_eq!(d["human_turn_latency"]["slow_count"], 4);
    assert_eq!(d["leader_tool_streak_alerts"]["over_budget_turns"], 4);
    assert_eq!(d["compact_recovery_overhead"]["compact_count"], 1);
    let path = "secretary/pulse?include_quota=false";
    let pulse = env
        .send(authed(&env, Method::GET, path, &sec_tok), 200)
        .await;
    assert!(serde_json::to_vec(&pulse).unwrap().len() < 12_288);
    let ct = &pulse["control_telemetry"];
    let len = |v: &Value| v.as_array().unwrap().len();
    assert_eq!(ct["window"], "24h");
    assert_eq!(ct["human_turn_latency"]["slow_count"], 4);
    assert_eq!(len(&ct["human_turn_latency"]["slow_turns"]), 3);
    assert_eq!(len(&ct["leader_tool_streak_alerts"]["recent"]), 3);
    assert_eq!(ct["compact_recovery_overhead"]["compact_count"], 1);
}
mod human;
mod inspect;
mod office;
mod org;
mod scout;
