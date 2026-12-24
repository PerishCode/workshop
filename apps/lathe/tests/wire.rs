use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use lathe::{Config, Effort, EndState, Engine, HarnessEvent, ProviderConfig, WireApi};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::mpsc;

fn base_config(root: &std::path::Path, base_url: String, wire_api: WireApi) -> Config {
    let work = root.join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("note.txt"), "hello world\nsecond line\n").unwrap();
    Config {
        agent_id: "agent-1".into(),
        lease_id: "lease-1".into(),
        group_id: "group-1".into(),
        agent_name: "Tester".into(),
        tags: vec!["worker".into()],
        template_hint: None,
        model: "test-model".into(),
        effort: Some(Effort::Low),
        provider: ProviderConfig {
            base_url,
            wire_api,
            api_key: "sk-test-key".into(),
        },
        system_prompt: "You are a concise test assistant.".into(),
        cwd: work.clone(),
        repo_root: None,
        worktree_root: Some(work),
        worktree_branch: Some("feat/test".into()),
        base_dir: root.join("state"),
        thread_ref: None,
        fork_from_thread: None,
        api_url: "http://127.0.0.1:1".into(),
        lease_token: "lease-tok".into(),
        ca_cert: root.join("missing.pem"),
        context_limit: 128_000,
        max_output_tokens: 4096,
        compact_threshold: 0,
        safety_ratio: 0.8,
        max_retries: 2,
        stall_timeout: Duration::from_secs(5),
        cancel_grace: Duration::from_secs(2),
        tool_timeout: Duration::from_secs(5),
        spill_bytes: 16 * 1024,
        spill_lines: 300,
    }
}

fn sse_response(chunks: Vec<String>) -> impl IntoResponse {
    let body = chunks.concat();
    (
        [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
        body,
    )
}

#[derive(Default)]
struct Capture {
    calls: usize,
    bodies: Vec<Value>,
    headers: Vec<(String, String)>,
}

async fn start_server(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    format!("http://{addr}/v1")
}

async fn drain_turn(rx: &mut mpsc::UnboundedReceiver<HarnessEvent>) -> Vec<HarnessEvent> {
    let mut out = Vec::new();
    while let Some(ev) = tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
    {
        let done = matches!(ev, HarnessEvent::TurnEnded { .. });
        out.push(ev);
        if done {
            break;
        }
    }
    out
}

fn assert_tool_names_sorted(body: &Value, nested: bool) {
    let tools = body["tools"].as_array().unwrap();
    let names: Vec<&str> = tools
        .iter()
        .map(|t| {
            if nested {
                t["function"]["name"].as_str().unwrap()
            } else {
                t["name"].as_str().unwrap()
            }
        })
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

async fn chat_handler(
    State(st): State<Arc<Mutex<Capture>>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let mut guard = st.lock().unwrap();
    guard.calls += 1;
    let round = guard.calls;
    guard.bodies.push(body);
    if let Some(auth) = headers.get("authorization").and_then(|v| v.to_str().ok()) {
        guard.headers.push(("authorization".into(), auth.into()));
    }
    if round == 1 {
        sse_response(vec![
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think \"}}]}\n\n".into(),
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"read_\",\"arguments\":\"{\\\"path\\\":\"}}]}}]}\n\n".into(),
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"files\",\"arguments\":\"\\\"note.txt\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n".into(),
            "data: {\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":20,\"prompt_tokens_details\":{\"cached_tokens\":40},\"total_tokens\":120}}\n\n".into(),
            "data: [DONE]\n\n".into(),
        ])
    } else {
        sse_response(vec![
            "data: {\"choices\":[{\"delta\":{\"content\":\"done: hello\"},\"finish_reason\":\"stop\"}]}\n\n".into(),
            "data: {\"usage\":{\"prompt_tokens\":150,\"completion_tokens\":10,\"prompt_cache_hit_tokens\":200,\"total_tokens\":160}}\n\n".into(),
            "data: [DONE]\n\n".into(),
        ])
    }
}

async fn responses_handler(
    State(st): State<Arc<Mutex<Capture>>>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let mut guard = st.lock().unwrap();
    guard.calls += 1;
    let round = guard.calls;
    guard.bodies.push(body);
    if round == 1 {
        sse_response(vec![
            "event: response.reasoning_summary_text.delta\ndata: {\"delta\":\"planning\"}\n\n".into(),
            "event: response.output_item.added\ndata: {\"item\":{\"id\":\"it1\",\"type\":\"function_call\",\"call_id\":\"rc1\",\"name\":\"read_files\",\"arguments\":\"\"}}\n\n".into(),
            "event: response.function_call_arguments.delta\ndata: {\"item_id\":\"it1\",\"delta\":\"{\\\"path\\\":\\\"note.txt\\\"}\"}\n\n".into(),
            "event: response.output_item.done\ndata: {\"item\":{\"id\":\"it1\",\"type\":\"function_call\",\"call_id\":\"rc1\",\"name\":\"read_files\",\"arguments\":\"{\\\"path\\\":\\\"note.txt\\\"}\"}}\n\n".into(),
            "event: response.completed\ndata: {\"response\":{\"usage\":{\"input_tokens\":80,\"output_tokens\":15,\"input_tokens_details\":{\"cached_tokens\":30},\"total_tokens\":95}}}\n\n".into(),
        ])
    } else {
        sse_response(vec![
            "event: response.output_text.delta\ndata: {\"delta\":\"responses-ok\"}\n\n".into(),
            "event: response.completed\ndata: {\"response\":{\"usage\":{\"input_tokens\":120,\"output_tokens\":8,\"input_tokens_details\":{\"cached_tokens\":80},\"total_tokens\":128}}}\n\n".into(),
        ])
    }
}

async fn anthropic_handler(
    State(st): State<Arc<Mutex<Capture>>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let mut guard = st.lock().unwrap();
    guard.calls += 1;
    let round = guard.calls;
    guard.bodies.push(body);
    if let Some(ver) = headers
        .get("anthropic-version")
        .and_then(|v| v.to_str().ok())
    {
        guard.headers.push(("anthropic-version".into(), ver.into()));
    }
    if let Some(key) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        guard.headers.push(("x-api-key".into(), key.into()));
    }
    if round == 1 {
        sse_response(vec![
            "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":10,\"cache_read_input_tokens\":50,\"cache_creation_input_tokens\":40,\"output_tokens\":2}}}\n\n".into(),
            "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\"}}\n\n".into(),
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"ponder\"}}\n\n".into(),
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n".into(),
            "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"tool_use\",\"id\":\"tu1\",\"name\":\"read_files\",\"input\":{}}}\n\n".into(),
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"path\\\":\\\"note.txt\\\"}\"}}\n\n".into(),
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}\n\n".into(),
            "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":25}}\n\n".into(),
            "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n".into(),
        ])
    } else {
        sse_response(vec![
            "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":5,\"cache_read_input_tokens\":90,\"cache_creation_input_tokens\":5,\"output_tokens\":1}}}\n\n".into(),
            "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n".into(),
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"anth-ok\"}}\n\n".into(),
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n".into(),
            "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":12}}\n\n".into(),
            "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n".into(),
        ])
    }
}

#[tokio::test]
async fn chat_dialect_streams_reasoning_tools_and_usage() {
    let state = Arc::new(Mutex::new(Capture::default()));
    let app = Router::new()
        .route("/v1/chat/completions", post(chat_handler))
        .with_state(state.clone());
    let base = start_server(app).await;
    let dir = tempfile::tempdir().unwrap();
    let cfg = base_config(dir.path(), base, WireApi::Chat);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let handle = Engine::spawn(cfg, tx).unwrap();
    handle.prompt("read note").unwrap();
    let events = drain_turn(&mut rx).await;
    handle.stop().await;

    assert!(
        events
            .iter()
            .any(|e| matches!(e, HarnessEvent::Reasoning(t) if t == "think "))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, HarnessEvent::Delta(t) if t == "done: hello"))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, HarnessEvent::ToolStarted { name, .. } if name == "read_files"))
    );
    assert!(events.iter().any(|e| matches!(
        e,
        HarnessEvent::TurnEnded {
            state: EndState::Completed,
            ..
        }
    )));
    let last_usage = events
        .iter()
        .rev()
        .find_map(|e| match e {
            HarnessEvent::Usage(u) => Some(u),
            _ => None,
        })
        .unwrap();
    assert!(last_usage.cached <= last_usage.input);
    assert_eq!(last_usage.output, 30);

    let captured = state.lock().unwrap();
    assert_eq!(captured.calls, 2);
    assert_eq!(captured.bodies[0]["stream_options"]["include_usage"], true);
    assert_tool_names_sorted(&captured.bodies[0], true);
    assert_eq!(captured.headers[0].1, "Bearer sk-test-key");
}

#[tokio::test]
async fn responses_dialect_streams_reasoning_tools_and_usage() {
    let state = Arc::new(Mutex::new(Capture::default()));
    let app = Router::new()
        .route("/v1/responses", post(responses_handler))
        .with_state(state.clone());
    let base = start_server(app).await;
    let dir = tempfile::tempdir().unwrap();
    let cfg = base_config(dir.path(), base, WireApi::Responses);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let handle = Engine::spawn(cfg, tx).unwrap();
    handle.prompt("read").unwrap();
    let events = drain_turn(&mut rx).await;
    handle.stop().await;

    assert!(
        events
            .iter()
            .any(|e| matches!(e, HarnessEvent::Reasoning(t) if t == "planning"))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, HarnessEvent::Delta(t) if t == "responses-ok"))
    );
    assert!(events.iter().any(|e| matches!(
        e,
        HarnessEvent::TurnEnded {
            state: EndState::Completed,
            ..
        }
    )));
    let usage = events
        .iter()
        .rev()
        .find_map(|e| match e {
            HarnessEvent::Usage(u) => Some(u),
            _ => None,
        })
        .unwrap();
    assert_eq!(usage.input, 200);
    assert_eq!(usage.cached, 110);
    assert_eq!(usage.output, 23);
    assert!(usage.cached <= usage.input);
    let captured = state.lock().unwrap();
    assert_eq!(captured.calls, 2);
    assert_tool_names_sorted(&captured.bodies[0], false);
}

#[tokio::test]
async fn anthropic_dialect_sets_cache_control_and_normalizes_usage() {
    let state = Arc::new(Mutex::new(Capture::default()));
    let app = Router::new()
        .route("/v1/messages", post(anthropic_handler))
        .with_state(state.clone());
    let base = start_server(app).await;
    let dir = tempfile::tempdir().unwrap();
    let cfg = base_config(dir.path(), base, WireApi::Anthropic);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let handle = Engine::spawn(cfg, tx).unwrap();
    handle.prompt("read").unwrap();
    let events = drain_turn(&mut rx).await;
    handle.stop().await;

    assert!(
        events
            .iter()
            .any(|e| matches!(e, HarnessEvent::Reasoning(t) if t == "ponder"))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, HarnessEvent::Delta(t) if t == "anth-ok"))
    );
    let usage = events
        .iter()
        .rev()
        .find_map(|e| match e {
            HarnessEvent::Usage(u) => Some(u),
            _ => None,
        })
        .unwrap();
    assert_eq!(usage.input, 200);
    assert_eq!(usage.cached, 140);
    assert_eq!(usage.output, 37);
    assert!(usage.cached <= usage.input);

    let captured = state.lock().unwrap();
    let body = &captured.bodies[0];
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
    let tools = body["tools"].as_array().unwrap();
    assert_eq!(tools.last().unwrap()["cache_control"]["type"], "ephemeral");
    assert_tool_names_sorted(body, false);
    assert!(
        captured
            .headers
            .iter()
            .any(|(k, v)| k == "anthropic-version" && v == "2023-06-01")
    );
    assert!(
        captured
            .headers
            .iter()
            .any(|(k, v)| k == "x-api-key" && v == "sk-test-key")
    );
}
