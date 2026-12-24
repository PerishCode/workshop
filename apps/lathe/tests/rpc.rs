use axum::Json;
use axum::Router;
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::post;
use serde_json::{Value, json};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::process::Command;

async fn mock_model(Json(body): Json<Value>) -> impl IntoResponse {
    let text = if body["messages"]
        .to_string()
        .contains("Summarize the conversation transcript")
    {
        "<CONTEXT_SUMMARY>rpc compacted</CONTEXT_SUMMARY>"
    } else {
        "rpc-hello"
    };
    let payload = format!(
        "data: {{\"choices\":[{{\"delta\":{{\"content\":\"{text}\"}},\"finish_reason\":\"stop\"}}]}}\n\ndata: {{\"choices\":[],\"usage\":{{\"prompt_tokens\":100,\"prompt_tokens_details\":{{\"cached_tokens\":20}},\"completion_tokens\":10,\"total_tokens\":110}}}}\n\ndata: [DONE]\n\n"
    );
    ([(header::CONTENT_TYPE, "text/event-stream")], payload)
}

#[test]
fn binary_reports_independent_semver() {
    let bin = env!("CARGO_BIN_EXE_lathe");
    let out = std::process::Command::new(bin)
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "lathe 0.1.0");
}

#[tokio::test]
async fn stdio_rpc_handles_state_prompt_compact_and_shutdown() {
    let app = Router::new().route("/v1/chat/completions", post(mock_model));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let dir = tempfile::tempdir().unwrap();
    let agent_dir = dir.path().join("agent");
    let session_dir = agent_dir.join("sessions");
    std::fs::create_dir_all(&session_dir).unwrap();
    let models = json!({
        "providers": {
            "workshop": {
                "baseUrl": format!("http://{addr}/v1"),
                "api": "openai-completions",
                "apiKey": "$WORKSHOP_PI_API_KEY",
                "models": [{ "id": "m", "contextWindow": 64000, "maxTokens": 1024 }]
            }
        }
    });
    std::fs::write(
        agent_dir.join("models.json"),
        serde_json::to_vec(&models).unwrap(),
    )
    .unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_lathe"))
        .args(["--mode", "rpc", "--agent-dir"])
        .arg(&agent_dir)
        .arg("--session-dir")
        .arg(&session_dir)
        .args(["--provider", "workshop", "--model", "m"])
        .env("WORKSHOP_PI_API_KEY", "test-key")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();

    let mut send = async |v: Value| {
        let mut line = serde_json::to_vec(&v).unwrap();
        line.push(b'\n');
        stdin.write_all(&line).await.unwrap();
        stdin.flush().await.unwrap();
    };

    send(json!({ "id": "1", "type": "get_state" })).await;
    let line = stdout.next_line().await.unwrap().unwrap();
    let state: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(state["command"], "get_state");
    assert_eq!(state["success"], true);
    assert_eq!(state["data"]["model"]["contextWindow"], 64000);

    send(json!({ "id": "2", "type": "prompt", "message": "hi" })).await;
    let mut saw_delta = false;
    let mut saw_usage = false;
    while let Some(raw) = stdout.next_line().await.unwrap() {
        let frame: Value = serde_json::from_str(&raw).unwrap();
        if frame["assistantMessageEvent"]["type"] == "text_delta"
            && frame["assistantMessageEvent"]["delta"] == "rpc-hello"
        {
            saw_delta = true;
        }
        if frame["type"] == "turn_end" && frame["message"]["usage"]["input"].is_u64() {
            assert_eq!(frame["message"]["usage"]["input"], 80);
            assert_eq!(frame["message"]["usage"]["cacheRead"], 20);
            saw_usage = true;
        }
        if frame["type"] == "agent_settled" {
            break;
        }
    }
    assert!(saw_delta && saw_usage);

    send(json!({ "id": "3", "type": "compact", "instructions": "keep summary" })).await;
    let mut saw_compact_end = false;
    while let Some(raw) = stdout.next_line().await.unwrap() {
        let frame: Value = serde_json::from_str(&raw).unwrap();
        if frame["type"] == "compact_end" {
            assert!(frame["error"].is_null());
            assert!(frame["summary"].as_str().unwrap().contains("rpc compacted"));
            saw_compact_end = true;
        }
        if frame["type"] == "agent_settled" {
            break;
        }
    }
    assert!(saw_compact_end);

    send(json!({ "id": "4", "type": "shutdown" })).await;
    let status = child.wait().await.unwrap();
    assert!(status.success());
}
