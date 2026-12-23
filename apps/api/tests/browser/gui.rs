use super::*;
use serde_json::json;
use tokio::time::{Duration, sleep};

fn request(op: &str, platform: &str, session: Option<&str>) -> Value {
    json!({"platform": platform, "session_id": session, "op": op, "window_id": null, "anchor": null, "lint_only": null, "route": null, "theme": null, "width": null, "height": null, "action": null, "value": null, "limit": null, "timeout_ms": 1000})
}
async fn roundtrip(
    client: &reqwest::Client,
    ws: &mut WsClient,
    url: &str,
    op: &str,
    platform: &str,
    session: Option<&str>,
) -> Value {
    let task_client = client.clone();
    let body = request(op, platform, session);
    let task_url = url.to_string();
    let task = tokio::spawn(async move { send(task_client.post(task_url).json(&body), 200).await });
    let wire = ws.recv_json().await.unwrap();
    assert_eq!(wire["op"], op);
    let id = wire["id"].as_str().unwrap();
    ws.send_json(&json!({"type":"response", "id":id, "ok":true, "data":{"op":op}}))
        .await;
    task.await.unwrap()
}

#[tokio::test]
async fn gui_relay_lifecycle_and_commands() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let (_daemon, origin, client) = spawn_daemon(path);
    let api = format!("{origin}/api/v1");
    let ca = path.join("ca.pem");
    let offline = send(
        client
            .post(format!("{api}/gui/command"))
            .json(&request("windows", "macos", None)),
        503,
    )
    .await;
    assert_eq!(offline["error"], "gui_client_not_connected");
    assert_eq!(offline["platform"], "macos");
    let group = send(
        client
            .post(format!("{api}/groups"))
            .json(&json!({"title":"Gui"})),
        201,
    )
    .await;
    let token = group["lease_token"].as_str().unwrap().to_string();
    let mut ws = ws_connect_raw(&origin, &ca, "/api/v1/gui/stream", &[])
        .await
        .unwrap();
    ws.send_json(&json!({"type":"hello", "session_id":"mac", "platform":"darwin", "pid":1, "app_version":"1", "build_sha":null, "capabilities":[], "active_route":"home", "windows":[]})).await;
    assert_eq!(ws.recv_json().await.unwrap()["session_id"], "mac");
    let status = send(
        client
            .get(format!("{api}/gui/status?platform=macos"))
            .bearer_auth(&token),
        200,
    )
    .await;
    assert_eq!(status["connected"], true);
    assert_eq!(status["peers"][0]["platform"], "macos");
    let command = format!("{api}/gui/command");
    for op in [
        "windows",
        "tree",
        "screenshot",
        "navigate",
        "act",
        "relaunch",
    ] {
        assert_eq!(
            roundtrip(&client, &mut ws, &command, op, "macos", None).await["ok"],
            true
        );
    }
    let mut linux = ws_connect_raw(&origin, &ca, "/api/v1/gui/stream", &[])
        .await
        .unwrap();
    linux.send_json(&json!({"type":"hello", "session_id":"linux", "platform":"linux", "pid":2, "app_version":"1", "build_sha":null, "capabilities":[], "active_route":null, "windows":[]})).await;
    linux.recv_json().await;
    let missing = send(
        client.post(&command).bearer_auth(&token).json(&request(
            "windows",
            "macos",
            Some("offline"),
        )),
        503,
    )
    .await;
    assert_eq!(missing["error"], "gui_client_not_connected");
    ws.close().await;
    sleep(Duration::from_millis(40)).await;
    let disconnected = send(client.get(format!("{api}/gui/status?platform=macos")), 200).await;
    assert_eq!(disconnected["connected"], false);
    linux.close().await;
}
