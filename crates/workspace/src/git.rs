use crate::{Result, WorkspaceError, error::ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};
pub(crate) fn hash(data: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(data))
}
pub(crate) fn string(path: &Path) -> Result<&str> {
    path.to_str()
        .ok_or(WorkspaceError::Unsafe("invalid path encoding"))
}

pub(crate) fn run(cmd: &mut Command, seconds: u64) -> Result<(ExitStatus, String, String)> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let read = |pipe: Box<dyn Read + Send>| {
        thread::spawn(move || {
            let mut out = String::new();
            let limit = 16 * 1024 * 1024;
            pipe.take(limit + 1).read_to_string(&mut out)?;
            ensure(out.len() <= limit as usize, "command output limit")?;
            Ok::<_, WorkspaceError>(out)
        })
    };
    let stdout = read(Box::new(child.stdout.take().unwrap()));
    let stderr = read(Box::new(child.stderr.take().unwrap()));
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()?
            && stdout.is_finished()
            && stderr.is_finished()
        {
            return Ok((status, stdout.join().unwrap()?, stderr.join().unwrap()?));
        }
        if start.elapsed() > Duration::from_secs(seconds) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(WorkspaceError::Unsafe("command timed out"));
        }
        thread::sleep(Duration::from_millis(3));
    }
}
pub(crate) fn idle(path: &Path) -> Result<()> {
    ensure(
        cfg!(any(target_os = "macos", target_os = "linux")),
        "unsupported process inspection",
    )?;
    let (status, out, err) = run(
        Command::new("lsof").args(["-nP", "+D", string(path)?, "-F", "p"]),
        15,
    )?;
    ensure(
        status.code() == Some(1) && out.is_empty() && err.trim().is_empty(),
        "directory busy or process inspection incomplete",
    )
}
pub(crate) fn command(root: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") {
            cmd.env_remove(key);
        }
    }
    if args[0] != "check-ignore" {
        cmd.arg("--literal-pathspecs");
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(["--no-optional-locks", "-c", "core.fsmonitor=false", "-C"])
        .arg(root)
        .args(args);
    cmd
}
pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String> {
    let mut cmd = command(root, args);
    let (status, mut out, _) = run(&mut cmd, 60)?;
    if !status.success() {
        return Err(WorkspaceError::Command(format!("git {}", args[0]), status));
    }
    if out.ends_with('\n') {
        out.pop();
    }
    Ok(out)
}
pub(crate) fn ancestor(root: &Path, older: &str, newer: &str) -> Result<bool> {
    let mut cmd = command(root, &["merge-base", "--is-ancestor", older, newer]);
    let (status, _, _) = run(&mut cmd, 60)?;
    match status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(WorkspaceError::Command("git merge-base".into(), status)),
    }
}
pub(crate) fn resolve(root: &Path, name: &str) -> Result<String> {
    git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{name}^{{commit}}"),
        ],
    )
}
pub(crate) fn reference(root: &Path, name: &str) -> Result<Option<String>> {
    if git(root, &["for-each-ref", "--format=%(refname)", name])?
        .lines()
        .any(|s| s == name)
    {
        Ok(Some(resolve(root, name)?))
    } else {
        Ok(None)
    }
}
pub(crate) fn remote(root: &Path) -> Result<bool> {
    Ok(git(root, &["remote"])?.lines().any(|r| r == "origin"))
}
pub(crate) fn origin(root: &Path) -> Result<String> {
    if remote(root)? {
        Ok(hash(git(root, &["remote", "get-url", "origin"])?))
    } else {
        Ok(hash(""))
    }
}
pub(crate) fn status(root: &Path, extra: &[&str]) -> Result<String> {
    git(
        root,
        &[
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--ignore-submodules=none",
            ][..],
            extra,
        ]
        .concat(),
    )
}
pub(crate) fn list(root: &Path) -> Result<String> {
    git(root, &["worktree", "list", "--porcelain", "-z"])
}
pub(crate) fn registered(common: &Path, root: &Path) -> Result<bool> {
    let field = format!("worktree {}", string(root)?);
    Ok(list(common)?
        .split("\0\0")
        .any(|b| b.split('\0').next() == Some(&field)))
}
pub(crate) fn primary(root: &Path) -> Result<()> {
    ensure(
        root.canonicalize()? == root
            && list(root)?.split('\0').next() == Some(&format!("worktree {}", string(root)?)),
        "expected canonical primary root",
    )
}
#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Clone)]
pub struct State {
    pub root: PathBuf,
    pub gitdir: PathBuf,
    pub common_dir: PathBuf,
    pub head_sha: String,
    pub branch: Option<String>,
}
fn pointer(path: &Path, prefix: &str, expected: &Path) -> Result<()> {
    ensure(path.symlink_metadata()?.is_file(), "invalid git pointer")?;
    let data = fs::read_to_string(path)?;
    let value = data
        .trim_end_matches('\n')
        .strip_prefix(prefix)
        .ok_or(WorkspaceError::Unsafe("invalid pointer"))?;
    ensure(
        !value.is_empty() && path.parent().unwrap().join(value).canonicalize()? == expected,
        "git pointer mismatch",
    )
}
pub(crate) fn inspect(root: &Path) -> Result<State> {
    ensure(
        root.canonicalize()?.as_os_str() == root.as_os_str(),
        "expected canonical checkout",
    )?;
    let paths = git(
        root,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
            "--git-dir",
            "--git-common-dir",
        ],
    )?;
    let parts: Vec<_> = paths.split('\n').collect();
    ensure(
        parts.len() == 3 && parts[0] == string(root)?,
        "expected exact checkout",
    )?;
    let gitdir = PathBuf::from(parts[1]);
    let common_dir = PathBuf::from(parts[2]);
    ensure(
        gitdir.canonicalize()? == gitdir
            && common_dir.canonicalize()? == common_dir
            && gitdir.parent() == Some(common_dir.join("worktrees").as_path()),
        "invalid linked checkout",
    )?;
    let marker = root.join(".git");
    pointer(&marker, "gitdir: ", &gitdir)?;
    pointer(&gitdir.join("gitdir"), "", &marker)?;
    let entries = list(root)?;
    let first = format!("worktree {}", string(root)?);
    let block = entries
        .split("\0\0")
        .skip(1)
        .find(|b| b.split('\0').next() == Some(&first))
        .ok_or(WorkspaceError::Unsafe("unregistered checkout"))?;
    let head_sha = resolve(root, "HEAD")?;
    let fields: Vec<_> = block.split('\0').collect();
    ensure(
        fields.contains(&format!("HEAD {head_sha}").as_str())
            && !fields
                .iter()
                .any(|s| matches!(s.split(' ').next(), Some("locked" | "bare" | "prunable"))),
        "unsafe registration",
    )?;
    let branch = fields
        .iter()
        .find_map(|s| s.strip_prefix("branch refs/heads/").map(String::from));
    ensure(
        branch.is_some() || fields.contains(&"detached"),
        "invalid branch",
    )?;
    Ok(State {
        root: root.into(),
        gitdir,
        common_dir,
        branch,
        head_sha,
    })
}
