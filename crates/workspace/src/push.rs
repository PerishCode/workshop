use crate::{Result, WorkspaceError, git, source};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushReport {
    pub repo_root: PathBuf,
    pub remote: String,
    pub branch: String,
    pub head_sha: String,
    pub remote_ref: String,
    pub summary: String,
}

fn current_branch(root: &Path) -> Result<String> {
    let mut cmd = git::command(root, &["symbolic-ref", "--quiet", "--short", "HEAD"]);
    let (status, out, _) = git::run(&mut cmd, 15)?;
    let branch = out.trim().to_string();
    if !status.success() || branch.is_empty() {
        return Err(WorkspaceError::Unsafe("detached HEAD; specify branch"));
    }
    Ok(branch)
}

fn resolve_branch(root: &Path, branch: Option<&str>) -> Result<String> {
    match branch.map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => {
            source::valid(root, name)?;
            Ok(name.to_string())
        }
        None => current_branch(root),
    }
}

fn format_failure(remote: &str, branch: &str, out: &str, err: &str) -> String {
    let stderr = err.trim();
    let stdout = out.trim();
    let detail = match (stderr.is_empty(), stdout.is_empty()) {
        (false, _) => stderr,
        (true, false) => stdout,
        (true, true) => "git push failed",
    };
    format!("git push {remote} {branch} failed: {detail}")
}

fn format_summary(remote: &str, branch: &str, head_sha: &str, out: &str, err: &str) -> String {
    let lines: Vec<&str> = out
        .lines()
        .chain(err.lines())
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        let short = &head_sha[..head_sha.len().min(12)];
        format!("pushed {branch} ({short}) to {remote}")
    } else {
        lines.join(" | ")
    }
}

pub fn push(
    repo_root: &Path,
    branch: Option<&str>,
    remote: Option<&str>,
    timeout_secs: Option<u64>,
) -> Result<PushReport> {
    let root = repo_root.canonicalize()?;
    let branch = resolve_branch(&root, branch)?;
    let remote = remote
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("origin")
        .to_string();
    let remote_ref = format!("refs/heads/{branch}");
    let head_sha = git::resolve(&root, &remote_ref)?;
    let refspec = format!("{remote_ref}:{remote_ref}");
    let timeout = timeout_secs.unwrap_or(15).max(1);
    let mut cmd = git::command(&root, &["push", "--porcelain", &remote, &refspec]);
    cmd.env("GIT_ASKPASS", "")
        .env("SSH_ASKPASS", "")
        .env("GCM_INTERACTIVE", "never");
    let (status, out, err) = git::run(&mut cmd, timeout)?;
    if !status.success() {
        return Err(WorkspaceError::Message(format_failure(
            &remote, &branch, &out, &err,
        )));
    }
    let summary = format_summary(&remote, &branch, &head_sha, &out, &err);
    Ok(PushReport {
        repo_root: root,
        remote,
        branch,
        head_sha,
        remote_ref,
        summary,
    })
}
