use super::*;
use time::OffsetDateTime;
use workshop_core::{ChannelId, IngressEvent, IngressId, IngressStatus};
use workshop_store::Store;

fn authed(env: &Env, method: reqwest::Method, path: &str, token: &str) -> RequestBuilder {
    env.client
        .request(method, format!("{}/{path}", env.api))
        .bearer_auth(token)
}

fn seed_ingress(env: &Env, channel_id: ChannelId, ext: &str) -> IngressId {
    let id = IngressId::new();
    let db = Store::open(&env.state.join("workshop.db")).unwrap();
    db.record_ingress(&IngressEvent {
        id,
        channel_id,
        external_id: ext.into(),
        chat_id: format!("chat_{ext}"),
        chat_type: "group".into(),
        root_id: None,
        parent_id: None,
        anchor_key: format!("chat_{ext}:root"),
        sender_id: "user_1".into(),
        sender_name: Some("Requester".into()),
        sender_type: "user".into(),
        mentions: Vec::new(),
        mentioned_bot: true,
        direct_bot_reply: false,
        text: "Please check status".into(),
        raw_event_type: "im.message.receive_v1".into(),
        msg_type: Some("text".into()),
        raw_payload_json: None,
        risk_flags: Vec::new(),
        matched_route_ids: Vec::new(),
        posted_group_ids: Vec::new(),
        status: IngressStatus::Recorded,
        disposition_reason: None,
        ack_reaction_id: None,
        live_message_id: None,
        live_stages: Vec::new(),
        matched_rule_id: None,
        created_at: OffsetDateTime::now_utc(),
    })
    .unwrap();
    id
}

fn matching_dispatch_post<'a>(
    show: &'a Value,
    dispatch_id: &str,
    needle: &str,
) -> Option<&'a Value> {
    show["posts"].as_array().unwrap().iter().find(|p| {
        let body = p["body"].as_str().unwrap_or("");
        p["system_event"] == "dispatch_completed"
            && body.contains(needle)
            && body.contains(dispatch_id)
    })
}

async fn find_dispatch_post(env: &Env, gid: &str, dispatch_id: &str, kind: &str) -> Value {
    let needle = format!("[Dispatch {kind}]");
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let show = env
                .send(env.client.get(format!("{}/groups/{gid}", env.api)), 200)
                .await;
            if let Some(post) = matching_dispatch_post(&show, dispatch_id, &needle) {
                return post.clone();
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("dispatch completed post")
}

async fn callback_posts_for(env: &Env, gid: &str, dispatch_id: &str) -> Vec<Value> {
    tokio::time::sleep(Duration::from_millis(120)).await;
    let show = env
        .send(env.client.get(format!("{}/groups/{gid}", env.api)), 200)
        .await;
    show["posts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| {
            p["system_event"] == "ingress_callback"
                && p["body"].as_str().unwrap_or("").contains(dispatch_id)
        })
        .cloned()
        .collect()
}

#[tokio::test]
async fn preauthorized_reply_routing_override_blocked_and_validation() {
    let env = setup_env();
    let sec = env
        .post(
            "groups",
            json!({"title": "Desk", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let sec_id = sec["group"]["id"].as_str().unwrap().to_string();
    let sec_leader_id = sec["leader"]["id"].as_str().unwrap().to_string();
    let sec_tok = sec["lease_token"].as_str().unwrap().to_string();
    env.patch(
        "settings/secretary",
        json!({"group_id": sec_id, "alert_on_decide": false}),
        200,
    )
    .await;

    let responder = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({"name": "Responder", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let responder_id = responder["agent"]["id"].as_str().unwrap().to_string();

    let alt = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({"name": "Override", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let alt_id = alt["agent"]["id"].as_str().unwrap().to_string();

    let target = env
        .send(
            authed(&env, reqwest::Method::POST, "groups", &sec_tok).json(&json!({
                "title": "Core",
                "harness": "codex",
                "model": "gpt-5"
            })),
            201,
        )
        .await;
    let target_id = target["group"]["id"].as_str().unwrap().to_string();
    let target_tok = target["lease_token"].as_str().unwrap().to_string();

    let channel = env
        .post(
            "channels",
            json!({
                "name": "ops-channel",
                "mode": "ingress_and_delivery",
                "delivery_policy": "secretary_only",
                "app_id": "app_preauth",
                "bot_open_id": "ou_bot",
                "admin_open_id": "ou_admin",
                "alert_agent_id": responder_id
            }),
            201,
        )
        .await;
    let channel_id: ChannelId = channel["channel"]["id"].as_str().unwrap().parse().unwrap();

    let (bad_status, _) = env
        .send_raw(
            authed(
                &env,
                reqwest::Method::POST,
                "secretary/dispatches",
                &sec_tok,
            )
            .json(&json!({
                "target_group_id": target_id,
                "summary": "Missing ingress",
                "body": "Should fail",
                "trigger": "immediate",
                "auto_deliver": true,
                "wake_target": false,
                "preauthorized_reply": true
            })),
        )
        .await;
    assert_eq!(bad_status, 400);

    let ing1 = seed_ingress(&env, channel_id, "evt_1");
    let d1 = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                "secretary/dispatches",
                &sec_tok,
            )
            .json(&json!({
                "target_group_id": target_id,
                "summary": "Alert responder",
                "body": "Check deploy",
                "source_ingress_id": ing1,
                "trigger": "immediate",
                "auto_deliver": true,
                "wake_target": false,
                "preauthorized_reply": true
            })),
            201,
        )
        .await;
    let d1_id = d1["dispatch"]["id"].as_str().unwrap().to_string();
    assert_eq!(d1["dispatch"]["preauthorized_reply"], true);
    assert_eq!(d1["dispatch"]["issuer_agent_id"], sec_leader_id);

    env.send(
        authed(
            &env,
            reqwest::Method::POST,
            &format!("groups/{target_id}/report"),
            &target_tok,
        )
        .json(&json!({
            "kind": "done",
            "dispatch_id": d1_id,
            "summary": "Deploy verified"
        })),
        200,
    )
    .await;
    let p1 = find_dispatch_post(&env, &sec_id, &d1_id, "done").await;
    assert_eq!(p1["woke_agent_ids"], json!([responder_id]));
    let b1 = p1["body"].as_str().unwrap();
    assert!(b1.contains("[Preauthorized Reply -> direct responder]"));
    assert!(b1.contains(&format!("source_ingress_id={ing1}")));
    for cb in callback_posts_for(&env, &sec_id, &d1_id).await {
        assert_eq!(cb["woke_agent_ids"], json!([]));
    }

    let ing2 = seed_ingress(&env, channel_id, "evt_2");
    let d2 = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                "secretary/dispatches",
                &sec_tok,
            )
            .json(&json!({
                "target_group_id": target_id,
                "summary": "Override responder",
                "body": "Check rollback",
                "source_ingress_id": ing2,
                "trigger": "immediate",
                "auto_deliver": true,
                "wake_target": false,
                "preauthorized_reply": true,
                "reply_agent_id": alt_id
            })),
            201,
        )
        .await;
    let d2_id = d2["dispatch"]["id"].as_str().unwrap().to_string();
    assert_eq!(d2["dispatch"]["reply_agent_id"], alt_id);

    env.send(
        authed(
            &env,
            reqwest::Method::POST,
            &format!("groups/{target_id}/report"),
            &target_tok,
        )
        .json(&json!({
            "kind": "done",
            "dispatch_id": d2_id,
            "summary": "Rollback ready"
        })),
        200,
    )
    .await;
    let p2 = find_dispatch_post(&env, &sec_id, &d2_id, "done").await;
    assert_eq!(p2["woke_agent_ids"], json!([alt_id]));
    let b2 = p2["body"].as_str().unwrap();
    assert!(b2.contains("[Preauthorized Reply -> direct responder]"));
    assert!(b2.contains(&format!("source_ingress_id={ing2}")));
    for cb in callback_posts_for(&env, &sec_id, &d2_id).await {
        assert_eq!(cb["woke_agent_ids"], json!([]));
    }

    let ing3 = seed_ingress(&env, channel_id, "evt_3");
    let d3 = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                "secretary/dispatches",
                &sec_tok,
            )
            .json(&json!({
                "target_group_id": target_id,
                "summary": "Blocked task",
                "body": "Needs approval",
                "source_ingress_id": ing3,
                "trigger": "immediate",
                "auto_deliver": true,
                "wake_target": false,
                "preauthorized_reply": true
            })),
            201,
        )
        .await;
    let d3_id = d3["dispatch"]["id"].as_str().unwrap().to_string();

    env.send(
        authed(
            &env,
            reqwest::Method::POST,
            &format!("groups/{target_id}/report"),
            &target_tok,
        )
        .json(&json!({
            "kind": "blocked",
            "dispatch_id": d3_id,
            "summary": "Need leader call"
        })),
        200,
    )
    .await;
    let p3 = find_dispatch_post(&env, &sec_id, &d3_id, "blocked").await;
    assert_eq!(p3["woke_agent_ids"], json!([sec_leader_id]));
    assert!(
        !p3["body"]
            .as_str()
            .unwrap()
            .contains("[Preauthorized Reply -> direct responder]")
    );

    env.post(
        &format!("groups/{sec_id}/agents/{responder_id}/retire"),
        json!({}),
        200,
    )
    .await;
    env.post(
        &format!("groups/{sec_id}/agents/{alt_id}/retire"),
        json!({}),
        200,
    )
    .await;
    let ing4 = seed_ingress(&env, channel_id, "evt_4");
    let d4 = env
        .send(
            authed(
                &env,
                reqwest::Method::POST,
                "secretary/dispatches",
                &sec_tok,
            )
            .json(&json!({
                "target_group_id": target_id,
                "summary": "Inactive fallback",
                "body": "No active responder",
                "source_ingress_id": ing4,
                "trigger": "immediate",
                "auto_deliver": true,
                "wake_target": false,
                "preauthorized_reply": true,
                "reply_agent_id": alt_id
            })),
            201,
        )
        .await;
    let d4_id = d4["dispatch"]["id"].as_str().unwrap().to_string();

    env.send(
        authed(
            &env,
            reqwest::Method::POST,
            &format!("groups/{target_id}/report"),
            &target_tok,
        )
        .json(&json!({
            "kind": "done",
            "dispatch_id": d4_id,
            "summary": "Fallback done"
        })),
        200,
    )
    .await;
    let p4 = find_dispatch_post(&env, &sec_id, &d4_id, "done").await;
    assert_eq!(p4["woke_agent_ids"], json!([sec_leader_id]));
}
