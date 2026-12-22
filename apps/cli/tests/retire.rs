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
fn cli_retire_list_and_history() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).unwrap();
    let (_daemon, origin) = spawn_daemon(&state, free_port());

    let created = ok_json(
        &state,
        &origin,
        &[],
        &[
            "group",
            "create",
            "--title",
            "Retire",
            "--harness",
            "codex",
            "--model",
            "mock",
        ],
    );
    let gid = created["group"]["id"].as_str().unwrap();
    let leader_token = created["lease_token"].as_str().unwrap();
    let leader_env = [
        ("WORKSHOP_GROUP_ID", gid),
        ("WORKSHOP_LEASE_TOKEN", leader_token),
    ];

    let w1 = ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "agent",
            "spawn",
            "--name",
            "WorkerA",
            "--harness",
            "codex",
            "--model",
            "mock",
            "--task-kind",
            "implement",
        ],
    );
    let w1_id = w1["agent"]["id"].as_str().unwrap();

    ok_json(
        &state,
        &origin,
        &[("WORKSHOP_GROUP_ID", gid)],
        &["agent", "prompt", "--agent", "WorkerA", "--text", "first"],
    );

    let retired = ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "agent", "retire", "--agent", "WorkerA", "--reason", "handoff",
        ],
    );
    assert_eq!(retired["retired"], true);
    assert_eq!(retired["agent"]["retire_reason"], "handoff");

    let active_only = ok_json(
        &state,
        &origin,
        &[("WORKSHOP_GROUP_ID", gid)],
        &["agent", "list"],
    );
    assert_eq!(active_only["agents"].as_array().unwrap().len(), 1);

    let retired_only = ok_json(
        &state,
        &origin,
        &[("WORKSHOP_GROUP_ID", gid)],
        &["agent", "list", "--retired"],
    );
    assert_eq!(retired_only["agents"].as_array().unwrap().len(), 1);
    assert_eq!(retired_only["agents"][0]["id"], w1_id);

    let w1_hist = ok_json(
        &state,
        &origin,
        &[("WORKSHOP_GROUP_ID", gid)],
        &["agent", "history", "--agent", "WorkerA", "--limit", "10"],
    );
    assert_eq!(w1_hist["agent"]["id"], w1_id);
    assert_eq!(w1_hist["turns"].as_array().unwrap().len(), 1);
    assert_eq!(w1_hist["turns"][0]["prompt"], "first");
    assert_eq!(w1_hist["leases"].as_array().unwrap().len(), 1);

    let w2 = ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "agent",
            "spawn",
            "--name",
            "WorkerA",
            "--harness",
            "codex",
            "--model",
            "mock",
            "--task-kind",
            "implement",
        ],
    );
    let w2_id = w2["agent"]["id"].as_str().unwrap();
    assert_ne!(w2_id, w1_id);

    let w2_hist = ok_json(
        &state,
        &origin,
        &[("WORKSHOP_GROUP_ID", gid)],
        &["agent", "history", "--agent", "WorkerA"],
    );
    assert_eq!(w2_hist["agent"]["id"], w2_id);

    let w1_by_uuid = ok_json(
        &state,
        &origin,
        &[("WORKSHOP_GROUP_ID", gid)],
        &["agent", "history", "--agent", w1_id],
    );
    assert_eq!(w1_by_uuid["agent"]["id"], w1_id);

    let stopped = ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "agent", "stop", "--agent", "WorkerA", "--retire", "--reason", "done",
        ],
    );
    assert_eq!(stopped["stopped"], true);
    assert_eq!(stopped["retired"], true);

    let all = ok_json(
        &state,
        &origin,
        &[("WORKSHOP_GROUP_ID", gid)],
        &["agent", "list", "--all"],
    );
    assert_eq!(all["agents"].as_array().unwrap().len(), 3);

    let ambiguous = run_cmd(
        &state,
        &origin,
        &[("WORKSHOP_GROUP_ID", gid)],
        &["agent", "history", "--agent", "WorkerA"],
    );
    assert!(!ambiguous.status.success());
}

#[test]
fn cli_group_reorder_retire_list_and_hint() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    fs::create_dir_all(&state).unwrap();
    let (_daemon, origin) = spawn_daemon(&state, free_port());

    let g1_val = ok_json(
        &state,
        &origin,
        &[],
        &["group", "create", "--title", "First"],
    );
    let g2_val = ok_json(
        &state,
        &origin,
        &[],
        &["group", "create", "--title", "Second"],
    );
    let g1 = g1_val["group"]["id"].as_str().unwrap();
    let g2 = g2_val["group"]["id"].as_str().unwrap();

    let reordered = ok_json(&state, &origin, &[], &["group", "reorder", g2, g1]);
    let ordered: Vec<&str> = reordered["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["id"].as_str().unwrap())
        .collect();
    assert_eq!(ordered, vec![g2, g1]);

    let cfg_get = ok_json(&state, &origin, &[], &["group", "hint", "config"]);
    assert_eq!(cfg_get["hint"]["interval_mins"], 30);
    let cfg_set = ok_json(
        &state,
        &origin,
        &[],
        &[
            "group",
            "hint",
            "config",
            "--enabled",
            "false",
            "--interval",
            "15",
            "--condition",
            "always",
            "--max-consecutive",
            "4",
            "--message",
            "Check progress",
        ],
    );
    assert_eq!(cfg_set["hint"]["enabled"], false);
    assert_eq!(cfg_set["hint"]["interval_mins"], 15);
    assert_eq!(cfg_set["hint"]["condition"], "always");
    assert_eq!(cfg_set["hint"]["max_consecutive"], 4);
    assert_eq!(cfg_set["hint"]["message"], "Check progress");

    let muted = ok_json(
        &state,
        &origin,
        &[],
        &["group", "hint", "mute", "--group", g1],
    );
    assert_eq!(muted["group"]["hint_muted"], true);
    let unmuted = ok_json(
        &state,
        &origin,
        &[],
        &["group", "hint", "unmute", "--group", g1],
    );
    assert_eq!(unmuted["group"]["hint_muted"], false);
    let snoozed = ok_json(
        &state,
        &origin,
        &[],
        &["group", "hint", "snooze", "--group", g1, "--mins", "45"],
    );
    assert!(snoozed["group"]["hint_snoozed_until"].is_string());
    let until_human = ok_json(
        &state,
        &origin,
        &[],
        &["group", "hint", "snooze", "--group", g1, "--until-human"],
    );
    assert_eq!(until_human["group"]["hint_until_human"], true);

    let retired = ok_json(
        &state,
        &origin,
        &[],
        &["group", "retire", "--group", g1, "--reason", "done"],
    );
    assert_eq!(retired["group"]["status"], "archived");
    assert_eq!(retired["group"]["retire_reason"], "done");
    assert_eq!(retired["group"]["hint_muted"], true);

    let active_list = ok_json(&state, &origin, &[], &["group", "list"]);
    let active_ids: Vec<&str> = active_list["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["id"].as_str().unwrap())
        .collect();
    assert_eq!(active_ids, vec![g2]);

    let retired_list = ok_json(&state, &origin, &[], &["group", "list", "--retired"]);
    let retired_ids: Vec<&str> = retired_list["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["id"].as_str().unwrap())
        .collect();
    assert_eq!(retired_ids, vec![g1]);

    let all_list = ok_json(&state, &origin, &[], &["group", "list", "--all"]);
    assert_eq!(all_list["groups"].as_array().unwrap().len(), 2);
}
