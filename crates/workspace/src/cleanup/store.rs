use crate::{
    Result,
    error::ensure,
    ticket::{Lock, home, owner},
};
use std::{
    fs::DirBuilder,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::PathBuf,
};
use uuid::Uuid;
pub(super) struct Store {
    pub plan: PathBuf,
    pub report: PathBuf,
    pub staged: PathBuf,
}
impl Store {
    pub fn new(id: Uuid) -> Result<Self> {
        let dir = match std::env::var_os("WORKSHOP_CLEANUP_STATE") {
            Some(dir) => PathBuf::from(dir),
            None => home()?.join(".local/state/workshop/cleanup"),
        };
        ensure(dir.is_absolute(), "state directory must be absolute")?;
        DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
        let m = dir.symlink_metadata()?;
        ensure(
            m.is_dir() && m.mode() & 0o7777 == 0o700 && dir.canonicalize()? == dir,
            "unsafe state directory",
        )?;
        owner(&m)?;
        Ok(Self {
            plan: dir.join(format!("{id}.json")),
            report: dir.join(format!("{id}.report.json")),
            staged: dir.join(format!("{id}.retiring")),
        })
    }
    pub fn lock(&self) -> Result<Lock> {
        Lock::acquire(self.plan.with_extension("lock"))
    }
}
