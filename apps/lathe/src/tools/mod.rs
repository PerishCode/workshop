pub mod bash;
pub mod edit;
pub mod fs;
pub mod regex;
pub mod registry;
pub mod search;
pub mod workshop;

use std::path::{Path, PathBuf};

pub fn resolve_inside(root: &Path, raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("path must not be empty".into());
    }
    let root_canon = root
        .canonicalize()
        .map_err(|err| format!("workspace root invalid: {err}"))?;
    let candidate = Path::new(trimmed);
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root_canon.join(candidate)
    };
    let resolved = canonicalize_or_parent(&joined)?;
    if !resolved.starts_with(&root_canon) {
        return Err(format!(
            "path escapes allowed root {}: {}",
            root_canon.display(),
            resolved.display()
        ));
    }
    Ok(resolved)
}

pub fn canonicalize_or_parent(path: &Path) -> Result<PathBuf, String> {
    if let Ok(canon) = path.canonicalize() {
        return Ok(canon);
    }
    let mut missing = Vec::new();
    let mut cur = path;
    loop {
        if let Ok(base) = cur.canonicalize() {
            let mut full = base;
            for part in missing.into_iter().rev() {
                full.push(part);
            }
            return Ok(full);
        }
        let Some(name) = cur.file_name() else {
            return Err(format!("cannot resolve path: {}", path.display()));
        };
        missing.push(name.to_os_string());
        cur = cur
            .parent()
            .ok_or_else(|| format!("cannot resolve path: {}", path.display()))?;
    }
}
