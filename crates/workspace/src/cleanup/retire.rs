use super::{Plan, Progress, Report, store::Store};
use crate::{
    Result,
    error::ensure,
    git::{hash, registered},
    ticket::{exists, read},
};
use std::fs;
use uuid::Uuid;
fn verify_report(store: &Store, plan: &Plan, id: Uuid) -> Result<()> {
    let report: Report = read(&store.report)?;
    ensure(
        report.id == id
            && report.digest == hash(serde_json::to_vec(plan)?)
            && report.complete
            && report.preserved
            && report.error.is_none()
            && report.before == plan.state
            && report.after.as_ref() == Some(&plan.state)
            && report.rows.len() == plan.targets.len(),
        "unverified report",
    )?;
    for (index, row) in report.rows.iter().enumerate() {
        ensure(
            row.path == plan.targets[index].path
                && row.status == Progress::Deleted
                && row.recovery.is_none()
                && !exists(&plan.recovery(index))?,
            "incomplete cleanup",
        )?;
    }
    Ok(())
}
pub fn retire(id: Uuid) -> Result<()> {
    let store = Store::new(id)?;
    let _lock = store.lock()?;
    let staged = exists(&store.staged)?;
    ensure(
        staged != exists(&store.plan)?,
        "missing or conflicting plan",
    )?;
    let plan = Plan::load(&store, id, staged)?;
    let state = &plan.state.checkout;
    ensure(
        !exists(&state.root)?
            && state.common_dir.canonicalize()? == state.common_dir
            && !registered(&state.common_dir, &state.root)?,
        "checkout present or registered",
    )?;
    let reported = exists(&store.report)?;
    ensure(staged || reported, "missing report")?;
    if reported {
        verify_report(&store, &plan, id)?;
    }
    if !staged {
        fs::rename(&store.plan, &store.staged)?;
    }
    if reported {
        fs::remove_file(store.report)?;
    }
    fs::remove_file(store.staged)?;
    Ok(())
}
