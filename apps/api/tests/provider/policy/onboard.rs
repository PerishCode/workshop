use super::*;

async fn channel(env: &Env, mode: &str, policy: &str) -> String {
    let value = env
        .post(
            "channels",
            json!({
                "name": format!("channel-{mode}-{policy}"),
                "mode": mode,
                "delivery_policy": policy,
                "app_id": "app-existing",
                "bot_open_id": "bot-existing",
                "admin_open_id": "admin-existing"
            }),
            201,
        )
        .await;
    text(&value, "/channel/id")
}

async fn resolve(env: &Env, cid: &str, payload: Value) {
    let item = env
        .post(&format!("channels/{cid}/onboard"), json!({}), 201)
        .await;
    let iid = text(&item, "/interaction/id");
    env.post(
        &format!("interactions/{iid}/resolve"),
        json!({"payload": payload}),
        200,
    )
    .await;
}

#[tokio::test]
async fn onboard_defaults_preserve_values_and_resume_modes() {
    let env = setup_env();
    let sec = group(&env, "Secretary").await;
    env.patch(
        "settings/secretary",
        json!({"group_id": text(&sec, "/group/id")}),
        200,
    )
    .await;
    let cid = channel(&env, "ingress_only", "disabled").await;
    let onboard = env
        .post(&format!("channels/{cid}/onboard"), json!({}), 201)
        .await;
    let properties = &onboard["interaction"]["schema"]["properties"];
    assert_eq!(properties["app_id"]["default"], "app-existing");
    assert_eq!(properties["bot_open_id"]["default"], "bot-existing");
    assert_eq!(properties["admin_open_id"]["default"], "admin-existing");

    let iid = text(&onboard, "/interaction/id");
    env.post(
        &format!("interactions/{iid}/resolve"),
        json!({"payload": {"app_id": "app-existing", "app_secret": "secret"}}),
        200,
    )
    .await;
    let current = env
        .send(env.client.get(format!("{}/channels/{cid}", env.api)), 200)
        .await;
    assert_eq!(current["channel"]["bot_open_id"], "bot-existing");
    assert_eq!(current["channel"]["admin_open_id"], "admin-existing");

    resolve(
        &env,
        &cid,
        json!({"app_id": "app-existing", "app_secret": "secret", "bot_open_id": " ", "admin_open_id": "admin-updated"}),
    )
    .await;
    let current = env
        .send(env.client.get(format!("{}/channels/{cid}", env.api)), 200)
        .await;
    assert_eq!(current["channel"]["bot_open_id"], "bot-existing");
    assert_eq!(current["channel"]["admin_open_id"], "admin-updated");

    let active = channel(&env, "ingress_and_delivery", "secretary_only").await;
    let resumed = env
        .post(&format!("channels/{active}/resume"), json!({}), 200)
        .await;
    assert_eq!(resumed["channel"]["mode"], "ingress_and_delivery");
    env.post(&format!("channels/{active}/pause"), json!({}), 200)
        .await;
    let resumed = env
        .post(&format!("channels/{active}/resume"), json!({}), 200)
        .await;
    assert_eq!(resumed["channel"]["mode"], "ingress_and_delivery");

    let disabled = channel(&env, "ingress_only", "disabled").await;
    env.post(&format!("channels/{disabled}/pause"), json!({}), 200)
        .await;
    let resumed = env
        .post(&format!("channels/{disabled}/resume"), json!({}), 200)
        .await;
    assert_eq!(resumed["channel"]["mode"], "ingress_only");
    let overridden = env
        .post(
            &format!("channels/{active}/resume"),
            json!({"mode": "ingress_only"}),
            200,
        )
        .await;
    assert_eq!(overridden["channel"]["mode"], "ingress_only");
    env.post(&format!("channels/{active}/pause"), json!({}), 200)
        .await;
    let (status, body) = env
        .post_raw(
            &format!("channels/{active}/resume"),
            json!({"mode": "paused"}),
        )
        .await;
    assert_eq!(status, 400, "{body}");
}
