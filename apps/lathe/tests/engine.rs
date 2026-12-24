use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use lathe::tools::bash;
use lathe::{Cancel, Config, EndState, Engine, HarnessEvent, ProviderConfig, WireApi};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::mpsc;

fn cfg(root: &std::path::Path, base_url: String) -> Config {
    let work = root.join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("a.txt"), "alpha\n").unwrap();
    Config {
        agent_id: "agent-1".into(),
        lease_id: "lease-1".into(),
        group_id: "group-1".into(),
        agent_name: "Runner".into(),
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
        worktree_branch: Some("main".into()),
        base_dir: root.join("state"),
        thread_ref: None,
        fork_from_thread: None,
        api_url: "http://127.0.0.1:1".into(),
        lease_token: "tok".into(),
        ca_cert: root.join("ca.pem"),
        context_limit: 128_000,
        max_output_tokens: 1024,
        compact_threshold: 0,
        safety_ratio: 0.8,
        max_retries: 1,
        stall_timeout: Duration::from_secs(5),
        cancel_grace: Duration::from_secs(1),
        tool_timeout: Duration::from_secs(5),
        spill_bytes: 16 * 1024,
        spill_lines: 300,
    }
}

async fn steer_handler(
    State(log): State<Arc<Mutex<Vec<Value>>>>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let round = {
        let mut guard = log.lock().unwrap();
        guard.push(body);
        guard.len()
    };
    let payload = if round == 1 {
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"t1\",\"function\":{\"name\":\"read_files\",\"arguments\":\"{\\\"path\\\":\\\"a.txt\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\ndata: [DONE]\n\n"
    } else {
        "data: {\"choices\":[{\"delta\":{\"content\":\"steered-ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n"
    };
    ([(header::CONTENT_TYPE, "text/event-stream")], payload)
}

#[tokio::test]
async fn steer_drains_atomically_at_tool_round_boundary() {
    let seen = Arc::new(Mutex::new(Vec::<Value>::new()));
    let app = Router::new()
        .route("/v1/chat/completions", post(steer_handler))
        .with_state(seen.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let config = cfg(dir.path(), format!("http://{addr}/v1"));
    let (tx, mut rx) = mpsc::unbounded_channel();
    let handle = Engine::spawn(config, tx).unwrap();
    handle.prompt("start").unwrap();
    let mut injected = false;
    while let Some(ev) = tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
    {
        if !injected && matches!(ev, HarnessEvent::ToolStarted { .. }) {
            handle.steer("URGENT_STEER_MSG").unwrap();
            injected = true;
        }
        if let HarnessEvent::TurnEnded { state, .. } = ev {
            assert_eq!(state, EndState::Completed);
            break;
        }
    }
    handle.stop().await;
    let bodies = seen.lock().unwrap();
    assert_eq!(bodies.len(), 2);
    let second_msgs = bodies[1]["messages"].to_string();
    assert!(second_msgs.contains("URGENT_STEER_MSG"));
}

#[cfg(unix)]
#[tokio::test]
async fn bash_cancel_kills_process_group_orphans() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("child.pid");
    let script = format!("sleep 30 & echo $! > {} && wait", pid_file.display());
    let cancel = Cancel::new();
    let trigger = cancel.clone();
    let pid_wait = pid_file.clone();
    tokio::spawn(async move {
        for _ in 0..40 {
            if pid_wait.is_file() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        trigger.trigger();
    });
    let (output, is_err) =
        bash::run_shell(dir.path(), &script, Duration::from_secs(15), &cancel).await;
    assert!(is_err);
    assert!(output.contains("cancelled"));
    let pid_raw = std::fs::read_to_string(&pid_file).unwrap();
    let child_pid: i32 = pid_raw.trim().parse().unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let alive = unsafe { libc::kill(child_pid, 0) } == 0;
    assert!(!alive, "grandchild pid {child_pid} leaked after cancel");
}
