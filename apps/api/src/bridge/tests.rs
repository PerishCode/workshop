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
