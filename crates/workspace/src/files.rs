use crate::{Result, error::ensure, git::string, ticket::exists};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::Instant,
};
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Tree {
    pub digest: String,
    pub bytes: u64,
    pub allocated: u64,
    pub entries: usize,
    pub device: u64,
    pub inode: u64,
}
fn push_children(
    root: &Path,
    path: &Path,
    checkout: bool,
    limit: usize,
    entries: usize,
    stack: &mut Vec<PathBuf>,
) -> Result<()> {
    ensure(
        !(exists(&path.join("HEAD"))?
            && exists(&path.join("objects"))?
            && exists(&path.join("refs"))?),
        "nested bare repository",
    )?;
    let pos = stack.len();
    for entry in fs::read_dir(path)? {
        ensure(stack.len() + entries < limit, "inspection entry limit")?;
        let child = entry?.path();
        let name = string(child.file_name().unwrap().as_ref())?;
        ensure(
            (checkout && root == path) || !name.eq_ignore_ascii_case(".git"),
            "nested repository",
        )?;
        stack.push(child);
    }
    stack[pos..].sort_unstable_by(|a, b| b.cmp(a));
    Ok(())
}
pub(crate) fn tree(root: &Path, checkout: bool) -> Result<Tree> {
    let start = Instant::now();
    let first = root.symlink_metadata()?;
    ensure(
        first.is_dir() && root.canonicalize()? == root,
        "unsafe root",
    )?;
    let limit = if checkout { 199999 } else { 100000 };
    let mut result = Tree {
        digest: String::new(),
        bytes: 0,
        allocated: 0,
        entries: 0,
        device: first.dev(),
        inode: first.ino(),
    };
    let mut hash = Sha256::new();
    let mut stack = vec![root.to_owned()];
    while let Some(path) = stack.pop() {
        let m = path.symlink_metadata()?;
        ensure(
            m.dev() == first.dev() && (m.is_dir() || (m.is_file() && m.nlink() == 1)),
            "shared, mounted, linked or special file",
        )?;
        let relative = path.strip_prefix(root).unwrap();
        let ctime = (path != root).then_some((m.ctime(), m.ctime_nsec()));
        hash.update(serde_json::to_vec(&(
            relative,
            m.dev(),
            m.ino(),
            m.mode(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            ctime,
            m.nlink(),
        ))?);
        result.entries += 1;
        result.bytes += m.len();
        result.allocated += m.blocks() * 512;
        if m.is_dir() {
            push_children(root, &path, checkout, limit, result.entries, &mut stack)?;
        }
        ensure(start.elapsed().as_secs() < 15, "inspection timed out")?;
    }
    result.digest = hex::encode(hash.finalize());
    Ok(result)
}
