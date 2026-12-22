use super::*;

#[tokio::test]
async fn secretary_envoy_passes_channel_draft_gate() {
    let env = setup_env();
    let secretary = env
        .post(
            "groups",
            json!({"title":"Secretary","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let secretary_id = text(&secretary, "/group/id");
    env.patch("settings/secretary", json!({"group_id": secretary_id}), 200)
        .await;
    let envoy = env
        .post(
            &format!("groups/{secretary_id}/agents"),
            json!({"name":"Envoy","tags":["secretary:envoy"],"harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let envoy_token = text(&envoy, "/lease_token");
    let deputy = env
        .post(
            &format!("groups/{secretary_id}/agents"),
            json!({"name":"Deputy","tags":["secretary:deputy"],"harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let deputy_token = text(&deputy, "/lease_token");
    let channel = env.post("channels", json!({"name":"envoy-channel","mode":"ingress_and_delivery","delivery_policy":"secretary_only"}), 201).await;
    let channel_id = text(&channel, "/channel/id");
    let onboard = env
        .post(&format!("channels/{channel_id}/onboard"), json!({}), 201)
        .await;
    let interaction_id = text(&onboard, "/interaction/id");
    env.post(
        &format!("interactions/{interaction_id}/resolve"),
        json!({"payload":{"app_id":"envoy-app","app_secret":"envoy-secret"}}),
        200,
    )
    .await;
    let target = json!({"type":"send_message","receive_id_type":"chat_id","receive_id":"oc_1"});
    let body = json!({"target":target,"markdown":"hello envoy"});
    let envoy_response = env
        .send_raw(
            env.client
                .post(format!("{}/channels/{channel_id}/drafts", env.api))
                .bearer_auth(&envoy_token)
                .json(&body),
        )
        .await;
    assert_eq!(envoy_response.0, 201, "{}", envoy_response.1);
    let deputy_response = env
        .send_raw(
            env.client
                .post(format!("{}/channels/{channel_id}/drafts", env.api))
                .bearer_auth(&deputy_token)
                .json(&body),
        )
        .await;
    assert_eq!(deputy_response.0, 403, "{}", deputy_response.1);
    let draft_id = serde_json::from_str::<Value>(&envoy_response.1)
        .ok()
        .map(|value| text(&value, "/draft/id"))
        .unwrap_or_default();
    let publish_url = format!(
        "{}/channels/{channel_id}/drafts/{draft_id}/publish",
        env.api
    );
    let publish = env
        .send_raw(env.client.post(publish_url).bearer_auth(&envoy_token))
        .await;
    assert_ne!(publish.0, 403, "{}", publish.1);
    let discard_url = format!(
        "{}/channels/{channel_id}/drafts/{draft_id}/discard",
        env.api
    );
    let discard = env
        .send_raw(
            env.client
                .post(discard_url)
                .bearer_auth(&envoy_token)
                .json(&json!({})),
        )
        .await;
    assert_eq!(discard.0, 200, "{}", discard.1);
    let deliver = env.send_raw(env.client.post(format!("{}/channels/{channel_id}/deliver", env.api)).bearer_auth(&envoy_token).json(&json!({"idempotency_key":"envoy-key","action":{"action":"send_message","receive_id_type":"chat_id","receive_id":"oc_1","msg_type":"text","content":"hello"}}))).await;
    assert_ne!(deliver.0, 403, "{}", deliver.1);
    let deputy_deliver = env.send_raw(env.client.post(format!("{}/channels/{channel_id}/deliver", env.api)).bearer_auth(&deputy_token).json(&json!({"idempotency_key":"deputy-key","action":{"action":"send_message","receive_id_type":"chat_id","receive_id":"oc_1","msg_type":"text","content":"hello"}}))).await;
    assert_eq!(deputy_deliver.0, 403);
}

#[tokio::test]
async fn phase2_routes_and_ack_onit_gate() {
    let env = setup_env();
    let group = env
        .post(
            "groups",
            json!({"title":"Phase2","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let group_id = text(&group, "/group/id");
    let agent_id = text(&group, "/leader/id");
    let channel = env.post("channels", json!({"name":"phase2","mode":"ingress_and_delivery","delivery_policy":"secretary_only"}), 201).await;
    let channel_id = text(&channel, "/channel/id");
    let route = env.post(&format!("channels/{channel_id}/routes"), json!({"target_group_id":group_id,"target_agent_id":agent_id,"feed_mode":"buffer_only","ack_onit":true,"allow_wake":true,"burst_window_ms":3500,"context_limit":15,"signal_patterns":["default"],"signal_cooldown_secs":600}), 201).await;
    assert_eq!(route["route"]["feed_mode"], "buffer_only");
    assert_eq!(route["route"]["ack_onit"], true);
    let shown = env
        .send(
            env.client.get(format!("{}/channels/{channel_id}", env.api)),
            200,
        )
        .await;
    let saved = &shown["routes"][0];
    assert_eq!(saved["burst_window_ms"], 3500);
    assert_eq!(saved["context_limit"], 15);
    assert_eq!(saved["signal_patterns"][0], "default");
    assert_eq!(saved["signal_cooldown_secs"], 600);
    assert_eq!(saved["target_agent_id"], agent_id);
    let route2 = env.post(&format!("channels/{channel_id}/routes"), json!({"target_group_id":group_id,"target_agent_id":agent_id,"feed_mode":"post_and_wake","ack_onit":false,"allow_wake":true}), 201).await;
    assert_eq!(route2["route"]["ack_onit"], false);
}
