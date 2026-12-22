use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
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
    stdin: Option<&str>,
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
        .args(args);
    if let Some(input) = stdin {
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    } else {
        cmd.output().unwrap()
    }
}

fn ok_json(
    state: &std::path::Path,
    origin: &str,
    envs: &[(&str, &str)],
    args: &[&str],
    stdin: Option<&str>,
) -> Value {
    let out = run_cmd(state, origin, envs, args, stdin);
    assert!(
        out.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn cli_env_and_ergonomics() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).unwrap();
    let port = free_port();
    let (_daemon, origin) = spawn_daemon(&state, port);

    let created = ok_json(
        &state,
        &origin,
        &[],
        &[
            "group",
            "create",
            "--title",
            "CLI",
            "--harness",
            "codex",
            "--model",
            "mock",
        ],
        None,
    );
    let gid = created["group"]["id"].as_str().unwrap();
    let leader_id = created["leader"]["id"].as_str().unwrap();
    let leader_token = created["lease_token"].as_str().unwrap();

    let worker = ok_json(
        &state,
        &origin,
        &[
            ("WORKSHOP_GROUP_ID", gid),
            ("WORKSHOP_LEASE_TOKEN", leader_token),
        ],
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
        None,
    );
    let worker_id = worker["agent"]["id"].as_str().unwrap();
    let worker_token = worker["lease_token"].as_str().unwrap();

    let agents = ok_json(
        &state,
        &origin,
        &[("WORKSHOP_GROUP_ID", gid)],
        &["agent", "list"],
        None,
    );
    assert_eq!(agents["agents"].as_array().unwrap().len(), 2);

    let op_post = ok_json(
        &state,
        &origin,
        &[("WORKSHOP_GROUP_ID", gid)],
        &["board", "post", "--body", "Operator hello"],
        None,
    );
    assert_eq!(op_post["post"]["author_label"], "hanyuanxi");

    let leader_env = [
        ("WORKSHOP_GROUP_ID", gid),
        ("WORKSHOP_AGENT_ID", leader_id),
        ("WORKSHOP_LEASE_TOKEN", leader_token),
    ];
    let worker_env = [
        ("WORKSHOP_GROUP_ID", gid),
        ("WORKSHOP_AGENT_ID", worker_id),
        ("WORKSHOP_LEASE_TOKEN", worker_token),
    ];

    let op_id = ok_json(&state, &origin, &[], &["identity"], None);
    assert_eq!(op_id["tag"], "hanyuanxi#human");
    let worker_id_res = ok_json(&state, &origin, &worker_env, &["identity"], None);
    assert_eq!(worker_id_res["kind"], "agent");
    assert_eq!(worker_id_res["tag"], "WorkerA#agent");
    let org_res = ok_json(&state, &origin, &worker_env, &["org"], None);
    assert_eq!(org_res["principal"]["tag"], "hanyuanxi#human");
    let org_txt = Command::new(env!("CARGO_BIN_EXE_workshop"))
        .env_remove("WORKSHOP_CA_CERT")
        .env("WORKSHOP_LEASE_TOKEN", worker_token)
        .arg("--state-dir")
        .arg(&state)
        .arg("--api-url")
        .arg(&origin)
        .arg("org")
        .output()
        .unwrap();
    assert!(
        org_txt.status.success(),
        "{}",
        String::from_utf8_lossy(&org_txt.stderr)
    );
    let org_out = String::from_utf8_lossy(&org_txt.stdout);
    assert!(org_out.contains("Principal: hanyuanxi (hanyuanxi#human)"));
    assert!(org_out.lines().count() < 30);

    let stop_missing = run_cmd(&state, &origin, &worker_env, &["agent", "stop"], None);
    assert!(!stop_missing.status.success());
    let assign_missing = run_cmd(
        &state,
        &origin,
        &leader_env,
        &[
            "task",
            "create",
            "--kind",
            "implement",
            "--title",
            "Bad",
            "--summary",
            "No target",
        ],
        None,
    );
    assert!(!assign_missing.status.success());

    let bad_kind = run_cmd(
        &state,
        &origin,
        &leader_env,
        &[
            "task",
            "create",
            "--kind",
            "bogus",
            "--assignee",
            "workera",
            "--title",
            "Bad",
            "--summary",
            "Bad kind",
        ],
        None,
    );
    assert!(!bad_kind.status.success());

    let m1 = ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "material",
            "create",
            "--name",
            "spec",
            "--kind",
            "brief",
            "--content",
            "version one",
        ],
        None,
    );
    assert_eq!(m1["material"]["author_agent_id"], leader_id);
    let m2 = ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "material",
            "create",
            "--name",
            "spec",
            "--kind",
            "brief",
            "--content-file",
            "-",
        ],
        Some("version two"),
    );
    assert_eq!(m2["material"]["version"], 2);
    let m2_id = m2["material"]["id"].as_str().unwrap();

    let mat_list = ok_json(
        &state,
        &origin,
        &worker_env,
        &["material", "list", "--name", "SPEC", "--kind", "brief"],
        None,
    );
    let items = mat_list["materials"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items[0].get("content").is_none());
    assert_eq!(items[1]["content_bytes"], 11);

    let mat_full = ok_json(
        &state,
        &origin,
        &worker_env,
        &["material", "list", "--full"],
        None,
    );
    assert_eq!(mat_full["materials"][1]["content"], "version two");

    let shown_latest = ok_json(
        &state,
        &origin,
        &worker_env,
        &["material", "show", "--material", "spec"],
        None,
    );
    assert_eq!(shown_latest["material"]["version"], 2);
    assert_eq!(shown_latest["material"]["content"], "version two");

    let shown_v1 = ok_json(
        &state,
        &origin,
        &worker_env,
        &["material", "show", "--material", "spec", "--version", "1"],
        None,
    );
    assert_eq!(shown_v1["material"]["version"], 1);
    assert_eq!(shown_v1["material"]["content"], "version one");

    let shown_by_id = ok_json(
        &state,
        &origin,
        &worker_env,
        &["material", "show", "--material", m2_id],
        None,
    );
    assert_eq!(shown_by_id["material"]["id"], m2_id);

    let summary_path = tmp.path().join("summary.txt");
    fs::write(&summary_path, "Build from file").unwrap();
    let task = ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "task",
            "create",
            "--kind",
            "implement",
            "--assignee",
            "workera",
            "--title",
            "Deliver",
            "--summary-file",
            summary_path.to_str().unwrap(),
            "--material",
            m2_id,
            "--wake",
        ],
        None,
    );
    let tid = task["task"]["id"].as_str().unwrap();
    assert_eq!(task["task"]["assignee_agent_id"], worker_id);
    assert_eq!(task["task"]["issuer_agent_id"], leader_id);
    assert_eq!(task["task"]["summary"], "Build from file");

    let unread_first = ok_json(
        &state,
        &origin,
        &worker_env,
        &["board", "read", "--unread", "--ack"],
        None,
    );
    assert_eq!(unread_first["posts"].as_array().unwrap().len(), 2);

    let unread_empty = ok_json(
        &state,
        &origin,
        &worker_env,
        &["board", "read", "--unread"],
        None,
    );
    assert_eq!(unread_empty["posts"].as_array().unwrap().len(), 0);

    ok_json(
        &state,
        &origin,
        &worker_env,
        &[
            "task",
            "submit",
            "--task",
            tid,
            "--summary",
            "Implemented",
            "--material",
            m2_id,
        ],
        None,
    );
    let my_submitted = ok_json(
        &state,
        &origin,
        &worker_env,
        &["task", "list", "--mine", "--status", "submitted"],
        None,
    );
    assert_eq!(my_submitted["tasks"].as_array().unwrap().len(), 1);

    let shown_task = ok_json(
        &state,
        &origin,
        &leader_env,
        &["task", "show", "--task", tid],
        None,
    );
    assert_eq!(shown_task["task"]["verdict"], "Implemented");

    ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "task",
            "reject",
            "--task",
            tid,
            "--verdict",
            "Needs test",
            "--wake",
        ],
        None,
    );
    let unread_after_reject = ok_json(
        &state,
        &origin,
        &worker_env,
        &["board", "read", "--unread", "--ack"],
        None,
    );
    let posts = unread_after_reject["posts"].as_array().unwrap();
    assert_eq!(posts.len(), 1);
    assert!(posts[0]["body"].as_str().unwrap().contains("Needs test"));

    let tail = ok_json(
        &state,
        &origin,
        &worker_env,
        &["board", "read", "--tail", "2"],
        None,
    );
    assert_eq!(tail["posts"].as_array().unwrap().len(), 2);

    ok_json(
        &state,
        &origin,
        &leader_env,
        &["board", "post", "--body-file", "-"],
        Some("From stdin"),
    );

    ok_json(
        &state,
        &origin,
        &leader_env,
        &["agent", "cancel", "--agent", "workera"],
        None,
    );
    let dash = ok_json(&state, &origin, &leader_env, &["dashboard"], None);
    assert!(dash["dashboard"].is_object());

    ok_json(
        &state,
        &origin,
        &leader_env,
        &["agent", "stop", "--agent", "workera"],
        None,
    );
}
