use crate::{
    Result, Upstream, WorkspaceError,
    error::ensure,
    git::*,
    source::{sha, valid},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
};
use uuid::Uuid;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    pub item: String,
    pub target: String,
    pub branch: String,
    pub root: PathBuf,
    pub gitdir: PathBuf,
    pub common_dir: PathBuf,
    pub origin_sha256: String,
    pub session_id: Uuid,
    pub base: String,
    pub upstream: Upstream,
    pub fetched_at: i64,
    pub owned_parent: Option<String>,
    pub candidate: Option<String>,
    #[serde(default)]
    pub flat: bool,
}
pub(crate) fn exists(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
pub(crate) fn owner(meta: &fs::Metadata) -> Result<()> {
    let id = Command::new("id").arg("-u").output()?;
    ensure(
        id.status.success() && String::from_utf8_lossy(&id.stdout).trim() == meta.uid().to_string(),
        "unexpected owner",
    )
}
pub(crate) fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let m = path.symlink_metadata()?;
    ensure(
        m.is_file() && m.nlink() == 1 && m.mode() & 0o7777 == 0o600 && m.len() <= 4194304,
        "unsafe record",
    )?;
    owner(&m)?;
    Ok(serde_json::from_reader(File::open(path)?)?)
}
pub(crate) fn write(path: &Path, value: &impl Serialize, replace: bool) -> Result<()> {
    let tmp = path.with_extension(Uuid::new_v4().to_string());
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| {
        serde_json::to_writer(&file, value)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        if !replace {
            ensure(!exists(path)?, "record exists")?;
        }
        fs::rename(&tmp, path)?;
        File::open(path.parent().unwrap())?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub(crate) fn component(value: &str) -> Result<()> {
    ensure(
        value
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "invalid component",
    )
}
pub(crate) fn identity(dir: &Path) -> Result<String> {
    let m = dir.symlink_metadata()?;
    ensure(m.is_dir() && dir.canonicalize()? == dir, "unsafe directory")?;
    Ok(format!("{}/{}/{:?}", m.dev(), m.ino(), m.created().ok()))
}
fn baseline(root: &Path, t: &Ticket) -> Result<bool> {
    if t.candidate.is_some() || t.base == t.upstream.head {
        return Ok(true);
    }
    Ok(resolve(root, &t.upstream.head).is_ok() && ancestor(root, &t.upstream.head, &t.base)?)
}
pub(crate) fn owned(root: &Path, closing: bool) -> Result<(Ticket, State)> {
    let state = inspect(root)?;
    let t: Ticket = read(&state.gitdir.join("workshop.json"))?;
    component(&t.item)?;
    component(&t.target)?;
    valid(root, &t.branch)?;
    valid(root, &t.upstream.branch)?;
    let suffix = if t.flat {
        PathBuf::from(&t.target)
    } else {
        Path::new(&t.item).join(&t.target)
    };
    ensure(
        t.root == root
            && root.ends_with(&suffix)
            && state.gitdir == t.gitdir
            && state.common_dir == t.common_dir
            && origin(root)? == t.origin_sha256,
        "ownership mismatch",
    )?;
    ensure(
        (closing && state.branch.is_none()) || state.branch.as_ref() == Some(&t.branch),
        "branch mismatch",
    )?;
    ensure(
        t.branch != t.upstream.branch
            && t.candidate.as_ref() != Some(&t.branch)
            && !t.session_id.is_nil()
            && t.fetched_at > 0
            && sha(&t.upstream.head)
            && sha(&t.base)
            && resolve(root, &t.base)? == t.base
            && baseline(root, &t)?,
        "invalid ticket",
    )?;
    Ok((t, state))
}
pub(crate) struct Lock(PathBuf, File);
impl Lock {
    pub fn acquire(path: PathBuf) -> Result<Self> {
        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)?;
        let lock = Self(path, file);
        fs2::FileExt::try_lock_exclusive(&lock.1)?;
        Ok(lock)
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        if let (Ok(a), Ok(b)) = (self.0.symlink_metadata(), self.1.metadata())
            && a.ino() == b.ino()
            && a.dev() == b.dev()
        {
            let _ = fs::remove_file(&self.0);
        }
    }
}
pub(crate) fn home() -> Result<PathBuf> {
    std::env::home_dir().ok_or(WorkspaceError::Unsafe("missing home directory"))
}
