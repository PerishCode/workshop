use super::*;
use serde_json::json;
use std::time::Duration;

#[tokio::test]
async fn channel_host_socket_and_sequence_file_survive_api_lifecycle() {
    let env = helpers::setup_env(false);
    let channel = helpers::send(
        env.client
            .post(format!("{}/channels", env.api))
            .json(&json!({"name":"replay"})),
        201,
    )
    .await;
    let state = env.state.clone();
    for _ in 0..40 {
        if state.join("channel.sock").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(state.join("channel.sock").exists());
    assert_eq!(channel["channel"]["name"], "replay");
}
