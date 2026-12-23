use super::*;
use axum::body::to_bytes;

#[tokio::test]
async fn io_error_preserves_detail_in_failure() {
    let failure = Failure::from(io::Error::new(
        io::ErrorKind::BrokenPipe,
        "runtime host disconnected",
    ));
    let response = failure.into_response();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let parsed: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(parsed, json!({ "error": "runtime host disconnected" }));
}

#[test]
fn compose_context_injects_feedback_primer_and_strips_fork_marker() {
    assert_eq!(compose_context(None, false, &HierarchyHint::None), None);
    assert_eq!(
        compose_context(Some("  Stay sharp.  "), false, &HierarchyHint::None),
        Some("Stay sharp.".into())
    );
    let solo = compose_context(None, true, &HierarchyHint::None).unwrap();
    assert!(solo.contains("workshop report --kind context|tool|gap|friction"));
    let merged = compose_context(Some("Own backend."), true, &HierarchyHint::None).unwrap();
    assert!(merged.starts_with(FEEDBACK_PRIMER));
    assert!(merged.ends_with(" Own backend."));
    assert_eq!(
        compose_context(
            Some("<workshop-fork-thread>/tmp/a.jsonl</workshop-fork-thread>"),
            false,
            &HierarchyHint::None
        ),
        None
    );
    let stripped = compose_context(
        Some("Boundary.\n<workshop-fork-thread>thr-1</workshop-fork-thread>"),
        false,
        &HierarchyHint::None,
    )
    .unwrap();
    assert_eq!(stripped, "Boundary.");
    assert_eq!(
        fork_thread(Some(
            "Boundary.\n<workshop-fork-thread>thr-1</workshop-fork-thread>"
        ))
        .as_deref(),
        Some("thr-1")
    );
    assert_eq!(
        fork_thread(Some(
            "Boundary.\n<workshop-fork-thread></workshop-fork-thread>"
        )),
        None
    );
}

#[test]
fn next_gen_socket_increments_past_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        host::next_gen_socket(dir.path()),
        dir.path().join("runtime-g1.sock")
    );
    fs::write(dir.path().join("runtime-g1.sock"), "").unwrap();
    fs::write(dir.path().join("runtime-g3.lock"), "").unwrap();
    assert_eq!(
        host::next_gen_socket(dir.path()),
        dir.path().join("runtime-g4.sock")
    );
}

#[test]
fn rolling_handoff_round_trips_and_consumes_once() {
    let dir = tempfile::tempdir().unwrap();
    let aid = AgentId::new();
    let handoff = host::RollingHandoff {
        active_socket: dir.path().join("runtime-g2.sock"),
        active_last_seq: 0,
        draining_socket: dir.path().join("runtime-g1.sock"),
        draining_last_seq: 42,
        draining_agents: vec![aid],
    };
    host::save_rolling(dir.path(), &handoff).unwrap();
    assert_eq!(host::take_rolling(dir.path()), Some(handoff));
    assert_eq!(host::take_rolling(dir.path()), None);
}

#[tokio::test]
async fn pump_persists_ops_summary_and_stdout_bytes_when_turn_finishes() {
    use crate::bridge::log::tests::{seed_started_turn, test_app};
    use workshop_runtime::RuntimeEvent as Event;

    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let (agent_id, lease_id) = seed_started_turn(&app);
    let ts = |state| Event::TurnState {
        agent_id,
        lease_id,
        state,
    };
    let tl = |name, path| Event::Tool {
        lease_id,
        item: json!({"name": name, "path": path}),
    };
    let out = |tool: &str, stdout_bytes| Event::ToolOutput {
        lease_id,
        tool: tool.into(),
        stdout_bytes,
    };
    for ev in [
        ts(TurnState::Started),
        tl("read_file", "a.rs"),
        out("read_file", 120),
        tl("read_file", "b.rs"),
        out("read_file", 380),
        tl("edit_file", "c.rs"),
        Event::DelegationBlocked {
            lease_id,
            tool: "invoke_subagent".into(),
        },
        ts(TurnState::Completed),
    ] {
        crate::pump::process(&app, ev).await;
    }
    let db = app.db.lock().await;
    let turn = db.latest_turn(lease_id).unwrap().unwrap();
    assert_eq!(turn.state, TurnState::Completed);
    assert!(turn.ended_at.is_some());
    assert_eq!(turn.stdout_bytes, 500);
    assert_eq!(turn.tool_outputs.len(), 2);
    assert_eq!(turn.tool_outputs[0].tool, "read_file");
    assert_eq!(turn.tool_outputs[1].stdout_bytes, 380);
    let summary = turn.ops_summary.unwrap();
    assert_eq!((summary.total_ops, summary.edit_ops), (3, 1));
    assert_eq!((summary.streaks[0].ops, summary.streaks[1].ops), (2, 1));
    drop(db);
    for ev in [
        ts(TurnState::Started),
        Event::Tool {
            lease_id,
            item: json!({"name": "run_command", "command": "cargo test"}),
        },
        out("run_command", 2048),
        Event::Exited {
            lease_id,
            agent_id,
            stderr: "boom".into(),
        },
    ] {
        crate::pump::process(&app, ev).await;
    }
    let db = app.db.lock().await;
    let retired = db.latest_turn(lease_id).unwrap().unwrap();
    assert_eq!(retired.state, TurnState::Failed);
    assert_eq!(retired.error.as_deref(), Some("boom"));
    assert_eq!(retired.stdout_bytes, 2048);
    assert_eq!(retired.ops_summary.unwrap().total_ops, 1);
}
