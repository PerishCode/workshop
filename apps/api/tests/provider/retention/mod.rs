use super::*;

mod alert;
mod p2p;
mod taxcut;
mod templates;
mod timer;

#[tokio::test]
async fn channel_thread_retention_wire_defaults_are_present() {
    let env = setup_env();
    let channel = env.post("channels", json!({"name":"retention"}), 201).await;
    let id = channel["channel"]["id"].as_str().unwrap();
    let first = env
        .send(
            env.client
                .get(format!("{}/channels/{id}/threads/chat?limit=2", env.api)),
            200,
        )
        .await;
    assert_eq!(first["retention_days"], 14);
    assert_eq!(first["has_more"], false);
    assert_eq!(first["has_older"], false);
    assert!(first["prev_cursor"].is_null());
    assert!(first["next_cursor"].is_null());
    let cursor = "2020-01-01T00:00:00Z|missing";
    let page = env
        .send(
            env.client.get(format!(
                "{}/channels/{id}/threads/chat?limit=2&before={cursor}",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(page["retention_days"], 14);
}
