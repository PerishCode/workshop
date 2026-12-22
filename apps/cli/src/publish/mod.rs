mod guard;
mod tree;

use super::Result;
use clap::Args;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Args)]
pub struct Publish {
    #[arg(long, default_value = "PerishCode/workshop")]
    pub repo: String,
    #[arg(long)]
    pub remote_url: Option<String>,
    #[arg(long, default_value = "main")]
    pub branch: String,
    #[arg(long)]
    pub source: Option<PathBuf>,
    #[arg(long)]
    pub exclude: Vec<String>,
    #[arg(long)]
    pub no_default_excludes: bool,
    #[arg(long)]
    pub deny: Vec<String>,
    #[arg(long, default_value = "chore: sync clean workshop snapshot")]
    pub message: String,
    #[arg(long)]
    pub allow_dirty: bool,
    #[arg(long)]
    pub no_verify: bool,
    #[arg(long)]
    pub dry_run: bool,
    #[arg(long)]
    pub require_private: bool,
    #[arg(long)]
    pub public: bool,
}

fn command(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git").current_dir(dir).args(args).output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_string()
            .into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_string())
}
fn clean(source: &Path) -> Result<()> {
    let status = command(source, &["status", "--porcelain", "--untracked-files=no"])?;
    if status.is_empty() {
        Ok(())
    } else {
        Err("source repository is dirty".into())
    }
}
fn remote_args(url: &str, args: &[&str]) -> Vec<String> {
    let mut result = Vec::new();
    if url.starts_with("https://github.com/") {
        result.extend([
            "-c".into(),
            "credential.helper=".into(),
            "-c".into(),
            "credential.helper=!gh auth git-credential".into(),
        ]);
    }
    result.extend(args.iter().map(|v| (*v).to_string()));
    result
}
fn remote(dir: &Path, url: &str, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(remote_args(url, args))
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_string()
            .into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_string())
}
fn missing_repo(stderr: &str) -> bool {
    let value = stderr.to_ascii_lowercase();
    value.contains("not found")
        || value.contains("could not find")
        || value.contains("could not resolve to a repository")
}
fn check_private(json: &str) -> Result<()> {
    let value: serde_json::Value = serde_json::from_str(json)?;
    if value["isPrivate"] == true {
        Ok(())
    } else {
        Err("target repository is not private".into())
    }
}
fn check_visibility(json: &str, require_private: bool) -> Result<String> {
    if require_private {
        check_private(json)?;
    }
    let value: serde_json::Value = serde_json::from_str(json)?;
    value["url"]
        .as_str()
        .filter(|url| !url.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "repository URL missing".into())
}
fn ensure_repo(repo: &str, require_private: bool, create_public: bool) -> Result<String> {
    let view = Command::new("gh")
        .args(["repo", "view", repo, "--json", "name,isPrivate,url"])
        .output()?;
    if view.status.success() {
        return check_visibility(&String::from_utf8(view.stdout)?, require_private);
    }
    let error = String::from_utf8_lossy(&view.stderr).to_string();
    if !missing_repo(&error) {
        return Err(error.into());
    }
    let visibility = if create_public {
        "--public"
    } else {
        "--private"
    };
    let create = Command::new("gh")
        .args(["repo", "create", repo, visibility])
        .status()?;
    if !create.success() {
        return Err("failed to create repository".into());
    }
    let output = Command::new("gh")
        .args(["repo", "view", repo, "--json", "isPrivate,url"])
        .output()?;
    if !output.status.success() {
        return Err("repository visibility check failed".into());
    }
    check_visibility(&String::from_utf8(output.stdout)?, require_private)
}
fn author_safe(value: &str, terms: &[String]) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains(".lan") || lower.contains(".local") {
        return false;
    }
    !terms
        .iter()
        .any(|term| !term.is_empty() && lower.contains(&term.to_ascii_lowercase()))
}
fn resolve_identity(repo: &str, name: &str, email: &str, terms: &[String]) -> (String, String) {
    let owner = repo
        .split('/')
        .next()
        .filter(|value| !value.is_empty())
        .unwrap_or("workshop");
    let final_name = if author_safe(name, terms) {
        name.trim().to_string()
    } else {
        owner.to_string()
    };
    let final_email = if author_safe(email, terms) {
        email.trim().to_string()
    } else {
        format!("{owner}@users.noreply.github.com")
    };
    (final_name, final_email)
}
fn identity(source: &Path, temp: &Path, repo: &str, terms: &[String]) -> Result<()> {
    let name = command(source, &["config", "user.name"]).unwrap_or_default();
    let email = command(source, &["config", "user.email"]).unwrap_or_default();
    let (final_name, final_email) = resolve_identity(repo, &name, &email, terms);
    command(temp, &["config", "user.name", &final_name])?;
    command(temp, &["config", "user.email", &final_email])?;
    Ok(())
}
fn publish_tree(
    snapshot: &tree::Snapshot,
    source: &Path,
    repo: &str,
    url: &str,
    branch: &str,
    message: &str,
) -> Result<&'static str> {
    let temp = snapshot.root.path();
    command(temp, &["init", "-q"])?;
    identity(source, temp, repo, &snapshot.terms)?;
    command(temp, &["add", "-A"])?;
    let tree = command(temp, &["write-tree"])?;
    let refspec = format!("refs/heads/{branch}");
    let existing = remote(temp, url, &["ls-remote", "--heads", url, &refspec])?;
    let commit = if existing.is_empty() {
        command(temp, &["commit-tree", &tree, "-m", message])?
    } else {
        remote(
            temp,
            url,
            &[
                "fetch",
                "-q",
                "--depth=1",
                url,
                &format!("{refspec}:refs/remotes/clean/tip"),
            ],
        )?;
        if command(temp, &["rev-parse", "refs/remotes/clean/tip^{tree}"])? == tree {
            return Ok("up_to_date");
        }
        command(
            temp,
            &[
                "commit-tree",
                &tree,
                "-p",
                "refs/remotes/clean/tip",
                "-m",
                message,
            ],
        )?
    };
    remote(temp, url, &["push", url, &format!("{commit}:{refspec}")])?;
    Ok(if existing.is_empty() {
        "created"
    } else {
        "updated"
    })
}
pub async fn execute(args: &Publish) -> Result {
    if args.public && args.require_private {
        return Err("--public conflicts with --require-private".into());
    }
    let source = match &args.source {
        Some(path) => fs::canonicalize(path)?,
        None => PathBuf::from(command(Path::new("."), &["rev-parse", "--show-toplevel"])?),
    };
    if !args.allow_dirty {
        clean(&source)?;
    }
    let snapshot = tree::snapshot(
        &source,
        &args.exclude,
        !args.no_default_excludes,
        &args.deny,
    )?;
    guard::verify(snapshot.root.path(), &snapshot.terms)?;
    if !args.no_verify {
        let checker = source.join("tools/guard/bin/guard.mjs");
        if checker.is_file() && source.join("node_modules").is_dir() {
            let status = Command::new("node")
                .current_dir(snapshot.root.path())
                .arg(&checker)
                .status()?;
            if !status.success() {
                return Err("export guard failed".into());
            }
        }
    }
    let hash = tree::tree_hash(snapshot.root.path())?;
    let url = match &args.remote_url {
        Some(value) => value.clone(),
        None if args.dry_run => format!("https://github.com/{}.git", args.repo),
        None => {
            let base = ensure_repo(&args.repo, args.require_private, args.public)?;
            let base = base.trim_end_matches('/');
            if base.ends_with(".git") {
                base.to_string()
            } else {
                format!("{base}.git")
            }
        }
    };
    let status = if args.dry_run {
        "dry_run"
    } else {
        publish_tree(
            &snapshot,
            &source,
            &args.repo,
            &url,
            &args.branch,
            &args.message,
        )?
    };
    Ok(json!({"status": status, "tree": hash, "removed": snapshot.removed, "guard": "ok"}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    fn count(remote: &Path) -> String {
        let output = Command::new("git")
            .arg("--git-dir")
            .arg(remote)
            .args(["rev-list", "--count", "refs/heads/main"])
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }

    #[test]
    fn private_json_check() {
        assert!(check_private(r#"{"isPrivate":true}"#).is_ok());
        assert!(check_private(r#"{"isPrivate":false}"#).is_err());
        assert_eq!(
            check_visibility(
                r#"{"isPrivate":false,"url":"https://github.com/demo"}"#,
                false
            )
            .unwrap(),
            "https://github.com/demo"
        );
        assert!(
            check_visibility(
                r#"{"isPrivate":false,"url":"https://github.com/demo"}"#,
                true
            )
            .is_err()
        );
    }

    #[test]
    fn missing_repo_messages() {
        assert!(missing_repo(
            "GraphQL: Could not resolve to a Repository with the name 'owner/demo'"
        ));
        assert!(missing_repo("repository not found"));
        assert!(missing_repo("could not find repository"));
        assert!(!missing_repo("authentication failed"));
        assert!(!missing_repo("network timeout"));
    }

    #[test]
    fn identity_sanitizes_lan_and_denied_emails() {
        let terms = vec!["secretcorp".to_string()];
        assert_eq!(
            resolve_identity("PerishCode/workshop", "", "dev@workstation.lan", &terms),
            (
                "PerishCode".to_string(),
                "PerishCode@users.noreply.github.com".to_string()
            )
        );
        assert_eq!(
            resolve_identity(
                "AcmeOrg/tool",
                "SecretCorp Bot",
                "bot@secretcorp.net",
                &terms
            ),
            (
                "AcmeOrg".to_string(),
                "AcmeOrg@users.noreply.github.com".to_string()
            )
        );
        assert_eq!(
            resolve_identity("PerishCode/workshop", "Ada", "ada@example.org", &terms),
            ("Ada".to_string(), "ada@example.org".to_string())
        );
    }

    #[test]
    fn local_remote_flow() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        let remote = root.path().join("remote.git");
        fs::create_dir(&source).unwrap();
        Command::new("git")
            .current_dir(&source)
            .args(["init", "-q"])
            .status()
            .unwrap();
        fs::write(source.join("file"), "one").unwrap();
        Command::new("git")
            .current_dir(&source)
            .args(["add", "."])
            .status()
            .unwrap();
        Command::new("git")
            .current_dir(&source)
            .args([
                "-c",
                "user.name=source",
                "-c",
                "user.email=source@example.test",
                "commit",
                "-qm",
                "source history",
            ])
            .status()
            .unwrap();
        Command::new("git")
            .current_dir(root.path())
            .args(["init", "--bare", "-q", remote.to_str().unwrap()])
            .status()
            .unwrap();
        let make = |message: &str| {
            let snapshot = tree::snapshot(&source, &[], false, &[]).unwrap();
            guard::verify(snapshot.root.path(), &snapshot.terms).unwrap();
            let status = publish_tree(
                &snapshot,
                &source,
                "PerishCode/workshop",
                remote.to_str().unwrap(),
                "main",
                message,
            )
            .unwrap();
            (status, count(&remote))
        };
        assert_eq!(make("clean one"), ("created", "1".into()));
        assert_eq!(make("clean one"), ("up_to_date", "1".into()));
        fs::write(source.join("file"), "two").unwrap();
        Command::new("git")
            .current_dir(&source)
            .args(["add", "."])
            .status()
            .unwrap();
        Command::new("git")
            .current_dir(&source)
            .args([
                "-c",
                "user.name=source",
                "-c",
                "user.email=source@example.test",
                "commit",
                "-qm",
                "source second",
            ])
            .status()
            .unwrap();
        assert_eq!(make("clean two"), ("updated", "2".into()));
    }
}
