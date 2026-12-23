use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Env {
    state: PathBuf,
    origin: String,
    _daemon: Process,
}

impl Env {
    fn ok(&self, cwd: Option<&Path>, envs: &[(&str, &str)], args: &[&str]) -> Value {
        let out = run_cmd(&self.state, &self.origin, cwd, envs, args);
        assert!(
            out.status.success(),
            "stderr={} stdout={}",
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn run(&self, cwd: Option<&Path>, envs: &[(&str, &str)], cmd: &str) -> Value {
        let args: Vec<&str> = cmd.split('|').collect();
        self.ok(cwd, envs, &args)
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn run_cmd(
    state: &Path,
    origin: &str,
    cwd: Option<&Path>,
    envs: &[(&str, &str)],
    args: &[&str],
) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshop"));
    for (k, _) in std::env::vars_os() {
        if k.as_encoded_bytes().starts_with(b"WORKSHOP_") {
            cmd.env_remove(k);
        }
    }
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.args([
        "--state-dir",
        state.to_str().unwrap(),
        "--api-url",
        origin,
        "--json",
    ])
    .args(args)
    .output()
    .unwrap()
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
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.org"])
        .args([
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

fn spawn_daemon(state: &Path, wt_root: &Path) -> Env {
    let port = free_port();
    let exe = Path::new(env!("CARGO_BIN_EXE_workshop")).with_file_name("workshopd");
    let mut child = Command::new(exe)
        .env("WORKSHOP_RUNTIME_MODE", "stub")
        .env("WORKSHOP_WORKTREES_ROOT", wt_root)
        .env_remove("WORKSHOP_WEB_DIR")
        .args([
            "--state-dir",
            state.to_str().unwrap(),
            "--bind",
            &format!("127.0.0.1:{port}"),
        ])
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
    Env {
        state: state.to_path_buf(),
        origin: origin.trim().to_string(),
        _daemon: Process(child),
    }
}

#[test]
fn cli_parsing_dispatch_settle_and_push() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path();
    let help = |args: &[&str]| {
        let out = run_cmd(state, "http://127.0.0.1:1", None, &[], args);
        assert!(out.status.success(), "{args:?} failed");
        String::from_utf8(out.stdout).unwrap()
    };

    let d_help = help(&["dispatch", "--help"]);
    for flag in [
        "--name",
        "--template",
        "--branch",
        "--title",
        "--item",
        "--step",
        "--no-worktree",
        "--no-wake",
    ] {
        assert!(d_help.contains(flag), "missing {flag}");
    }
    let tc_help = help(&["task", "create", "--help"]);
    for flag in ["--item", "--parent", "--step"] {
        assert!(tc_help.contains(flag), "missing {flag}");
    }
    let tp_help = help(&["task", "progress", "--help"]);
    for flag in ["--task", "--phase", "--progress", "--note", "--step"] {
        assert!(tp_help.contains(flag), "missing {flag}");
    }
    let s_help = help(&["settle", "--help"]);
    for flag in [
        "--task",
        "--verdict",
        "--item",
        "--verify-cmd",
        "--retire",
        "--remove-worktree",
        "--push",
    ] {
        assert!(s_help.contains(flag), "missing {flag}");
    }
    let p_help = help(&["workspace", "push", "--help"]);
    for flag in ["--repo-root", "--branch", "--remote", "--timeout"] {
        assert!(p_help.contains(flag), "missing {flag}");
    }
    assert!(help(&["item", "integrate", "--help"]).contains("--push"));
    assert!(help(&["workspace", "finish", "--help"]).contains("--push"));

    let missing_branch = run_cmd(
        state,
        "http://127.0.0.1:1",
        None,
        &[],
        &[
            "dispatch",
            "--group",
            "01a28c52-0000-7000-8000-000000000001",
            "--name",
            "w1",
            "--template",
            "tpl",
            "--title",
            "Work",
        ],
    );
    assert!(!missing_branch.status.success());
}

#[test]
fn cli_parsing_integrate_help() {
    let tmp = tempfile::tempdir().unwrap();
    let out = run_cmd(
        tmp.path(),
        "http://127.0.0.1:1",
        None,
        &[],
        &["integrate", "--help"],
    );
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    for flag in [
        "--group",
        "--branch",
        "--commit",
        "--target",
        "--gates",
        "--install",
        "--push",
        "--no-wake",
    ] {
        assert!(text.contains(flag), "missing {flag}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn dispatch_settle_push_and_auth_end_to_end() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let (state, wt_root) = (root.join("state"), root.join("worktrees"));
    fs::create_dir_all(&state).unwrap();
    fs::create_dir_all(&wt_root).unwrap();

    let bare = root.join("origin.git");
    git(&root, &["init", "--bare", "-b", "main", "origin.git"]);
    git(&root, &["clone", bare.to_str().unwrap(), "primary"]);
    let repo = root.join("primary");
    fs::write(repo.join("README.md"), "flow\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "init"]);
    git(&repo, &["push", "-u", "origin", "main"]);

    let env = spawn_daemon(&state, &wt_root);
    env.run(None, &[], "template|create|--name|flow-worker|--harness|codex|--model|mock|--description|Flow worker|--context|Stay concise.");
    let created = env.run(
        None,
        &[],
        "group|create|--title|FlowGroup|--harness|codex|--model|mock",
    );
    let gid = created["group"]["id"].as_str().unwrap();
    let leader_token = created["lease_token"].as_str().unwrap();
    let repo_s = repo.to_str().unwrap();

    env.run(
        None,
        &[],
        &format!(
            "project|repo|add|--group|{gid}|--alias|main|--repo-root|{repo_s}|--base-branch|main"
        ),
    );
    env.run(
        None,
        &[],
        &format!("item|create|--group|{gid}|--title|First flow item"),
    );
    env.run(
        None,
        &[],
        &format!("item|create|--group|{gid}|--title|Second flow item"),
    );

    let dispatched = env.run(None, &[], &format!("dispatch|--group|{gid}|--name|w1|--template|flow-worker|--branch|workshop/p1-w1|--title|Build P-1|--item|P-1|--step|Implement|--step|Test|--no-wake"));
    assert!(dispatched.get("lease_token").is_none());
    assert_eq!(dispatched["agent"]["name"], "w1");
    assert_eq!(dispatched["item"]["lane"], "in_progress");
    assert_eq!(dispatched["checkout"]["branch"], "workshop/p1-w1");
    assert_eq!(dispatched["task"]["steps"].as_array().unwrap().len(), 2);
    let t1_id = dispatched["task"]["id"].as_str().unwrap();

    let wt1 = Path::new(dispatched["checkout"]["worktree_path"].as_str().unwrap());
    fs::write(wt1.join("p1.txt"), "done\n").unwrap();
    git(wt1, &["add", "."]);
    git(wt1, &["commit", "-m", "p1"]);

    let pushed = env.ok(Some(wt1), &[], &["workspace", "push"]);
    assert_eq!(pushed["push"]["branch"], "workshop/p1-w1");
    let wt1_sha = git(wt1, &["rev-parse", "HEAD"]);
    assert_eq!(
        git(&bare, &["rev-parse", "refs/heads/workshop/p1-w1"]),
        wt1_sha
    );

    let wt1_s = wt1.to_str().unwrap();
    let finished = env.run(
        None,
        &[],
        &format!("workspace|finish|--worktree-root|{wt1_s}|--push"),
    );
    assert_eq!(finished["result"]["outcome"], "Removed");
    assert_eq!(finished["push"]["branch"], "workshop/p1-w1");

    let integrated = env.run(None, &[], &format!("item|integrate|--group|{gid}|--item|P-1|--target-branch|main|--merge-sha|{wt1_sha}|--push|--repo-root|{repo_s}"));
    assert_eq!(integrated["item"]["lane"], "done");
    assert_eq!(integrated["push"]["branch"], "main");

    let w2 = env.run(None, &[], &format!("agent|spawn|--group|{gid}|--template|flow-worker|--name|w2|--task-kind|implement|--repo-root|{repo_s}|--worktree|--branch|workshop/p2-w2|--item|P-2"));
    let w2_id = w2["agent"]["id"].as_str().unwrap();
    let w2_token = w2["lease_token"].as_str().unwrap();
    let wt2 = Path::new(w2["checkout"]["worktree_path"].as_str().unwrap());
    fs::write(wt2.join("p2.txt"), "p2\n").unwrap();
    git(wt2, &["add", "."]);
    git(wt2, &["commit", "-m", "p2"]);
    let wt2_sha = git(wt2, &["rev-parse", "HEAD"]);

    let t2 = env.run(None, &[], &format!("task|create|--group|{gid}|--kind|implement|--assignee|w2|--title|Finish P-2|--summary|Implement P-2|--item|P-2|--parent|{t1_id}|--step|Core|--step|CLI"));
    let t2_id = t2["task"]["id"].as_str().unwrap();
    assert_eq!(t2["task"]["parent_task_id"], t1_id);
    assert_eq!(t2["task"]["steps"].as_array().unwrap().len(), 2);
    let w2_envs = [
        ("WORKSHOP_LEASE_TOKEN", w2_token),
        ("WORKSHOP_AGENT_ID", w2_id),
        ("WORKSHOP_GROUP_ID", gid),
    ];
    let prog = env.ok(
        None,
        &w2_envs,
        &[
            "task",
            "progress",
            "--group",
            gid,
            "--task",
            t2_id,
            "--phase",
            "working",
            "--note",
            "Editing\nCLI",
            "--step",
            "s1:done",
        ],
    );
    assert_eq!(prog["task"]["phase"], "working");
    assert_eq!(prog["task"]["progress"], 50);
    assert_eq!(prog["task"]["status_note"], "Editing CLI");
    assert!(prog["task"]["started_at"].is_string());
    env.run(
        None,
        &w2_envs,
        &format!("task|submit|--group|{gid}|--task|{t2_id}|--summary|submitted"),
    );

    let cert = reqwest::Certificate::from_pem(&fs::read(state.join("ca.pem")).unwrap()).unwrap();
    let http = reqwest::Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .add_root_certificate(cert)
        .build()
        .unwrap();
    let push_url = format!("{}/api/v1/workspace/push", env.origin);
    assert_eq!(
        http.post(&push_url)
            .bearer_auth(w2_token)
            .json(&json!({"repo_root": repo, "branch": "main"}))
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::FORBIDDEN
    );
    assert_eq!(
        http.post(&push_url)
            .bearer_auth(leader_token)
            .json(&json!({"repo_root": repo, "branch": "main"}))
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::OK
    );

    let wt2_s = wt2.to_str().unwrap();
    let settled = env.run(None, &[], &format!("settle|--group|{gid}|--task|{t2_id}|--verdict|accepted|--item|P-2|--verify-cmd|cargo test|--retire|w2|--retire-reason|complete|--remove-worktree|{wt2_s}|--push"));
    assert_eq!(settled["task"]["status"], "settled");
    assert_eq!(settled["task"]["phase"], "done");
    assert_eq!(settled["item"]["lane"], "done");
    assert_eq!(settled["worktree"]["outcome"], "Removed");
    assert_eq!(settled["push"]["branch"], "workshop/p2-w2");
    assert_eq!(
        git(&bare, &["rev-parse", "refs/heads/workshop/p2-w2"]),
        wt2_sha
    );
    assert!(!wt2.exists());
}
