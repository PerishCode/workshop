use serde_json::Value;
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_workshop"))
}
#[test]
fn deny() {
    let mut process = cli()
        .args(["hook", "deny-delegation"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    process
        .stdin
        .take()
        .unwrap()
        .write_all(b"arbitrary input")
        .unwrap();
    let result = process.wait_with_output().unwrap();
    assert_eq!(result.status.code(), Some(0));
    assert!(result.stderr.is_empty());
    let text = String::from_utf8(result.stdout).unwrap();
    assert_eq!(
        text.trim(),
        r#"{"decision":"deny","reason":"Workshop coordinates through CLI only. Use workshop board post, workshop task, and workshop material, then end your turn when waiting on a reply."}"#
    );
    serde_json::from_str::<Value>(&text).unwrap();
}
#[test]
fn local() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let origin = dir.join("origin");
    let repo = dir.join("repo");
    fs::create_dir_all(&origin).unwrap();
    let state = dir.join("state");
    let run = |args: &[&str]| {
        let out = cli()
            .current_dir(&repo)
            .arg("--state-dir")
            .arg(&state)
            .arg("--json")
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    for args in [
        vec!["init", "-b", "main", "-q"],
        vec![
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.test",
            "commit",
            "-qm",
            "init",
            "--allow-empty",
            "--no-gpg-sign",
        ],
    ] {
        assert!(
            Command::new("git")
                .current_dir(&origin)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    }
    assert!(
        Command::new("git")
            .current_dir(&dir)
            .args(["clone", "-q", "origin", "repo"])
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(run(&["workspace", "doctor"])["doctor"]["clean"], true);
    assert_eq!(run(&["setup", "--dry-run"])["dry_run"], true);
    assert!(!state.exists());
    assert_eq!(run(&["ca", "init"])["initialized"], true);
    assert!(state.join("ca.pem").is_file());
    assert!(state.join("leaf.pem").is_file());
    assert_eq!(run(&["teardown", "--dry-run"])["dry_run"], true);

    let wt_base = dir.join("worktrees");
    let opened = cli()
        .current_dir(&repo)
        .arg("--json")
        .args([
            "workspace",
            "open",
            "--worktrees-root",
            wt_base.to_str().unwrap(),
            "--item",
            "CLI-1",
            "--target",
            "env",
            "--branch",
            "workshop/cli-1/env",
        ])
        .output()
        .unwrap();
    assert!(
        opened.status.success(),
        "{}",
        String::from_utf8_lossy(&opened.stderr)
    );
    let opened_json: Value = serde_json::from_slice(&opened.stdout).unwrap();
    let wt_root = opened_json["checkout"]["ticket"]["root"]
        .as_str()
        .unwrap()
        .to_string();
    let checked = cli()
        .current_dir(&repo)
        .env("WORKSHOP_WORKTREE_ROOT", &wt_root)
        .arg("--json")
        .args(["workspace", "check"])
        .output()
        .unwrap();
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    let checked_json: Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert_eq!(checked_json["checkout"]["ticket"]["item"], "CLI-1");
    let finished = cli()
        .current_dir(&repo)
        .env("WORKSHOP_WORKTREE_ROOT", &wt_root)
        .arg("--json")
        .args(["workspace", "finish", "--dry-run"])
        .output()
        .unwrap();
    assert!(
        finished.status.success(),
        "{}",
        String::from_utf8_lossy(&finished.stderr)
    );

    let home = dir.join("whome");
    let flat_standalone = cli()
        .current_dir(&repo)
        .env("WORKSHOP_HOME", &home)
        .env_remove("WORKSHOP_GROUP_ID")
        .arg("--json")
        .args(["workspace", "open", "--branch", "workshop/cli/standalone"])
        .output()
        .unwrap();
    assert!(
        flat_standalone.status.success(),
        "{}",
        String::from_utf8_lossy(&flat_standalone.stderr)
    );
    let standalone_json: Value = serde_json::from_slice(&flat_standalone.stdout).unwrap();
    let standalone_expected = home
        .join("standalone")
        .join("worktrees")
        .join(workshop_workspace::branch_hash("workshop/cli/standalone"));
    assert_eq!(
        standalone_json["checkout"]["ticket"]["root"],
        standalone_expected.to_str().unwrap()
    );

    let flat_group = cli()
        .current_dir(&repo)
        .env("WORKSHOP_HOME", &home)
        .env("WORKSHOP_GROUP_ID", "grp123")
        .arg("--json")
        .args(["workspace", "open", "--branch", "workshop/cli/grouped"])
        .output()
        .unwrap();
    assert!(
        flat_group.status.success(),
        "{}",
        String::from_utf8_lossy(&flat_group.stderr)
    );
    let group_json: Value = serde_json::from_slice(&flat_group.stdout).unwrap();
    let group_expected = home
        .join("groups")
        .join("grp123")
        .join("worktrees")
        .join(workshop_workspace::branch_hash("workshop/cli/grouped"));
    assert_eq!(
        group_json["checkout"]["ticket"]["root"],
        group_expected.to_str().unwrap()
    );
}

#[test]
fn publish_dry_run_uses_head_tree() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    fs::create_dir_all(source.join(".forgejo")).unwrap();
    fs::write(source.join(".forgejo/config"), "local").unwrap();
    fs::write(source.join("file"), "clean").unwrap();
    Command::new("git")
        .current_dir(&source)
        .args(["init", "-q"])
        .status()
        .unwrap();
    Command::new("git")
        .current_dir(&source)
        .args(["add", "."])
        .status()
        .unwrap();
    Command::new("git")
        .current_dir(&source)
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.test",
            "commit",
            "-qm",
            "snapshot",
        ])
        .status()
        .unwrap();
    let output = cli()
        .args([
            "--json",
            "publish",
            "--source",
            source.to_str().unwrap(),
            "--dry-run",
            "--no-verify",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["status"], "dry_run");
    assert!(
        value["removed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item == ".forgejo")
    );
}
