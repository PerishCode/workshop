use crate::{
    Result,
    error::ensure,
    git::{git, string},
    ticket::exists,
};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};
#[derive(Debug)]
pub struct ScanOptions {
    pub limit: usize,
}
impl Default for ScanOptions {
    fn default() -> Self {
        Self { limit: 20 }
    }
}
#[derive(Debug, serde::Serialize)]
pub struct Inventory {
    pub paths: Vec<PathBuf>,
    pub visited: usize,
    pub truncated: bool,
}
fn is_candidate(name: Option<&str>) -> bool {
    matches!(
        name,
        Some(
            "node_modules"
                | "target"
                | "dist"
                | ".next"
                | ".turbo"
                | ".cache"
                | "build"
                | "coverage"
                | ".nuxt"
                | ".output"
                | "__pycache__"
                | ".venv"
        )
    )
}
fn is_untracked_ignored(dir: &Path, path: &Path) -> Result<bool> {
    Ok(!exists(&path.join(".git"))?
        && git(dir, &["check-ignore", "-q", "--", string(path)?]).is_ok()
        && git(dir, &["ls-files", "-z", "--", string(path)?])?.is_empty())
}
fn scan_dir(
    root: &Path,
    dir: &Path,
    depth: usize,
    opts: &ScanOptions,
    start: Instant,
    queue: &mut VecDeque<(PathBuf, usize)>,
    paths: &mut Vec<PathBuf>,
    visited: &mut usize,
) -> Result<bool> {
    if !dir.symlink_metadata()?.is_dir() {
        return Ok(false);
    }
    for entry in fs::read_dir(dir)? {
        if *visited >= 1000 || paths.len() >= opts.limit || start.elapsed().as_secs() >= 60 {
            return Ok(true);
        }
        *visited += 1;
        let entry = entry?;
        if !entry.file_type()?.is_dir() || entry.file_name() == ".git" {
            continue;
        }
        let path = entry.path();
        if !is_candidate(entry.file_name().to_str()) {
            if depth < 1 {
                queue.push_back((path, depth + 1));
            }
            continue;
        }
        if is_untracked_ignored(dir, &path)? {
            paths.push(path.strip_prefix(root).unwrap().to_owned());
        }
    }
    Ok(false)
}
pub fn scan(root: &Path, opts: ScanOptions) -> Result<Inventory> {
    ensure((1..=100).contains(&opts.limit), "invalid scan limit")?;
    let root = root.canonicalize()?;
    let start = Instant::now();
    let mut queue = VecDeque::from([(root.clone(), 0)]);
    let mut paths = Vec::new();
    let mut visited = 0;
    let mut truncated = false;
    while let Some((dir, depth)) = queue.pop_front() {
        if scan_dir(
            &root,
            &dir,
            depth,
            &opts,
            start,
            &mut queue,
            &mut paths,
            &mut visited,
        )? {
            truncated = true;
            break;
        }
    }
    paths.sort();
    Ok(Inventory {
        paths,
        visited,
        truncated,
    })
}
