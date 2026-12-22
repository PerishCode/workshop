use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    path::Path,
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

fn run_cmd(
    state: &Path,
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

fn ok_json(state: &Path, origin: &str, envs: &[(&str, &str)], args: &[&str]) -> Value {
    let out = run_cmd(state, origin, envs, args);
    assert!(
        out.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn git(path: &Path, args: &[&str]) -> String {
    let mut cmd = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") {
            cmd.env_remove(key);
        }
    }
    let output = cmd
        .current_dir(path)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}

#[test]
fn project_cli_flow() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let state = root.join("state");
    let wt_root = root.join("worktrees");
    fs::create_dir_all(&state).unwrap();
    fs::create_dir_all(&wt_root).unwrap();

    let origin_repo = root.join("origin");
    git(&root, &["init", "-b", "main", "origin"]);
    fs::write(origin_repo.join("README.md"), "cli\n").unwrap();
    git(&origin_repo, &["add", "."]);
    git(&origin_repo, &["commit", "-m", "init"]);
    git(&root, &["clone", "origin", "primary"]);
    let repo = root.join("primary");

    let port = free_port();
    let exe = Path::new(env!("CARGO_BIN_EXE_workshop")).with_file_name("workshopd");
    let mut child = Command::new(exe)
        .env("WORKSHOP_RUNTIME_MODE", "stub")
        .env("WORKSHOP_WORKTREES_ROOT", &wt_root)
        .env_remove("WORKSHOP_WEB_DIR")
        .arg("--state-dir")
        .arg(&state)
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut origin = String::new();
    reader.read_line(&mut origin).unwrap();
    let origin = origin.trim().to_string();
    let _daemon = Process(child);

    let tpl = ok_json(
        &state,
        &origin,
        &[],
        &[
            "template",
            "create",
            "--name",
            "proj-worker",
            "--harness",
            "codex",
            "--model",
            "mock",
            "--description",
            "Worker description",
            "--context",
            "Stay focused.",
        ],
    );
    assert_eq!(tpl["template"]["description"], "Worker description");

    let created = ok_json(
        &state,
        &origin,
        &[],
        &[
            "group",
            "create",
            "--title",
            "ProjCLI",
            "--harness",
            "codex",
            "--model",
            "mock",
        ],
    );
    let gid = created["group"]["id"].as_str().unwrap();
    let leader_id = created["leader"]["id"].as_str().unwrap();
    let leader_token = created["lease_token"].as_str().unwrap();
    let leader_env = [
        ("WORKSHOP_GROUP_ID", gid),
        ("WORKSHOP_AGENT_ID", leader_id),
        ("WORKSHOP_LEASE_TOKEN", leader_token),
    ];
    let op_env = [("WORKSHOP_GROUP_ID", gid)];

    let shown = ok_json(&state, &origin, &leader_env, &["project", "show"]);
    assert_eq!(shown["project"]["title"], "ProjCLI");

    ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "project",
            "repo",
            "add",
            "--alias",
            "main",
            "--repo-root",
            repo.to_str().unwrap(),
            "--base-branch",
            "main",
        ],
    );
    let updated_proj = ok_json(
        &state,
        &origin,
        &leader_env,
        &["project", "update", "--summary", "Multi-repo"],
    );
    assert_eq!(updated_proj["project"]["summary"], "Multi-repo");

    let item = ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "item",
            "create",
            "--title",
            "Build CLI",
            "--lane",
            "ready",
            "--priority",
            "p0",
            "--wave",
            "w3",
            "--external",
            "#4",
            "--assignee",
            "Leader",
        ],
    );
    assert_eq!(item["item"]["key"], "P-1");

    let co = ok_json(
        &state,
        &origin,
        &leader_env,
        &["checkout", "open", "--item", "P-1", "--target", "cli"],
    );
    let cid = co["checkout"]["id"].as_str().unwrap();
    let head_sha = co["checkout"]["head_sha"].as_str().unwrap();

    let relay = ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "agent",
            "spawn",
            "--name",
            "Relay",
            "--template",
            "proj-worker",
            "--task-kind",
            "implement",
            "--item",
            "P-1",
        ],
    );
    assert_eq!(
        relay["agent"]["worktree_path"],
        co["checkout"]["worktree_path"]
    );

    let listed = ok_json(
        &state,
        &origin,
        &leader_env,
        &["item", "list", "--lane", "ready", "--repo", "main"],
    );
    assert_eq!(listed["items"].as_array().unwrap().len(), 1);

    ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "item",
            "verify",
            "--item",
            "P-1",
            "--command",
            "cargo test",
            "--passed",
            "true",
            "--head-sha",
            head_sha,
        ],
    );

    let fail_integrate = run_cmd(
        &state,
        &origin,
        &leader_env,
        &[
            "item",
            "integrate",
            "--item",
            "P-1",
            "--target-branch",
            "main",
            "--merge-sha",
            head_sha,
        ],
    );
    assert!(!fail_integrate.status.success());

    let done = ok_json(
        &state,
        &origin,
        &op_env,
        &[
            "item",
            "integrate",
            "--item",
            "P-1",
            "--target-branch",
            "main",
            "--merge-sha",
            head_sha,
        ],
    );
    assert_eq!(done["item"]["lane"], "done");

    let fin = ok_json(
        &state,
        &origin,
        &op_env,
        &["checkout", "finish", "--checkout", cid],
    );
    assert_eq!(fin["checkout"]["state"], "retired");

    let spawned = ok_json(
        &state,
        &origin,
        &leader_env,
        &[
            "agent",
            "spawn",
            "--name",
            "Coder",
            "--template",
            "proj-worker",
            "--task-kind",
            "implement",
            "--worktree",
            "--branch",
            "workshop/cli/coder",
            "--repo-root",
            repo.to_str().unwrap(),
        ],
    );
    let spawned_path = spawned["checkout"]["worktree_path"].as_str().unwrap();
    assert_eq!(
        std::path::Path::new(spawned_path).file_name().unwrap(),
        workshop_workspace::branch_hash("workshop/cli/coder").as_str()
    );
    assert_eq!(spawned["agent"]["worktree_path"], spawned_path);
    assert_eq!(spawned["agent"]["branch"], "workshop/cli/coder");

    let retained = ok_json(
        &state,
        &origin,
        &op_env,
        &["group", "retire", "--group", gid, "--no-prune-worktrees"],
    );
    assert_eq!(retained["retired_checkouts"].as_array().unwrap().len(), 0);
    assert_eq!(retained["retained_checkouts"].as_array().unwrap().len(), 1);
    assert!(std::path::Path::new(spawned_path).is_dir());
}
