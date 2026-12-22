use std::{fs, path::Path, process::Command};
use tempfile::TempDir;
use workshop_workspace::{WorkspaceError, push};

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

fn setup_remote() -> (TempDir, std::path::PathBuf, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let remote = dir.join("remote.git");
    git(&dir, &["init", "--bare", "-b", "main", "remote.git"]);
    let local = dir.join("local");
    git(&dir, &["init", "-b", "main", "local"]);
    git(
        &local,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    fs::write(local.join("README.md"), "base\n").unwrap();
    git(&local, &["add", "."]);
    git(&local, &["commit", "-m", "initial"]);
    (tmp, remote, local)
}

#[test]
fn fast_forward_push_succeeds() {
    let (_tmp, remote, local) = setup_remote();
    let head = git(&local, &["rev-parse", "HEAD"]);
    let report = push(&local, None, None, None).unwrap();
    assert_eq!(report.repo_root, local);
    assert_eq!(report.remote, "origin");
    assert_eq!(report.branch, "main");
    assert_eq!(report.head_sha, head);
    assert_eq!(report.remote_ref, "refs/heads/main");
    assert!(!report.summary.is_empty());
    assert_eq!(git(&remote, &["rev-parse", "refs/heads/main"]), head);

    git(&local, &["checkout", "-b", "feat"]);
    fs::write(local.join("feat.txt"), "hello\n").unwrap();
    git(&local, &["add", "."]);
    git(&local, &["commit", "-m", "feat"]);
    let feat_head = git(&local, &["rev-parse", "HEAD"]);
    let report = push(&local, Some("feat"), Some("origin"), Some(10)).unwrap();
    assert_eq!(report.branch, "feat");
    assert_eq!(report.head_sha, feat_head);
    assert_eq!(git(&remote, &["rev-parse", "refs/heads/feat"]), feat_head);
}

#[test]
fn non_fast_forward_push_fails_fast() {
    let (tmp, remote, local) = setup_remote();
    let dir = tmp.path().canonicalize().unwrap();
    let first = push(&local, Some("main"), None, None).unwrap();

    let other = dir.join("other");
    git(&dir, &["clone", remote.to_str().unwrap(), "other"]);
    fs::write(other.join("other.txt"), "other\n").unwrap();
    git(&other, &["add", "."]);
    git(&other, &["commit", "-m", "other"]);
    let second = push(&other, Some("main"), None, None).unwrap();

    fs::write(local.join("local.txt"), "conflict\n").unwrap();
    git(&local, &["add", "."]);
    git(&local, &["commit", "-m", "diverged"]);
    let err = push(&local, Some("main"), None, Some(10)).unwrap_err();
    assert!(matches!(err, WorkspaceError::Message(_)));
    let msg = err.to_string();
    assert!(
        msg.contains("git push origin main failed:"),
        "unexpected error: {msg}"
    );
    assert!(msg.contains("rejected") || msg.contains("non-fast-forward"));
    assert_ne!(first.head_sha, second.head_sha);
    assert_eq!(
        git(&remote, &["rev-parse", "refs/heads/main"]),
        second.head_sha
    );
}

#[test]
fn detached_head_push_fails_fast() {
    let (_tmp, _remote, local) = setup_remote();
    git(&local, &["checkout", "--detach", "HEAD"]);
    let err = push(&local, None, None, None).unwrap_err();
    assert!(matches!(
        err,
        WorkspaceError::Unsafe("detached HEAD; specify branch")
    ));
}
