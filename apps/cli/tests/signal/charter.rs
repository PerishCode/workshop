use super::cli::{last, run_cmd, run_ok, spawn_http};
use serde_json::Value;

const GROUP: &str = "11111111-1111-4111-8111-111111111111";

#[test]
fn charter_show_and_set_send_expected_requests() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, log) = spawn_http(dir.path());
    run_ok(dir.path(), &origin, &[], &["charter", "show"]);
    assert_eq!(last(&log).0, "GET /api/v1/charter");
    run_ok(
        dir.path(),
        &origin,
        &[],
        &["charter", "set", "--body", "charter text"],
    );
    let (line, body) = last(&log);
    assert_eq!(line, "PATCH /api/v1/charter");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        serde_json::json!({"body": "charter text"})
    );
    let path = dir.path().join("charter.txt");
    std::fs::write(&path, "file text").unwrap();
    run_ok(
        dir.path(),
        &origin,
        &[],
        &["charter", "set", "--body-file", path.to_str().unwrap()],
    );
    assert_eq!(
        serde_json::from_str::<Value>(&last(&log).1).unwrap(),
        serde_json::json!({"body": "file text"})
    );
}

#[test]
fn group_update_and_prompt_preserve_wire_contract() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, log) = spawn_http(dir.path());
    run_ok(
        dir.path(),
        &origin,
        &[],
        &[
            "group", "update", "--group", GROUP, "--scope", "scope", "--bylaws", "rules",
        ],
    );
    let (line, body) = last(&log);
    assert_eq!(line, format!("PATCH /api/v1/groups/{GROUP}"));
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"scope": "scope", "bylaws": "rules"})
    );
    let path = dir.path().join("bylaws.txt");
    std::fs::write(&path, "file rules").unwrap();
    run_ok(
        dir.path(),
        &origin,
        &[],
        &[
            "group",
            "update",
            "--group",
            GROUP,
            "--bylaws-file",
            path.to_str().unwrap(),
        ],
    );
    assert_eq!(
        serde_json::from_str::<Value>(&last(&log).1).unwrap(),
        serde_json::json!({"bylaws": "file rules"})
    );
    run_ok(dir.path(), &origin, &[], &["group", "prompt", GROUP]);
    assert_eq!(last(&log).0, format!("GET /api/v1/groups/{GROUP}/prompt"));
    run_ok(
        dir.path(),
        &origin,
        &[],
        &["group", "prompt", "--group", GROUP, "--role", "worker"],
    );
    assert_eq!(
        last(&log).0,
        format!("GET /api/v1/groups/{GROUP}/prompt?role=worker")
    );
}

#[test]
fn charter_and_prompt_validate_conflicts() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, _) = spawn_http(dir.path());
    let missing = run_cmd(dir.path(), &origin, &[], &["charter", "set"]);
    assert!(!missing.status.success());
    let both = run_cmd(
        dir.path(),
        &origin,
        &[],
        &["group", "prompt", GROUP, "--group", GROUP],
    );
    assert!(!both.status.success());
}

#[test]
fn group_fork_and_spinout_wire_contract() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, log) = spawn_http(dir.path());
    let src = "22222222-2222-4222-8222-222222222222";
    run_ok(
        dir.path(),
        &origin,
        &[],
        &[
            "group",
            "create",
            "--title",
            "Strike",
            "--fork-from",
            src,
            "--prompt",
            "Ship fix",
        ],
    );
    let (line, body) = last(&log);
    assert_eq!(line, "POST /api/v1/groups");
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["title"], "Strike");
    assert_eq!(body["fork_from_agent_id"], src);
    assert_eq!(body["prompt"], "Ship fix");
    assert!(body.get("wake").is_none());

    run_ok(
        dir.path(),
        &origin,
        &[],
        &[
            "group",
            "spinout",
            "--title",
            "Quiet",
            "--fork-from",
            src,
            "--no-wake",
        ],
    );
    let (line, body) = last(&log);
    assert_eq!(line, "POST /api/v1/groups");
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["fork_from_agent_id"], src);
    assert_eq!(body["wake"], false);
}
