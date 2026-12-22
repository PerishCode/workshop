use super::{plan::*, store::Store};
use crate::{
    Result,
    error::ensure,
    files::tree,
    git::{hash, idle},
    ticket::{Lock, exists, write},
};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};
use uuid::Uuid;
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Progress {
    Started,
    Deleted,
    Failed,
    Skipped,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Row {
    pub path: PathBuf,
    pub status: Progress,
    pub reason: String,
    pub recovery: Option<PathBuf>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub id: Uuid,
    pub created: i64,
    pub digest: String,
    pub before: Snapshot,
    pub after: Option<Snapshot>,
    pub rows: Vec<Row>,
    pub estimated: u64,
    pub available: [u64; 2],
    pub preserved: bool,
    pub complete: bool,
    pub error: Option<String>,
}
fn remove(plan: &Plan, index: usize, row: &mut Row) -> Result<()> {
    let root = &plan.state.checkout.root;
    let item = &plan.targets[index];
    plan.unchanged()?;
    ensure(
        inspect_target(root, &item.path)? == item.tree,
        "target changed",
    )?;
    let target = resolve_dir(root, &item.path)?;
    let recovery = plan.recovery(index);
    ensure(!exists(&recovery)?, "recovery exists")?;
    fs::rename(target, &recovery)?;
    row.recovery = Some(recovery.clone());
    idle(&recovery)?;
    ensure(tree(&recovery, false)? == item.tree, "quarantine changed")?;
    fs::remove_dir_all(recovery)?;
    row.recovery = None;
    Ok(())
}
fn execute_row(store: &Store, plan: &Plan, report: &mut Report, index: usize) -> Result<bool> {
    let item = &plan.targets[index];
    report.rows.push(Row {
        path: item.path.clone(),
        status: Progress::Started,
        reason: "execution checkpoint".into(),
        recovery: Some(plan.recovery(index)),
    });
    write(&store.report, report, true)?;
    let row = &mut report.rows[index];
    row.recovery = None;
    match remove(plan, index, row) {
        Ok(()) => {
            row.status = Progress::Deleted;
            row.reason = plan.reason.clone();
            report.estimated += item.tree.allocated;
        }
        Err(e) => {
            let has_recovery = row.recovery.is_some();
            row.status = if has_recovery {
                Progress::Failed
            } else {
                Progress::Skipped
            };
            row.reason = e.to_string();
        }
    }
    write(&store.report, report, true)?;
    Ok(report.rows[index].recovery.is_some())
}
pub fn apply(id: Uuid) -> Result<Report> {
    let store = Store::new(id)?;
    let _lock = store.lock()?;
    ensure(
        !exists(&store.report)? && !exists(&store.staged)?,
        "plan already executed or retiring",
    )?;
    let plan = Plan::load(&store, id, false)?;
    let state = &plan.state.checkout;
    let root = &state.root;
    let before = snapshot(root)?;
    ensure(before.checkout.gitdir == state.gitdir, "checkout replaced")?;
    let _checkout = Lock::acquire(state.gitdir.join("workshop.lock"))?;
    let mut report = Report {
        id,
        created: time::OffsetDateTime::now_utc().unix_timestamp(),
        digest: hash(serde_json::to_vec(&plan)?),
        before,
        after: None,
        rows: vec![],
        estimated: 0,
        available: [fs2::available_space(root)?; 2],
        preserved: false,
        complete: false,
        error: None,
    };
    write(&store.report, &report, false)?;
    for index in 0..plan.targets.len() {
        if execute_row(&store, &plan, &mut report, index)? {
            break;
        }
    }
    let finalize = (|| -> Result<()> {
        report.after = Some(snapshot(root)?);
        report.available[1] = fs2::available_space(root)?;
        report.preserved = report.before == plan.state && plan.unchanged().is_ok();
        report.complete = report.rows.len() == plan.targets.len();
        Ok(())
    })();
    report.error = finalize.err().map(|e| e.to_string());
    write(&store.report, &report, true)?;
    Ok(report)
}
