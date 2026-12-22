use super::*;
use serde_json::Map;
use std::time::{Duration, SystemTime};

const STATE_FILES: [&str; 4] = [
    "workshop.db",
    "workshop.db-wal",
    "daemon.log",
    "runtime-host.log",
];

#[derive(Clone, Copy)]
enum EntryKind {
    Dir,
    File,
    Symlink,
}

impl EntryKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Dir => "dir",
            Self::File => "file",
            Self::Symlink => "symlink",
        }
    }
}

struct CacheEntry {
    name: String,
    path: PathBuf,
    kind: EntryKind,
    bytes: u64,
    age_secs: u64,
    selected: bool,
}

impl CacheEntry {
    fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "path": self.path,
            "kind": self.kind.as_str(),
            "bytes": self.bytes,
            "age_secs": self.age_secs,
        })
    }
}

struct EntryStats {
    kind: EntryKind,
    bytes: u64,
    newest_mtime: Option<SystemTime>,
}

fn max_time(current: Option<SystemTime>, candidate: Option<SystemTime>) -> Option<SystemTime> {
    match (current, candidate) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn measure_entry(root: &Path) -> std::io::Result<EntryStats> {
    let meta = fs::symlink_metadata(root)?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        return Ok(EntryStats {
            kind: EntryKind::Symlink,
            bytes: 0,
            newest_mtime: meta.modified().ok(),
        });
    }
    if ft.is_file() {
        return Ok(EntryStats {
            kind: EntryKind::File,
            bytes: meta.len(),
            newest_mtime: meta.modified().ok(),
        });
    }
    let mut bytes = 0u64;
    let mut newest = meta.modified().ok();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for item in fs::read_dir(&dir)? {
            let item = item?;
            let path = item.path();
            let child = fs::symlink_metadata(&path)?;
            newest = max_time(newest, child.modified().ok());
            let child_ft = child.file_type();
            if child_ft.is_symlink() {
                continue;
            }
            if child_ft.is_dir() {
                stack.push(path);
            } else if child_ft.is_file() {
                bytes = bytes.saturating_add(child.len());
            }
        }
    }
    Ok(EntryStats {
        kind: EntryKind::Dir,
        bytes,
        newest_mtime: newest,
    })
}

fn collect_state_files(dir: &Path) -> Map<String, Value> {
    let mut map = Map::new();
    for name in STATE_FILES {
        if let Ok(meta) = fs::symlink_metadata(dir.join(name))
            && meta.is_file()
        {
            map.insert(name.to_string(), json!(meta.len()));
        }
    }
    map
}

fn error_json(name: &str, path: &Path, err: std::io::Error) -> Value {
    json!({
        "name": name,
        "path": path,
        "error": err.to_string(),
    })
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|meta| !meta.file_type().is_symlink() && meta.is_dir())
        .unwrap_or(false)
}

fn scan_cargo_cache(
    dir: &Path,
    threshold: Duration,
    all_cargo_cache: bool,
) -> Result<(Vec<CacheEntry>, Vec<Value>)> {
    let cache_root = dir.join("cache");
    let cache_dir = cache_root.join("cargo");
    if !is_real_dir(&cache_root) || !is_real_dir(&cache_dir) {
        return Ok((Vec::new(), Vec::new()));
    }
    let now = SystemTime::now();
    let mut raw = Vec::new();
    for item in fs::read_dir(cache_dir)? {
        let item = item?;
        raw.push((item.file_name().to_string_lossy().into_owned(), item.path()));
    }
    raw.sort_by(|a, b| a.0.cmp(&b.0));
    let mut entries = Vec::with_capacity(raw.len());
    let mut errors = Vec::new();
    for (name, path) in raw {
        let stats = match measure_entry(&path) {
            Ok(stats) => stats,
            Err(err) => {
                errors.push(error_json(&name, &path, err));
                continue;
            }
        };
        let age = stats
            .newest_mtime
            .and_then(|mtime| now.duration_since(mtime).ok())
            .unwrap_or(Duration::ZERO);
        let selected = all_cargo_cache || age >= threshold;
        entries.push(CacheEntry {
            name,
            path,
            kind: stats.kind,
            bytes: stats.bytes,
            age_secs: age.as_secs(),
            selected,
        });
    }
    Ok((entries, errors))
}

fn remove_entry(entry: &CacheEntry) -> std::io::Result<()> {
    match entry.kind {
        EntryKind::Dir => fs::remove_dir_all(&entry.path),
        EntryKind::File | EntryKind::Symlink => fs::remove_file(&entry.path),
    }
}

pub fn execute(dir: &Path, dry_run: bool, older_than_days: u64, all_cargo_cache: bool) -> Result {
    let cache_dir = dir.join("cache").join("cargo");
    let threshold = Duration::from_secs(older_than_days.saturating_mul(86_400));
    let state_files = collect_state_files(dir);
    let (entries, mut errors) = scan_cargo_cache(dir, threshold, all_cargo_cache)?;
    let total_before: u64 = entries.iter().map(|e| e.bytes).sum();
    let mut kept = Vec::new();
    let mut selected = Vec::new();
    for entry in entries {
        if entry.selected {
            selected.push(entry);
        } else {
            kept.push(entry);
        }
    }
    let kept_json: Vec<Value> = kept.iter().map(CacheEntry::to_json).collect();
    if dry_run {
        let reclaimable_bytes: u64 = selected.iter().map(|e| e.bytes).sum();
        let selected_json: Vec<Value> = selected.iter().map(CacheEntry::to_json).collect();
        return Ok(json!({
            "dry_run": true,
            "state_dir": dir,
            "cache_dir": cache_dir,
            "older_than_days": older_than_days,
            "all_cargo_cache": all_cargo_cache,
            "reclaimable_bytes": reclaimable_bytes,
            "selected_entries": selected_json,
            "kept_entries": kept_json,
            "state_files": state_files,
            "cache_cargo_bytes_before": total_before,
            "cache_cargo_bytes_after": total_before,
            "errors": errors,
        }));
    }
    let mut reclaimed_bytes = 0u64;
    let mut removed_json = Vec::new();
    for entry in selected {
        match remove_entry(&entry) {
            Ok(()) => {
                reclaimed_bytes = reclaimed_bytes.saturating_add(entry.bytes);
                removed_json.push(entry.to_json());
            }
            Err(err) => errors.push(error_json(&entry.name, &entry.path, err)),
        }
    }
    let total_after = total_before.saturating_sub(reclaimed_bytes);
    Ok(json!({
        "dry_run": false,
        "state_dir": dir,
        "cache_dir": cache_dir,
        "older_than_days": older_than_days,
        "all_cargo_cache": all_cargo_cache,
        "reclaimed_bytes": reclaimed_bytes,
        "removed_entries": removed_json,
        "kept_entries": kept_json,
        "errors": errors,
        "state_files": state_files,
        "cache_cargo_bytes_before": total_before,
        "cache_cargo_bytes_after": total_after,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_run_preserves_files_and_reports_sizes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let cargo_dir = dir.join("cache").join("cargo");
        fs::create_dir_all(cargo_dir.join("crate-a").join("nested")).unwrap();
        fs::write(
            cargo_dir.join("crate-a").join("nested").join("a.bin"),
            [1u8; 128],
        )
        .unwrap();
        fs::write(cargo_dir.join("loose.bin"), [2u8; 64]).unwrap();
        fs::write(dir.join("workshop.db"), [3u8; 200]).unwrap();
        fs::write(dir.join("daemon.log"), [4u8; 50]).unwrap();

        let out = execute(dir, true, 0, false).unwrap();
        assert_eq!(out["dry_run"], true);
        assert_eq!(out["reclaimable_bytes"], 192);
        assert_eq!(out["cache_cargo_bytes_before"], 192);
        assert_eq!(out["cache_cargo_bytes_after"], 192);
        assert_eq!(out["selected_entries"].as_array().unwrap().len(), 2);
        assert_eq!(out["kept_entries"].as_array().unwrap().len(), 0);
        assert_eq!(out["state_files"]["workshop.db"], 200);
        assert_eq!(out["state_files"]["daemon.log"], 50);
        assert!(out["state_files"].get("workshop.db-wal").is_none());
        assert!(
            cargo_dir
                .join("crate-a")
                .join("nested")
                .join("a.bin")
                .exists()
        );
        assert!(cargo_dir.join("loose.bin").exists());
    }

    #[test]
    fn keeps_fresh_entries_with_default_retention_and_prunes_with_zero_or_all() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let cargo_dir = dir.join("cache").join("cargo");
        fs::create_dir_all(cargo_dir.join("fresh-entry")).unwrap();
        fs::write(cargo_dir.join("fresh-entry").join("data.bin"), [9u8; 256]).unwrap();

        let kept_run = execute(dir, false, 7, false).unwrap();
        assert_eq!(kept_run["dry_run"], false);
        assert_eq!(kept_run["reclaimed_bytes"], 0);
        assert_eq!(kept_run["removed_entries"].as_array().unwrap().len(), 0);
        assert_eq!(kept_run["kept_entries"].as_array().unwrap().len(), 1);
        assert_eq!(kept_run["cache_cargo_bytes_before"], 256);
        assert_eq!(kept_run["cache_cargo_bytes_after"], 256);
        assert!(cargo_dir.join("fresh-entry").join("data.bin").exists());

        let pruned_zero = execute(dir, false, 0, false).unwrap();
        assert_eq!(pruned_zero["reclaimed_bytes"], 256);
        assert_eq!(pruned_zero["removed_entries"].as_array().unwrap().len(), 1);
        assert_eq!(pruned_zero["kept_entries"].as_array().unwrap().len(), 0);
        assert_eq!(pruned_zero["cache_cargo_bytes_before"], 256);
        assert_eq!(pruned_zero["cache_cargo_bytes_after"], 0);
        assert!(!cargo_dir.join("fresh-entry").exists());

        fs::create_dir_all(cargo_dir.join("another-entry")).unwrap();
        fs::write(cargo_dir.join("another-entry").join("a.bin"), [7u8; 100]).unwrap();
        let pruned_all = execute(dir, false, 7, true).unwrap();
        assert_eq!(pruned_all["reclaimed_bytes"], 100);
        assert_eq!(pruned_all["removed_entries"].as_array().unwrap().len(), 1);
        assert_eq!(pruned_all["cache_cargo_bytes_before"], 100);
        assert_eq!(pruned_all["cache_cargo_bytes_after"], 0);
        assert!(!cargo_dir.join("another-entry").exists());
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let outside = dir.join("outside");
        let cargo_dir = dir.join("cache").join("cargo");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret.bin"), [5u8; 512]).unwrap();
        fs::create_dir_all(cargo_dir.join("entry")).unwrap();
        std::os::unix::fs::symlink(&outside, cargo_dir.join("entry").join("link")).unwrap();

        let out = execute(dir, false, 0, false).unwrap();
        assert_eq!(out["reclaimed_bytes"], 0);
        assert_eq!(out["removed_entries"].as_array().unwrap().len(), 1);
        assert!(outside.join("secret.bin").exists());
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_symlinked_cache_parent() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let outside = dir.join("outside");
        fs::create_dir_all(outside.join("cargo").join("victim")).unwrap();
        fs::write(
            outside.join("cargo").join("victim").join("data.bin"),
            [8u8; 256],
        )
        .unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("cache")).unwrap();

        let out = execute(dir, false, 0, true).unwrap();
        assert_eq!(out["reclaimed_bytes"], 0);
        assert_eq!(out["removed_entries"].as_array().unwrap().len(), 0);
        assert!(
            outside
                .join("cargo")
                .join("victim")
                .join("data.bin")
                .exists()
        );
    }
}
