use crate::{Result, error::ensure, files::tree, git::*, ticket::*, worktree::release};
use std::path::PathBuf;
use uuid::Uuid;
#[derive(Debug, Clone)]
pub struct FinishRequest {
    pub root: PathBuf,
    pub session_id: Uuid,
    pub item: String,
    pub dry_run: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum FinishOutcome {
    Ready,
    Removed,
    Retained,
    Partial,
    Unverified,
}
#[derive(Debug, serde::Serialize)]
pub struct FinishResult {
    pub outcome: FinishOutcome,
    pub head_sha: String,
    pub reference: String,
    pub reason: Option<String>,
}
fn ready(s: &State) -> Result<()> {
    for name in [
        "index.lock",
        "HEAD.lock",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "REBASE_HEAD",
        "rebase-merge",
        "rebase-apply",
        "BISECT_START",
        "sequencer",
        "refs/bisect",
        "logs/refs/stash",
    ] {
        ensure(
            !exists(&s.gitdir.join(name))?,
            "Git operation or private state present",
        )?;
    }
    ensure(
        git(
            &s.root,
            &[
                "for-each-ref",
                "--count=1",
                "--format=%(refname)",
                "refs/worktree/",
                "refs/rewritten/",
                "refs/stash",
                "refs/bisect/",
            ],
        )?
        .is_empty(),
        "private refs or stash present",
    )?;
    let flags = git(&s.root, &["ls-files", "-v", "--stage", "-z"])?;
    ensure(
        flags
            .split('\0')
            .all(|r| r.is_empty() || r.starts_with("H 100644 ") || r.starts_with("H 100755 ")),
        "hidden changes, links or submodules",
    )?;
    ensure(
        status(&s.root, &["--ignored=matching"])?.is_empty(),
        "local material present",
    )
}
pub fn finish(req: FinishRequest) -> Result<FinishResult> {
    use FinishOutcome::*;
    let root = &req.root;
    let (ticket, state) = owned(root, true)?;
    ensure(
        ticket.session_id == req.session_id && ticket.item == req.item,
        "wrong writer or item",
    )?;
    let _lock = Lock::acquire(state.gitdir.join("workshop.lock"))?;
    let common = &state.common_dir;
    let head = &state.head_sha;
    let reference = if state.branch.is_some() {
        format!("refs/heads/{}", ticket.branch)
    } else {
        format!("refs/workshop/recovery/{}/{head}", req.session_id)
    };
    let verify = || {
        ensure(
            resolve(common, &reference)? == *head,
            "HEAD preservation failed",
        )
    };
    let mut attempted = false;
    let mut warning = None;
    let result = (|| -> Result<FinishOutcome> {
        ready(&state)?;
        let before = tree(root, true)?;
        idle(root)?;
        let (current, now) = owned(root, true)?;
        ensure(ticket == current && state == now, "ownership changed")?;
        ready(&state)?;
        ensure(tree(root, true)? == before, "checkout changed")?;
        if state.branch.is_none() {
            if req.dry_run {
                return Ok(Ready);
            }
            if verify().is_err() {
                git(common, &["update-ref", "--no-deref", &reference, head, ""])?;
            }
        }
        verify()?;
        if req.dry_run {
            return Ok(Ready);
        }
        attempted = true;
        warning = git(common, &["worktree", "remove", "--", string(root)?])
            .err()
            .map(|e| e.to_string());
        verify()?;
        match (
            exists(root)?,
            registered(common, root)?,
            exists(&state.gitdir)?,
        ) {
            (false, false, false) => {
                release(root, ticket.owned_parent.as_deref());
                Ok(Removed)
            }
            (true, true, true) => Ok(Retained),
            _ => Ok(Partial),
        }
    })();
    let outcome = result.unwrap_or_else(|e| {
        warning = Some(e.to_string());
        if attempted { Unverified } else { Retained }
    });
    Ok(FinishResult {
        outcome,
        reason: warning,
        head_sha: state.head_sha,
        reference,
    })
}
