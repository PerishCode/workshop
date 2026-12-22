use super::*;

const SCHEMA: &str = r#"{"type":"object","properties":{"name":{"type":"string"},"api_key":{"type":"string","writeOnly":true}},"required":["name","api_key"]}"#;
const PAYLOAD: &str = r#"{"name":"acme","api_key":"sk-top-secret-123"}"#;

fn text(out: &std::process::Output) -> (String, String) {
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn resolved(state: &std::path::Path, origin: &str) -> String {
    let work = run_ok(
        state,
        origin,
        &[],
        &[
            "group",
            "create",
            "--title",
            "Delivery",
            "--harness",
            "codex",
            "--model",
            "mock",
        ],
    );
    let gid = work["group"]["id"].as_str().unwrap();
    let created = run_ok(
        state,
        origin,
        &[],
        &[
            "interact", "create", "--title", "Need key", "--schema", SCHEMA, "--to", "operator",
            "--group", gid,
        ],
    );
    let id = created["interaction"]["id"].as_str().unwrap().to_string();
    run_ok(
        state,
        origin,
        &[],
        &["interact", "resolve", &id, "--payload", PAYLOAD],
    );
    id
}

#[test]
fn interact_get_redacts_and_exec_injects_blind_once() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let (_daemon, origin) = spawn_daemon(&state, free_port());
    let id = resolved(&state, &origin);
    let id = id.as_str();

    let secret = run_ok(
        &state,
        &origin,
        &[],
        &["interact", "get", id, "--path", "$.api_key"],
    );
    assert_eq!(secret, "[REDACTED]");
    let name = run_ok(
        &state,
        &origin,
        &[],
        &["interact", "get", id, "--path", "$.name"],
    );
    assert_eq!(name, "acme");
    let whole = run_ok(&state, &origin, &[], &["interact", "get", id]);
    assert_eq!(whole["api_key"], "[REDACTED]");

    let out = run_cmd(
        &state,
        &origin,
        &[],
        &[
            "interact",
            "exec",
            id,
            "--env",
            "SECRET=$.api_key",
            "--env",
            "NAME=$.name",
            "--stdin",
            "$.api_key",
            "--",
            "sh",
            "-c",
            "echo env=$SECRET name=$NAME; cat; echo; echo err=$SECRET >&2; test -n \"$SECRET\"",
        ],
    );
    let (stdout, stderr) = text(&out);
    assert!(out.status.success(), "{stdout} {stderr}");
    assert!(!stdout.contains("sk-top-secret-123"));
    assert!(!stderr.contains("sk-top-secret-123"));
    assert!(stdout.contains("env=[REDACTED] name=acme"));
    assert!(stdout.lines().any(|l| l == "[REDACTED]"));
    assert!(stderr.contains("err=[REDACTED]"));

    let again = run_cmd(
        &state,
        &origin,
        &[],
        &[
            "interact",
            "exec",
            id,
            "--env",
            "SECRET=$.api_key",
            "--",
            "true",
        ],
    );
    assert!(!again.status.success());
    assert!(text(&again).1.contains("410"));
}

#[test]
fn interact_exec_propagates_child_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let (_daemon, origin) = spawn_daemon(&state, free_port());
    let id = resolved(&state, &origin);
    let out = run_cmd(
        &state,
        &origin,
        &[],
        &[
            "interact", "exec", &id, "--env", "N=$.name", "--", "sh", "-c", "exit 7",
        ],
    );
    assert_eq!(out.status.code(), Some(7));
}
