use super::store::Store;
use crate::{
    Result,
    error::ensure,
    files::{Tree, tree},
    git::*,
    ticket::{exists, read, write},
};
use serde::{Deserialize, Serialize};
use std::{
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
use uuid::Uuid;
#[derive(Debug, Default)]
pub struct PlanRequest {
    pub root: PathBuf,
    pub targets: Vec<PathBuf>,
    pub retained: Vec<PathBuf>,
    pub reason: String,
}
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub checkout: State,
    pub status: String,
    pub upstream: Option<String>,
    pub relation: Option<String>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Item {
    pub path: PathBuf,
    pub tree: Tree,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Plan {
    pub version: u8,
    pub id: Uuid,
    pub created: i64,
    pub state: Snapshot,
    pub targets: Vec<Item>,
    pub retained: Vec<Item>,
    pub reason: String,
}
pub(super) fn snapshot(root: &Path) -> Result<Snapshot> {
    let checkout = inspect(root)?;
    let upstream = git(root, &["rev-parse", "--abbrev-ref", "@{upstream}"]).ok();
    let relation = upstream
        .as_ref()
        .map(|_| {
            git(
                root,
                &["rev-list", "--left-right", "--count", "HEAD...@{upstream}"],
            )
        })
        .transpose()?;
    Ok(Snapshot {
        checkout,
        status: hash(status(root, &[])?),
        upstream,
        relation,
    })
}
fn valid_segment(p: &str) -> bool {
    !matches!(p, "" | "." | "..") && !p.eq_ignore_ascii_case(".git")
}
fn valid_dir(s: &str) -> bool {
    !s.contains(['*', '?', '[', ']', '{', '}', '\0', '\r', '\n', '\\'])
        && s.split('/').all(valid_segment)
}
fn validate(paths: Vec<&PathBuf>, count: usize, reason: &str) -> Result<()> {
    ensure(
        (1..=50).contains(&count) && paths.len() - count <= 50,
        "invalid selection count",
    )?;
    ensure(
        !reason.trim().is_empty() && reason.chars().count() <= 2000,
        "invalid reason",
    )?;
    for (i, path) in paths.iter().enumerate() {
        let s = string(path)?;
        ensure(valid_dir(s), "invalid literal directory")?;
        let overlaps = paths[..i]
            .iter()
            .any(|other| path.starts_with(other) || other.starts_with(path));
        ensure(!overlaps, "overlapping directories")?;
    }
    Ok(())
}
pub(super) fn resolve_dir(root: &Path, path: &Path) -> Result<PathBuf> {
    let device = root.symlink_metadata()?.dev();
    let mut current = root.to_owned();
    for part in path {
        current.push(part);
        let m = current.symlink_metadata()?;
        ensure(
            m.is_dir() && m.dev() == device && !exists(&current.join(".git"))?,
            "unsafe target or ancestor",
        )?;
    }
    ensure(
        current.canonicalize()?.as_os_str() == current.as_os_str(),
        "aliased target",
    )?;
    Ok(current)
}
pub(super) fn inspect_target(root: &Path, path: &Path) -> Result<Tree> {
    let target = resolve_dir(root, path)?;
    let name = string(path)?;
    ensure(
        git(root, &["ls-files", "-z", "--", name])?.is_empty()
            && status(root, &["--", name])?.is_empty(),
        "tracked or visible material",
    )?;
    idle(&target)?;
    tree(&target, false)
}
impl Plan {
    pub(super) fn load(store: &Store, id: Uuid, staged: bool) -> Result<Self> {
        let plan: Self = read(if staged { &store.staged } else { &store.plan })?;
        let s = &plan.state.checkout;
        ensure(
            plan.id == id
                && plan.version == 1
                && s.root.is_absolute()
                && s.common_dir.is_absolute()
                && s.gitdir.parent() == Some(s.common_dir.join("worktrees").as_path())
                && !store.plan.starts_with(&s.root),
            "invalid plan",
        )?;
        validate(
            plan.targets
                .iter()
                .chain(&plan.retained)
                .map(|i| &i.path)
                .collect(),
            plan.targets.len(),
            &plan.reason,
        )?;
        Ok(plan)
    }
    pub(super) fn unchanged(&self) -> Result<()> {
        let root = &self.state.checkout.root;
        ensure(snapshot(root)? == self.state, "checkout changed")?;
        for item in &self.retained {
            ensure(
                tree(&resolve_dir(root, &item.path)?, false)? == item.tree,
                "retained material changed",
            )?;
        }
        Ok(())
    }
    pub(super) fn recovery(&self, index: usize) -> PathBuf {
        self.state
            .checkout
            .root
            .join(&self.targets[index].path)
            .with_file_name(format!(".cleanup-{}-{index}", self.id))
    }
}
pub fn plan(req: PlanRequest) -> Result<Plan> {
    validate(
        req.targets.iter().chain(&req.retained).collect(),
        req.targets.len(),
        &req.reason,
    )?;
    let root = &req.root;
    let state = snapshot(root)?;
    let id = Uuid::new_v4();
    let store = Store::new(id)?;
    ensure(!store.plan.starts_with(root), "state inside checkout")?;
    let mut targets = Vec::new();
    for path in req.targets {
        targets.push(Item {
            tree: inspect_target(root, &path)?,
            path,
        });
    }
    let mut retained = Vec::new();
    for path in req.retained {
        retained.push(Item {
            tree: tree(&resolve_dir(root, &path)?, false)?,
            path,
        });
    }
    let plan = Plan {
        version: 1,
        id,
        created: time::OffsetDateTime::now_utc().unix_timestamp(),
        state,
        targets,
        retained,
        reason: req.reason,
    };
    plan.unchanged()?;
    write(&store.plan, &plan, false)?;
    Ok(plan)
}
