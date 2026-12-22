use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    process::{Child, Command, Stdio},
};

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn spawn_daemon(state: &std::path::Path, port: u16) -> (Process, String) {
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_workshop")).with_file_name("workshopd");
    let mut child = Command::new(exe)
        .env("WORKSHOP_RUNTIME_MODE", "stub")
        .env_remove("WORKSHOP_WEB_DIR")
        .arg("--state-dir")
        .arg(state)
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut origin = String::new();
    reader.read_line(&mut origin).unwrap();
    std::thread::spawn(move || {
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            line.clear();
        }
    });
    (Process(child), origin.trim().to_string())
}

fn run_cmd(
    state: &std::path::Path,
    origin: &str,
    envs: &[(&str, &str)],
    args: &[&str],
) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshop"));
    cmd.env_remove("WORKSHOP_CA_CERT")
        .env_remove("WORKSHOP_LEASE_TOKEN")
        .env_remove("WORKSHOP_API_URL")
        .env_remove("WORKSHOP_STATE_DIR")
        .env_remove("WORKSHOP_GROUP_ID")
        .env_remove("WORKSHOP_AGENT_ID");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.arg("--state-dir")
        .arg(state)
        .arg("--api-url")
        .arg(origin)
        .arg("--json")
        .args(args)
        .output()
        .unwrap()
}

fn ok_json(state: &std::path::Path, origin: &str, envs: &[(&str, &str)], args: &[&str]) -> Value {
    let out = run_cmd(state, origin, envs, args);
    assert!(
        out.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn provider_and_template_binding_cli() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let state = root.join("state");
    fs::create_dir_all(&state).unwrap();
    let port = free_port();
    let (_daemon, origin) = spawn_daemon(&state, port);
    let key_env = [("TEST_CLI_PROVIDER_KEY", "test-key-initial-1234")];

    let created = ok_json(
        &state,
        &origin,
        &key_env,
        &[
            "provider",
            "create",
            "--name",
            "relay",
            "--base-url",
            "https://relay.example/v1",
            "--wire-api",
            "chat",
            "--api-key-env",
            "TEST_CLI_PROVIDER_KEY",
        ],
    );
    let pid = created["provider"]["id"].as_str().unwrap().to_string();
    assert_eq!(created["provider"]["api_key_hint"], "tes…1234");
    assert!(!created.to_string().contains("test-key-initial-1234"));

    let listed = ok_json(&state, &origin, &[], &["provider", "list"]);
    assert_eq!(listed["providers"].as_array().unwrap().len(), 1);
    assert!(!listed.to_string().contains("test-key-initial-1234"));

    let updated = ok_json(
        &state,
        &origin,
        &[],
        &[
            "provider",
            "update",
            "--provider",
            "relay",
            "--api-key",
            "test-key-updated-5678",
        ],
    );
    assert_eq!(updated["provider"]["api_key_hint"], "tes…5678");

    let tpl = ok_json(
        &state,
        &origin,
        &[],
        &[
            "template",
            "create",
            "--name",
            "codex-relay",
            "--harness",
            "codex",
            "--model",
            "gpt-5",
            "--provider",
            "relay",
        ],
    );
    assert_eq!(tpl["template"]["provider_id"], pid);

    let preserved = ok_json(
        &state,
        &origin,
        &[],
        &[
            "template",
            "update",
            "--template",
            "codex-relay",
            "--effort",
            "high",
        ],
    );
    assert_eq!(preserved["template"]["provider_id"], pid);
    assert_eq!(preserved["template"]["effort"], "high");

    let blocked = run_cmd(
        &state,
        &origin,
        &[],
        &["provider", "delete", "--provider", "relay"],
    );
    assert!(!blocked.status.success());

    let cleared = ok_json(
        &state,
        &origin,
        &[],
        &[
            "template",
            "update",
            "--template",
            "codex-relay",
            "--clear-provider",
        ],
    );
    assert_eq!(cleared["template"]["provider_id"], Value::Null);

    ok_json(
        &state,
        &origin,
        &[],
        &["template", "delete", "--template", "codex-relay"],
    );
    let deleted = ok_json(
        &state,
        &origin,
        &[],
        &["provider", "delete", "--provider", "relay"],
    );
    assert_eq!(deleted["deleted"], true);
}
