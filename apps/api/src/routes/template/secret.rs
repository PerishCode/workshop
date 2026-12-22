use super::super::*;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::{
    collections::BTreeMap,
    fs::{self, DirBuilder, OpenOptions},
    io::ErrorKind,
    path::{Path, PathBuf},
};

fn file_path(dir: &Path) -> PathBuf {
    dir.join("secrets").join("providers.json")
}

fn ensure_dir(path: &Path) -> Api<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);
    builder
        .create(path)
        .map_err(|e| Failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
        .map_err(|e| Failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(())
}

fn read_all(dir: &Path) -> Api<BTreeMap<String, String>> {
    let path = file_path(dir);
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(err) => return Err(Failure(StatusCode::INTERNAL_SERVER_ERROR, err.to_string())),
    };
    serde_json::from_str(&raw)
        .map_err(|e| Failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

fn write_all(dir: &Path, entries: &BTreeMap<String, String>) -> Api<()> {
    let target = file_path(dir);
    let parent = target.parent().ok_or_else(|| {
        Failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "invalid secret path".into(),
        )
    })?;
    ensure_dir(parent)?;
    let tmp = parent.join(format!("providers.json.tmp.{}", ProviderId::new()));
    let payload = serde_json::to_vec_pretty(entries)
        .map_err(|e| Failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let write_res = (|| -> std::io::Result<()> {
        let mut opts = OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        opts.mode(0o600);
        let mut file = opts.open(&tmp)?;
        use std::io::Write;
        file.write_all(&payload)?;
        file.sync_all()?;
        #[cfg(unix)]
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
        fs::rename(&tmp, &target)?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(Failure(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()));
    }
    Ok(())
}

pub fn mask(key: &str) -> String {
    let trimmed = key.trim();
    if trimmed.chars().count() < 8 {
        return "•••".to_string();
    }
    let head: String = trimmed.chars().take(3).collect();
    let tail: Vec<char> = trimmed.chars().rev().take(4).collect();
    let tail: String = tail.into_iter().rev().collect();
    format!("{head}…{tail}")
}

pub fn get(dir: &Path, id: ProviderId) -> Api<Option<String>> {
    let entries = read_all(dir)?;
    Ok(entries.get(&id.to_string()).cloned())
}

pub fn set(dir: &Path, id: ProviderId, key: &str) -> Api<String> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "api_key cannot be empty".into(),
        ));
    }
    let mut entries = read_all(dir)?;
    entries.insert(id.to_string(), trimmed.to_string());
    write_all(dir, &entries)?;
    Ok(mask(trimmed))
}

pub fn remove(dir: &Path, id: ProviderId) -> Api<()> {
    let mut entries = read_all(dir)?;
    if entries.remove(&id.to_string()).is_some() {
        write_all(dir, &entries)?;
    }
    Ok(())
}
