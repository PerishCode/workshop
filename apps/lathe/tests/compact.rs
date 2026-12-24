use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use lathe::{Config, EndState, Engine, HarnessEvent, ProviderConfig, WireApi};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::mpsc;

fn cfg(root: &std::path::Path, base_url: String, threshold: u64) -> Config {
    let work = root.join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("note.txt"), format!("data {}\n", "z".repeat(400))).unwrap();
    Config {
        agent_id: "agent-1".into(),
        lease_id: "lease-1".into(),
        group_id: "group-1".into(),
        agent_name: "Compactor".into(),
        tags: vec!["worker".into()],
        template_hint: None,
        model: "m".into(),
        effort: None,
        provider: ProviderConfig {
            base_url,
            wire_api: WireApi::Chat,
            api_key: "k".into(),
        },
        system_prompt: "sys".into(),
        cwd: work.clone(),
        repo_root: None,
        worktree_root: Some(work),
        worktree_branch: Some("feat/compact".into()),
        base_dir: root.join("state"),
        thread_ref: None,
        fork_from_thread: None,
        api_url: "http://127.0.0.1:1".into(),
        lease_token: "tok".into(),
        ca_cert: root.join("ca.pem"),
        context_limit: 2000,
        max_output_tokens: 1024,
        compact_threshold: threshold,
        safety_ratio: 0.8,
        max_retries: 1,
        stall_timeout: Duration::from_secs(5),
        cancel_grace: Duration::from_secs(1),
        tool_timeout: Duration::from_secs(5),
        spill_bytes: 16 * 1024,
        spill_lines: 300,
    }
}

async fn start_server(app: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}/v1")
}

fn sse_text(text: &str, input_tokens: u64) -> impl IntoResponse {
    let payload = format!(
        "data: {{\"choices\":[{{\"delta\":{{\"content\":\"{text}\"}},\"finish_reason\":\"stop\"}}]}}\n\ndata: {{\"choices\":[],\"usage\":{{\"prompt_tokens\":{input_tokens},\"completion_tokens\":10,\"total_tokens\":{}}}}}\n\ndata: [DONE]\n\n",
        input_tokens + 10
    );
    ([(header::CONTENT_TYPE, "text/event-stream")], payload)
}

async fn slash_handler(
    State(log): State<Arc<Mutex<Vec<Value>>>>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let is_compact = body["messages"]
        .to_string()
        .contains("Summarize the conversation transcript");
    log.lock().unwrap().push(body);
    if is_compact {
        sse_text(
            "<CONTEXT_SUMMARY>Preserved XYZ and TaskId:01a2a6ea-8391-714a-86d8-d4f4d953d162</CONTEXT_SUMMARY>",
            40,
        )
    } else {
        sse_text("ordinary-reply", 800)
    }
}

async fn wait_turn(rx: &mut mpsc::UnboundedReceiver<HarnessEvent>) -> Vec<HarnessEvent> {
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

#[tokio::test]
async fn slash_compact_intercepts_and_writes_checkpoint_and_reduces_usage() {
    let log = Arc::new(Mutex::new(Vec::<Value>::new()));
    let app = Router::new()
        .route("/v1/chat/completions", post(slash_handler))
        .with_state(log.clone());
    let base_url = start_server(app).await;
    let dir = tempfile::tempdir().unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let handle = Engine::spawn(cfg(dir.path(), base_url, 0), tx).unwrap();
    let thread_ref = handle.thread_ref.clone();

    handle
        .prompt(format!(
            "TaskId:01a2a6ea-8391-714a-86d8-d4f4d953d162 {}",
            "word ".repeat(300)
        ))
        .unwrap();
    let _ = wait_turn(&mut rx).await;

    handle.prompt("/compact Preserve XYZ").unwrap();
    let events = wait_turn(&mut rx).await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, HarnessEvent::CompactStarted { manual: true }))
    );
    let mut saw_reduced = false;
    for ev in &events {
        if let HarnessEvent::CompactFinished {
            summary,
            pre_tokens,
            post_tokens,
            error,
            ..
        } = ev
        {
            assert!(error.is_none());
            assert!(summary.contains("Preserved XYZ"));
            assert!(post_tokens < pre_tokens);
        }
        if let HarnessEvent::Usage(u) = ev {
            assert!(u.context_used < 200);
            saw_reduced = true;
        }
    }
    assert!(saw_reduced);
    assert!(events.iter().any(|e| matches!(
        e,
        HarnessEvent::TurnEnded {
            state: EndState::Completed,
            ..
        }
    )));
    handle.stop().await;

    let requests = log.lock().unwrap();
    assert_eq!(requests.len(), 2);
    let compact_req = requests[1]["messages"].to_string();
    assert!(compact_req.contains("Preserve XYZ"));
    assert!(compact_req.contains("Summarize the conversation transcript"));
    assert!(!compact_req.contains("/compact Preserve XYZ"));

    let disk = std::fs::read_to_string(&thread_ref).unwrap();
    assert!(disk.contains("\"type\":\"compaction\""));
}

#[tokio::test]
async fn rpc_compact_handle_writes_checkpoint() {
    let log = Arc::new(Mutex::new(Vec::<Value>::new()));
    let app = Router::new()
        .route("/v1/chat/completions", post(slash_handler))
        .with_state(log.clone());
    let base_url = start_server(app).await;
    let dir = tempfile::tempdir().unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let handle = Engine::spawn(cfg(dir.path(), base_url, 0), tx).unwrap();

    handle.prompt("working on deadbeef1234").unwrap();
    let _ = wait_turn(&mut rx).await;

    handle.compact("Keep commit SHAs").unwrap();
    let events = wait_turn(&mut rx).await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, HarnessEvent::CompactStarted { manual: true }))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, HarnessEvent::CompactFinished { error: None, .. }))
    );
    handle.stop().await;

    let reqs = log.lock().unwrap();
    assert!(reqs[1]["messages"].to_string().contains("Keep commit SHAs"));
}

async fn auto_handler(
    State(log): State<Arc<Mutex<Vec<Value>>>>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let text = body["messages"].to_string();
    let is_compact = text.contains("Summarize the conversation transcript");
    let count = {
        let mut g = log.lock().unwrap();
        g.push(body);
        g.len()
    };
    let payload = if is_compact {
        "<CONTEXT_SUMMARY>auto compacted mid loop</CONTEXT_SUMMARY>".to_string()
    } else if count == 1 {
        "warm-up-reply".to_string()
    } else if count == 2 {
        "second-warm-up".to_string()
    } else if count == 3 {
        let tool = "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_mid\",\"function\":{\"name\":\"read_files\",\"arguments\":\"{\\\"path\\\":\\\"note.txt\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":1700,\"completion_tokens\":20,\"total_tokens\":1720}}\n\ndata: [DONE]\n\n";
        return (
            [(header::CONTENT_TYPE, "text/event-stream")],
            tool.to_string(),
        );
    } else {
        "after-auto-compact".to_string()
    };
    let sse = format!(
        "data: {{\"choices\":[{{\"delta\":{{\"content\":\"{payload}\"}},\"finish_reason\":\"stop\"}}]}}\n\ndata: {{\"choices\":[],\"usage\":{{\"prompt_tokens\":60,\"completion_tokens\":5,\"total_tokens\":65}}}}\n\ndata: [DONE]\n\n"
    );
    ([(header::CONTENT_TYPE, "text/event-stream")], sse)
}

#[tokio::test]
async fn mid_tool_loop_auto_compact_preserves_tool_pairing() {
    let log = Arc::new(Mutex::new(Vec::<Value>::new()));
    let app = Router::new()
        .route("/v1/chat/completions", post(auto_handler))
        .with_state(log.clone());
    let base_url = start_server(app).await;
    let dir = tempfile::tempdir().unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let handle = Engine::spawn(cfg(dir.path(), base_url, 1200), tx).unwrap();

    handle.prompt("turn one").unwrap();
    let _ = wait_turn(&mut rx).await;
    handle.prompt("turn two").unwrap();
    let _ = wait_turn(&mut rx).await;
    handle.prompt("inspect note.txt").unwrap();
    let events = wait_turn(&mut rx).await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, HarnessEvent::CompactStarted { manual: false }))
    );
    assert!(events.iter().any(|e| matches!(
        e,
        HarnessEvent::TurnEnded {
            state: EndState::Completed,
            ..
        }
    )));
    handle.stop().await;

    let reqs = log.lock().unwrap();
    assert!(reqs.len() >= 5);
    let last_msgs = reqs.last().unwrap()["messages"].as_array().unwrap();
    let has_tool = last_msgs.iter().any(|m| m["role"] == "tool");
    let has_call = last_msgs
        .iter()
        .any(|m| m["tool_calls"].is_array() && !m["tool_calls"].as_array().unwrap().is_empty());
    assert!(has_tool && has_call);
}
