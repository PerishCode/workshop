use super::*;
use workshop_workspace as ws;
#[derive(Subcommand)]
pub enum Workspace {
    Doctor {
        #[arg(long, env = "WORKSHOP_REPO_ROOT")]
        repo_root: Option<PathBuf>,
    },
    Open {
        #[arg(long, env = "WORKSHOP_REPO_ROOT")]
        repo_root: Option<PathBuf>,
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Option<String>,
        #[arg(long)]
        projects_root: Option<PathBuf>,
        #[arg(long)]
        worktrees_root: Option<PathBuf>,
        #[arg(long)]
        item: Option<String>,
        #[arg(long)]
        target: Option<String>,
        #[arg(long)]
        branch: String,
        #[arg(long)]
        session_id: Option<Uuid>,
        #[arg(long)]
        resume: Option<String>,
        #[arg(long)]
        candidate: Option<String>,
        #[arg(long)]
        pin: Option<String>,
    },
    Check {
        #[arg(
            long,
            alias = "root",
            env = "WORKSHOP_WORKTREE_ROOT",
            default_value = "."
        )]
        worktree_root: PathBuf,
    },
    Finish {
        #[arg(
            long,
            alias = "root",
            env = "WORKSHOP_WORKTREE_ROOT",
            default_value = "."
        )]
        worktree_root: PathBuf,
        #[arg(long)]
        session_id: Option<Uuid>,
        #[arg(long)]
        item: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        push: bool,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long, default_value = "origin")]
        remote: String,
    },
    Push {
        #[arg(long)]
        repo_root: Option<PathBuf>,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long, default_value = "origin")]
        remote: String,
        #[arg(long, default_value_t = 15)]
        timeout: u64,
    },
    #[command(visible_alias = "list")]
    Scan {
        #[arg(long)]
        root: PathBuf,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    Plan {
        #[arg(long)]
        root: PathBuf,
        #[arg(long = "target", alias = "targets", required = true)]
        targets: Vec<PathBuf>,
        #[arg(long)]
        retained: Vec<PathBuf>,
        #[arg(long)]
        reason: String,
    },
    Apply {
        #[arg(long)]
        plan_id: Uuid,
    },
    Retire {
        #[arg(long)]
        plan_id: Uuid,
    },
}
fn run_finish(
    worktree_root: &Path,
    session_id: Option<Uuid>,
    item: Option<&String>,
    dry_run: bool,
    push: bool,
    branch: Option<&str>,
    remote: &str,
) -> Result {
    let root = worktree_root.canonicalize()?;
    let (session_id, item) = match (session_id, item) {
        (Some(s), Some(i)) => (s, i.clone()),
        _ => {
            let t = ws::check(&root)?.ticket;
            let sid = session_id.unwrap_or(t.session_id);
            let it = item.cloned().unwrap_or(t.item);
            (sid, it)
        }
    };
    let push_report = if push && !dry_run {
        let preview = ws::finish(ws::FinishRequest {
            root: root.clone(),
            session_id,
            item: item.clone(),
            dry_run: true,
        })?;
        if preview.outcome != ws::FinishOutcome::Ready {
            let detail = preview
                .reason
                .unwrap_or_else(|| "worktree not ready to finish".into());
            return Err(detail.into());
        }
        Some(ws::push(&root, branch, Some(remote), None)?)
    } else {
        None
    };
    let req = ws::FinishRequest {
        root,
        session_id,
        item,
        dry_run,
    };
    let result = ws::finish(req)?;
    if let Some(push) = push_report {
        Ok(json!({"result": result, "push": push}))
    } else {
        Ok(json!({"result": result}))
    }
}
fn resolve_push_root(explicit: Option<&PathBuf>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        return Ok(path.canonicalize()?);
    }
    let out = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--show-toplevel"])
        .output();
    if let Ok(out) = out
        && out.status.success()
    {
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !raw.is_empty() {
            return Ok(PathBuf::from(raw).canonicalize()?);
        }
    }
    for var in ["WORKSHOP_WORKTREE_ROOT", "WORKSHOP_REPO_ROOT"] {
        if let Some(raw) = std::env::var_os(var)
            && !raw.is_empty()
        {
            return Ok(PathBuf::from(raw).canonicalize()?);
        }
    }
    Err("missing --repo-root (run inside a git repository or pass --repo-root)".into())
}
fn git_repo_root() -> Result<PathBuf> {
    let out = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .output()?;
    if !out.status.success() {
        return Err(
            "missing --repo-root (set WORKSHOP_REPO_ROOT or run inside a git repository)".into(),
        );
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let path = PathBuf::from(&raw);
    if path.file_name().and_then(|s| s.to_str()) == Some(".git")
        && let Some(parent) = path.parent()
    {
        return Ok(parent.to_path_buf());
    }
    Ok(path)
}

fn resolve_repo_root(explicit: Option<&PathBuf>, fallback_dot: bool) -> Result<PathBuf> {
    match explicit {
        Some(path) => Ok(path.canonicalize()?),
        None => match git_repo_root() {
            Ok(root) => Ok(root.canonicalize()?),
            Err(_) if fallback_dot => Ok(PathBuf::from(".").canonicalize()?),
            Err(err) => Err(err),
        },
    }
}

fn run_open(cmd: &Workspace) -> Result {
    let Workspace::Open {
        repo_root,
        group,
        projects_root,
        worktrees_root,
        item,
        target,
        branch,
        session_id,
        resume,
        candidate,
        pin,
    } = cmd
    else {
        unreachable!()
    };
    let root = resolve_repo_root(repo_root.as_ref(), false)?;
    let flat = projects_root.is_none() && worktrees_root.is_none();
    let resolved_wt_root = if flat {
        match group.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(gid) => Some(ws::group_worktrees_root(gid)?),
            None => Some(ws::standalone_worktrees_root()?),
        }
    } else {
        worktrees_root.clone()
    };
    let resolved_target = if flat && target.is_none() {
        ws::branch_hash(branch)
    } else {
        target.clone().unwrap_or_default()
    };
    let resolved_item = if flat && item.is_none() {
        "worktree".to_string()
    } else {
        item.clone().unwrap_or_default()
    };
    Ok(json!({"checkout": ws::open(ws::OpenRequest {
        repo_root: root,
        projects_root: projects_root.clone(),
        worktrees_root: resolved_wt_root,
        item: resolved_item,
        target: resolved_target,
        branch: branch.clone(),
        session_id: *session_id,
        resume: resume.clone(),
        candidate: candidate.clone(),
        pin: pin.clone(),
        flat,
    })?}))
}

pub fn execute(cmd: &Workspace) -> Result {
    use Workspace::*;
    Ok(match cmd {
        Doctor { repo_root } => {
            let root = resolve_repo_root(repo_root.as_ref(), true)?;
            json!({"doctor": ws::doctor(&root)?})
        }
        Open { .. } => return run_open(cmd),
        Check { worktree_root } => json!({"checkout":ws::check(&worktree_root.canonicalize()?)?}),
        Finish {
            worktree_root,
            session_id,
            item,
            dry_run,
            push,
            branch,
            remote,
        } => {
            return run_finish(
                worktree_root,
                *session_id,
                item.as_ref(),
                *dry_run,
                *push,
                branch.as_deref(),
                remote,
            );
        }
        Push {
            repo_root,
            branch,
            remote,
            timeout,
        } => {
            let root = resolve_push_root(repo_root.as_ref())?;
            json!({"push": ws::push(&root, branch.as_deref(), Some(remote), Some(*timeout))?})
        }
        Scan { root, limit } => json!({"entries":ws::scan(root,ws::ScanOptions{limit:*limit})?}),
        Plan {
            root,
            targets,
            retained,
            reason,
        } => {
            json!({"plan":ws::plan(ws::PlanRequest{root:root.canonicalize()?,targets:targets.clone(),retained:retained.clone(),reason:reason.clone()})?})
        }
        Apply { plan_id } => json!({"report":ws::apply(*plan_id)?}),
        Retire { plan_id } => {
            ws::retire(*plan_id)?;
            json!({"retired":true})
        }
    })
}
