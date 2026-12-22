use crate::{Result, WorkspaceError, error::ensure, git::*};
use serde::{Deserialize, Serialize};
use std::path::Path;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Upstream {
    pub branch: String,
    pub head: String,
}
pub(crate) fn sha(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
pub(crate) fn valid(root: &Path, branch: &str) -> Result<()> {
    ensure(
        branch != "HEAD" && !branch.starts_with('-'),
        "invalid branch",
    )?;
    git(root, &["check-ref-format", &format!("refs/heads/{branch}")])?;
    Ok(())
}
pub fn resolve_origin_head(root: &Path) -> Result<Upstream> {
    let data = git(root, &["ls-remote", "--symref", "origin", "HEAD"])?;
    let mut lines = data.lines().filter_map(|l| l.strip_suffix("\tHEAD"));
    let branch = lines
        .next()
        .and_then(|l| l.strip_prefix("ref: refs/heads/"))
        .ok_or(WorkspaceError::Unsafe("missing origin default"))?;
    let head = lines.next().unwrap_or_default();
    ensure(sha(head) && lines.next().is_none(), "invalid origin SHA")?;
    valid(root, branch)?;
    Ok(Upstream {
        branch: branch.into(),
        head: head.into(),
    })
}
pub fn fetch(root: &Path, branch: &str, pin: &str) -> Result<()> {
    valid(root, branch)?;
    ensure(sha(pin), "invalid pin")?;
    let tracking = format!("refs/remotes/origin/{branch}");
    git(
        root,
        &[
            "fetch",
            "--no-tags",
            "--no-prune",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            "--refmap=",
            "origin",
            &format!("refs/heads/{branch}:{tracking}"),
        ],
    )?;
    ensure(
        resolve(root, &tracking)? == pin,
        "fetched SHA differs from pin",
    )
}
#[derive(Debug, Serialize)]
pub struct Doctor {
    pub clean: bool,
    pub dirty: bool,
    pub detached: bool,
    pub off_default: bool,
    pub ahead: u64,
    pub behind: u64,
    pub diverged: bool,
    pub stale: bool,
    pub branch: Option<String>,
    pub head_sha: String,
    pub default_branch: Option<String>,
}
pub fn doctor(root: &Path) -> Result<Doctor> {
    report(root, None)
}
pub fn doctor_live(root: &Path) -> Result<Doctor> {
    primary(root)?;
    report(root, Some(resolve_origin_head(root)?))
}
fn report(root: &Path, live: Option<Upstream>) -> Result<Doctor> {
    primary(root)?;
    let head_sha = resolve(root, "HEAD")?;
    let branch = git(root, &["symbolic-ref", "-q", "HEAD"])
        .ok()
        .and_then(|s| s.strip_prefix("refs/heads/").map(String::from));
    let default_branch = live.as_ref().map(|u| u.branch.clone()).or_else(|| {
        git(root, &["symbolic-ref", "refs/remotes/origin/HEAD"])
            .ok()?
            .strip_prefix("refs/remotes/origin/")
            .map(String::from)
    });
    let cached = default_branch
        .as_ref()
        .and_then(|b| resolve(root, &format!("refs/remotes/origin/{b}")).ok());
    let stale = live.is_some_and(|u| Some(u.head) != cached) || cached.is_none();
    let (ahead, behind) = if let Some(head) = cached {
        let counts = git(
            root,
            &[
                "rev-list",
                "--left-right",
                "--count",
                &format!("{head_sha}...{head}"),
            ],
        )?;
        let mut numbers = counts.split_whitespace().map(|s| s.parse().ok());
        let mut next = || {
            numbers
                .next()
                .flatten()
                .ok_or(WorkspaceError::Unsafe("invalid relation"))
        };
        (next()?, next()?)
    } else {
        (0, 0)
    };
    let dirty = git(root, &["rev-parse", "--is-bare-repository"])? != "true"
        && !status(root, &[])?.is_empty();
    Ok(Doctor {
        clean: !dirty,
        dirty,
        detached: branch.is_none(),
        off_default: branch.is_some() && default_branch.is_some() && branch != default_branch,
        ahead,
        behind,
        diverged: ahead > 0 && behind > 0,
        stale,
        branch,
        head_sha,
        default_branch,
    })
}
