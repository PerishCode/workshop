use super::Result;
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path, process::Command};

pub struct Snapshot {
    pub root: tempfile::TempDir,
    pub terms: Vec<String>,
    pub removed: Vec<String>,
}

fn git(source: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .current_dir(source)
        .args(args)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_string()
            .into());
    }
    Ok(String::from_utf8(output.stdout)?.trim_end().to_string())
}
fn git_bytes(source: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .current_dir(source)
        .args(args)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_string()
            .into());
    }
    Ok(output.stdout)
}

fn excluded(path: &str, excludes: &[String], removed: &BTreeSet<String>) -> bool {
    excludes
        .iter()
        .any(|item| path == item || path.starts_with(&format!("{item}/")))
        || removed
            .iter()
            .any(|item| path == item || path.starts_with(&format!("{item}/")))
}

fn overlay(source: &Path, defaults: bool) -> Result<(BTreeSet<String>, Vec<String>)> {
    let mut removed = BTreeSet::new();
    let mut terms = Vec::new();
    if !defaults {
        return Ok((removed, terms));
    }
    removed.insert(".forgejo".into());
    let names = git(source, &["ls-tree", "--name-only", "HEAD:skills"]).unwrap_or_default();
    for name in names
        .lines()
        .filter(|name| !matches!(*name, "workshop" | "lathe") && !name.is_empty())
    {
        removed.insert(format!("skills/{name}"));
        terms.push(name.to_string());
        if let Some(first) = name.split('.').next() {
            if first.len() >= 4 {
                terms.push(first.to_string());
            }
        }
    }
    let tools = git(source, &["ls-tree", "--name-only", "HEAD:tools"]).unwrap_or_default();
    for tool in tools.lines().filter(|value| !value.is_empty()) {
        let path = format!("tools/{tool}");
        let package = format!("{path}/package.json");
        let text = git(source, &["show", &format!("HEAD:{package}")]).unwrap_or_default();
        let skill = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v["skill"].as_str().map(str::to_string));
        if skill.is_some_and(|value| removed.contains(&format!("skills/{value}"))) {
            removed.insert(path.clone());
            let deny = format!("{path}/resources/denylist.json");
            if let Ok(text) = git(source, &["show", &format!("HEAD:{deny}")])
                && let Ok(values) = serde_json::from_str::<Vec<String>>(&text)
            {
                terms.extend(values);
            }
        }
    }
    Ok((removed, terms))
}

fn write_file(root: &Path, path: &str, data: &[u8], executable: bool) -> Result<()> {
    let target = root.join(path);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&target, data)?;
    if executable {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
        }
    }
    Ok(())
}

fn trim_lock(path: &Path, tools: &[String]) -> Result<()> {
    if tools.is_empty() {
        return Ok(());
    }
    let file = path.join("pnpm-lock.yaml");
    if !file.is_file() {
        return Ok(());
    }
    let lines = fs::read_to_string(&file)?
        .lines()
        .map(str::to_string)
        .collect::<Vec<_>>();
    let mut output = Vec::new();
    let mut skip = false;
    for line in lines {
        if !skip && line.starts_with("  tools/") && line.ends_with(':') {
            if tools.iter().any(|tool| line == format!("  tools/{tool}:")) {
                skip = true;
                continue;
            }
        }
        if skip {
            if line.is_empty() || line.starts_with("    ") {
                continue;
            }
            skip = false;
        }
        output.push(line);
    }
    fs::write(file, format!("{}\n", output.join("\n")))?;
    Ok(())
}

pub fn snapshot(
    source: &Path,
    excludes: &[String],
    defaults: bool,
    extra: &[String],
) -> Result<Snapshot> {
    let (mut removed, mut terms) = overlay(source, defaults)?;
    for item in excludes {
        removed.insert(item.trim_end_matches('/').to_string());
    }
    terms.extend(extra.iter().cloned());
    let root = tempfile::tempdir()?;
    let entries = git_bytes(source, &["ls-tree", "-r", "-z", "HEAD"])?;
    for entry in entries
        .split(|value| *value == 0)
        .filter(|value| !value.is_empty())
    {
        let separator = entry
            .iter()
            .position(|value| *value == b'\t')
            .ok_or("invalid git tree entry")?;
        let (header, raw_path) = entry.split_at(separator);
        let raw_path = &raw_path[1..];
        let mode = header
            .split(|value| *value == b' ')
            .next()
            .ok_or("invalid git tree mode")?;
        let path = std::str::from_utf8(raw_path)?;
        if excluded(path, excludes, &removed) {
            continue;
        }
        let data = git_bytes(source, &["show", &format!("HEAD:{path}")])?;
        write_file(root.path(), path, &data, mode == b"100755")?;
    }
    let tools = removed
        .iter()
        .filter_map(|item| item.strip_prefix("tools/").map(str::to_string))
        .collect::<Vec<_>>();
    trim_lock(root.path(), &tools)?;
    Ok(Snapshot {
        root,
        terms,
        removed: removed.into_iter().collect(),
    })
}

pub fn tree_hash(root: &Path) -> Result<String> {
    git(root, &["init", "-q"])?;
    git(root, &["add", "-A"])?;
    git(root, &["write-tree"])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn excludes_requested_paths() {
        let root = tempfile::tempdir().unwrap();
        Command::new("git")
            .current_dir(root.path())
            .args(["init", "-q"])
            .status()
            .unwrap();
        fs::create_dir_all(root.path().join("skills/workshop")).unwrap();
        fs::write(root.path().join("skills/workshop/a"), "ok").unwrap();
        fs::create_dir_all(root.path().join("skills/lathe")).unwrap();
        fs::write(root.path().join("skills/lathe/a"), "ok").unwrap();
        fs::create_dir_all(root.path().join("skills/acme.overlay")).unwrap();
        fs::write(root.path().join("skills/acme.overlay/a"), "x").unwrap();
        fs::write(root.path().join("secret"), "x").unwrap();
        Command::new("git")
            .current_dir(root.path())
            .args(["add", "."])
            .status()
            .unwrap();
        Command::new("git")
            .current_dir(root.path())
            .args([
                "-c",
                "user.name=x",
                "-c",
                "user.email=x@y",
                "commit",
                "-qm",
                "x",
            ])
            .status()
            .unwrap();
        let snap = snapshot(root.path(), &["secret".into()], true, &[]).unwrap();
        assert!(snap.root.path().join("skills/workshop/a").is_file());
        assert!(snap.root.path().join("skills/lathe/a").is_file());
        assert!(!snap.root.path().join("skills/acme.overlay").exists());
        assert!(snap.terms.iter().any(|t| t == "acme.overlay"));
        assert!(snap.terms.iter().any(|t| t == "acme"));
        assert!(!snap.terms.iter().any(|t| t == "lathe"));
        assert!(!snap.root.path().join("secret").exists());
    }

    #[test]
    fn trims_lock_importer_block() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("pnpm-lock.yaml");
        fs::write(&file, "importers:\n  tools/ops:\n    devDependencies:\n      x: 1\n  tools/guard:\n    devDependencies:\n      y: 2\npackages:\n  x: 1\n").unwrap();
        trim_lock(root.path(), &["ops".into()]).unwrap();
        let text = fs::read_to_string(file).unwrap();
        assert!(!text.contains("tools/ops:"));
        assert!(!text.contains("devDependencies:\n      x: 1"));
        assert!(text.contains("tools/guard:"));
        assert!(text.contains("packages:"));
    }
}
