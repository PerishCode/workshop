use crate::{
    Result, Ticket, Upstream, WorkspaceError, error::ensure, git::*, source::*, ticket::*,
};
use std::{
    fs::{self, DirBuilder},
    io::ErrorKind,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};
use uuid::Uuid;
#[derive(Default, Debug, Clone)]
pub struct OpenRequest {
    pub repo_root: PathBuf,
    pub projects_root: Option<PathBuf>,
    pub worktrees_root: Option<PathBuf>,
    pub item: String,
    pub target: String,
    pub branch: String,
    pub session_id: Option<Uuid>,
    pub resume: Option<String>,
    pub candidate: Option<String>,
    pub pin: Option<String>,
    pub flat: bool,
}
pub fn branch_hash(branch: &str) -> String {
    hash(branch.as_bytes())[..12].to_string()
}
pub fn workshop_home() -> Result<PathBuf> {
    if let Ok(value) = std::env::var("WORKSHOP_HOME") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }
    Ok(home()?.join(".workshop"))
}
pub fn group_worktrees_root(group_id: &str) -> Result<PathBuf> {
    component(group_id)?;
    Ok(workshop_home()?
        .join("groups")
        .join(group_id)
        .join("worktrees"))
}
pub fn standalone_worktrees_root() -> Result<PathBuf> {
    Ok(workshop_home()?.join("standalone").join("worktrees"))
}
pub fn unmerged_commits(root: &Path, base_branch: &str) -> Result<usize> {
    let target = if reference(root, &format!("refs/heads/{base_branch}"))?.is_some() {
        format!("refs/heads/{base_branch}")
    } else if reference(root, &format!("refs/remotes/origin/{base_branch}"))?.is_some() {
        format!("refs/remotes/origin/{base_branch}")
    } else {
        base_branch.to_string()
    };
    let range = format!("{target}..HEAD");
    git(root, &["rev-list", "--count", "--end-of-options", &range])?
        .trim()
        .parse::<usize>()
        .map_err(|_| WorkspaceError::Unsafe("invalid rev-list count"))
}
#[derive(Debug, serde::Serialize)]
pub struct Checkout {
    pub ticket: Ticket,
    pub head_sha: String,
    pub dirty: bool,
    pub reused: bool,
}
pub fn check(root: &Path) -> Result<Checkout> {
    let (ticket, state) = owned(root, false)?;
    ensure(
        !exists(&ticket.gitdir.join("workshop.lock"))?,
        "retirement in progress",
    )?;
    Ok(Checkout {
        ticket,
        head_sha: state.head_sha,
        dirty: !status(root, &[])?.is_empty(),
        reused: true,
    })
}
pub(crate) fn release(root: &Path, stamp: Option<&str>) {
    if let Some(dir) = root.parent()
        && let Some(value) = stamp
        && identity(dir).is_ok_and(|s| s == value)
    {
        let _ = fs::remove_dir(dir);
    }
}
fn prepare(dir: &Path) -> Result<Option<String>> {
    let created = match DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => true,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => false,
        Err(e) => return Err(e.into()),
    };
    Ok(created.then_some(identity(dir)?))
}
fn prepare_flat(basepath: &Path) -> Result<()> {
    ensure(basepath.is_absolute(), "expected absolute worktrees root")?;
    let mut missing = Vec::new();
    let mut cur = basepath;
    while !exists(cur)? {
        missing.push(cur.to_path_buf());
        cur = cur
            .parent()
            .ok_or(WorkspaceError::Unsafe("invalid worktrees root"))?;
    }
    identity(cur)?;
    for dir in missing.into_iter().rev() {
        prepare(&dir)?;
    }
    Ok(())
}
fn local(repo: &Path) -> Result<(String, String)> {
    if let Ok(sym) = git(repo, &["symbolic-ref", "-q", "HEAD"])
        && let Some(branch) = sym.strip_prefix("refs/heads/")
    {
        valid(repo, branch)?;
        return Ok((branch.into(), resolve(repo, &sym)?));
    }
    for name in ["main", "master"] {
        if let Some(head) = reference(repo, &format!("refs/heads/{name}"))? {
            return Ok((name.into(), head));
        }
    }
    Err(WorkspaceError::Unsafe("missing local base branch"))
}
fn baseline(
    repo: &Path,
    branch: &str,
    candidate: Option<&str>,
    pin: Option<&str>,
) -> Result<(Upstream, String, bool)> {
    if !remote(repo)? {
        ensure(candidate.is_none(), "missing origin remote")?;
        let (base_branch, head) = local(repo)?;
        ensure(branch != base_branch, "protected branch")?;
        let upstream = Upstream {
            branch: base_branch,
            head: head.clone(),
        };
        return Ok((upstream, head, false));
    }
    let upstream = resolve_origin_head(repo)?;
    ensure(
        branch != upstream.branch && candidate != Some(branch),
        "protected branch",
    )?;
    fetch(repo, &upstream.branch, &upstream.head)?;
    if let (Some(cand), Some(pin)) = (candidate, pin) {
        fetch(repo, cand, pin)?;
        return Ok((upstream, pin.into(), true));
    }
    let local_ref = format!("refs/heads/{}", upstream.branch);
    let base = match reference(repo, &local_ref)? {
        None => upstream.head.clone(),
        Some(head) if head == upstream.head => head,
        Some(head) if ancestor(repo, &upstream.head, &head)? => head,
        Some(head) if ancestor(repo, &head, &upstream.head)? => upstream.head.clone(),
        Some(_) => return Err(WorkspaceError::Unsafe("local base diverged from origin")),
    };
    Ok((upstream, base, true))
}
pub fn open(req: OpenRequest) -> Result<Checkout> {
    let repo = &req.repo_root;
    primary(repo)?;
    let item = if req.flat && req.item.is_empty() {
        "worktree".to_string()
    } else {
        req.item.clone()
    };
    let target = if req.flat && req.target.is_empty() {
        branch_hash(&req.branch)
    } else {
        req.target.clone()
    };
    component(&item)?;
    component(&target)?;
    let branch = &req.branch;
    valid(repo, branch)?;
    ensure(
        req.candidate.is_some() == req.pin.is_some(),
        "pair candidate and pin",
    )?;
    let (basepath, parent, root) = if req.flat {
        let basepath = match req.worktrees_root {
            Some(path) => path,
            None => standalone_worktrees_root()?,
        };
        let root = basepath.join(&target);
        (basepath, None, root)
    } else {
        let basepath = match req.worktrees_root {
            Some(path) => path,
            None => req
                .projects_root
                .unwrap_or(home()?.join("Projects"))
                .join(".worktrees"),
        };
        identity(
            basepath
                .parent()
                .ok_or(WorkspaceError::Unsafe("invalid worktrees root"))?,
        )?;
        let parent = basepath.join(&item);
        let root = parent.join(&target);
        (basepath, Some(parent), root)
    };
    let common = PathBuf::from(git(
        repo,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?);
    ensure(
        !basepath.starts_with(repo) && !basepath.starts_with(&common),
        "worktrees must be isolated",
    )?;
    if exists(&root)? {
        if req.flat {
            identity(&basepath)?;
        }
        let current = check(&root)?;
        let t = &current.ticket;
        ensure(
            req.session_id == Some(t.session_id)
                && req.resume.as_ref() == Some(&current.head_sha)
                && t.common_dir == common
                && t.branch == *branch
                && t.item == item
                && t.target == target
                && t.flat == req.flat,
            "wrong session or checkpoint",
        )?;
        ensure(
            req.candidate.is_none()
                || (req.candidate == t.candidate && req.pin.as_ref() == Some(&t.base)),
            "candidate changed",
        )?;
        return Ok(current);
    }
    ensure(req.session_id.is_none(), "missing session checkout")?;
    let fingerprint = origin(repo)?;
    let (upstream, base, has_remote) =
        baseline(repo, branch, req.candidate.as_deref(), req.pin.as_deref())?;
    let refname = format!("refs/heads/{branch}");
    let existing = reference(repo, &refname)?.is_some();
    ensure(
        !existing || req.resume.is_some(),
        "existing branch requires checkpoint",
    )?;
    if let Some(pin) = &req.resume {
        ensure(sha(pin), "expected full SHA")?;
        if existing {
            ensure(resolve(repo, &refname)? == *pin, "checkpoint mismatch")?;
        } else if has_remote {
            fetch(repo, branch, pin)?;
        } else {
            ensure(resolve(repo, pin)? == *pin, "missing checkpoint")?;
        }
    }
    let start = req.resume.as_ref().unwrap_or(&base);
    let path = string(&root)?;
    let owned_parent = if let Some(parent) = &parent {
        prepare(&basepath)?;
        prepare(parent)?
    } else {
        prepare_flat(&basepath)?;
        None
    };
    ensure(
        origin(repo)? == fingerprint && !exists(&root)?,
        "destination or repository changed",
    )?;
    DirBuilder::new().mode(0o700).create(&root)?;
    let reserved = identity(&root)?;
    let mut args = vec!["worktree", "add", "--quiet"];
    if existing {
        args.extend([path, branch]);
    } else {
        args.extend(["--no-track", "-b", branch, path, start]);
    }
    if let Err(e) = git(repo, &args) {
        if identity(&root).is_ok_and(|id| id == reserved) {
            let _ = fs::remove_dir(&root);
        }
        release(&root, owned_parent.as_deref());
        return Err(e);
    }
    let state = inspect(&root)?;
    ensure(
        identity(&root)? == reserved
            && state.head_sha == *start
            && state.common_dir == common
            && state.branch.as_ref() == Some(branch)
            && origin(&root)? == fingerprint,
        "unexpected checkout",
    )?;
    let ticket = Ticket {
        item,
        target,
        branch: req.branch,
        root: root.clone(),
        gitdir: state.gitdir,
        common_dir: common,
        origin_sha256: fingerprint,
        session_id: Uuid::new_v4(),
        base,
        upstream,
        fetched_at: time::OffsetDateTime::now_utc().unix_timestamp(),
        owned_parent,
        candidate: req.candidate,
        flat: req.flat,
    };
    write(&ticket.gitdir.join("workshop.json"), &ticket, false)?;
    Ok(Checkout {
        reused: false,
        ..check(&root)?
    })
}
