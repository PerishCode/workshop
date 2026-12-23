use crate::Result;
use clap::Subcommand;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Subcommand)]
pub enum Profile {
    Create {
        name: String,
        #[arg(long, default_value = "chromium")]
        engine: String,
        #[arg(long, default_value = "chromium")]
        channel: String,
        #[arg(long)]
        executable: Option<PathBuf>,
    },
    List,
    Show {
        name: String,
    },
    Login {
        name: String,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        engine: Option<String>,
        #[arg(long)]
        channel: Option<String>,
        #[arg(long)]
        executable: Option<PathBuf>,
    },
    Check {
        name: String,
        #[arg(long)]
        engine: Option<String>,
        #[arg(long)]
        channel: Option<String>,
        #[arg(long)]
        env: bool,
    },
    Remove {
        name: String,
        #[arg(long)]
        force: bool,
    },
}
fn now() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .to_string()
}
fn slug(name: &str) -> Result<()> {
    let bytes = name.as_bytes();
    if bytes.is_empty()
        || bytes.len() > 64
        || !bytes[0].is_ascii_lowercase() && !bytes[0].is_ascii_digit()
        || bytes
            .iter()
            .any(|b| !b.is_ascii_lowercase() && !b.is_ascii_digit() && !b"._-".contains(b))
    {
        return Err("invalid profile name, expected [a-z0-9][a-z0-9._-]{0,63}".into());
    }
    Ok(())
}
fn personal(path: &Path) -> bool {
    let value = path.to_string_lossy().to_ascii_lowercase();
    [
        "library/application support/google/chrome",
        "library/application support/chromium",
        "library/application support/brave",
        "library/application support/microsoft edge",
        "library/application support/safari",
        ".config/google-chrome",
        ".config/chromium",
        ".config/bravesoftware",
        ".config/microsoft-edge",
        ".mozilla/firefox",
    ]
    .iter()
    .any(|part| value.contains(part))
}

fn version(path: Option<&Path>) -> Option<String> {
    let path = path?;
    Command::new(path)
        .arg("--version")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
fn root(state: &Path, name: &str) -> Result<PathBuf> {
    slug(name)?;
    let path = state.join("browser-profiles").join(name);
    if personal(&path) {
        return Err("refusing to touch personal browser profiles".into());
    }
    Ok(path)
}
fn read_meta(dir: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(dir.join("meta.json"))?)?)
}
fn lock_status(dir: &Path) -> Result<Value> {
    let path = dir.join("profile.lock");
    if !path.is_file() {
        return Ok(json!({"held": false}));
    }
    let lock: Value = serde_json::from_slice(&fs::read(&path)?)?;
    let pid = lock["pid"].as_u64().unwrap_or(0);
    let alive = pid > 0
        && Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .is_ok_and(|s| s.success());
    Ok(json!({"held": alive, "pid": pid, "mode": lock["mode"], "stale": !alive}))
}
fn acquire(dir: &Path, mode: &str) -> Result<PathBuf> {
    let path = dir.join("profile.lock");
    if path.exists() {
        let status = lock_status(dir)?;
        if status["held"].as_bool() == Some(true) {
            return Err(format!("profile lock held by live PID {}", status["pid"]).into());
        }
        fs::remove_file(&path)?;
    }
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    serde_json::to_writer(
        file,
        &json!({"pid": std::process::id(), "mode": mode, "started_at": now()}),
    )?;
    Ok(path)
}
fn checked(dir: &Path, engine: Option<&str>, channel: Option<&str>) -> Result<Value> {
    if personal(dir) {
        return Err("refusing to touch personal browser profiles".into());
    }
    if !dir.is_dir() {
        return Err("managed browser profile does not exist".into());
    }
    let meta = read_meta(dir)?;
    if let Some(value) = engine
        && meta["engine"].as_str() != Some(value)
    {
        return Err("browser engine does not match managed profile".into());
    }
    if let Some(value) = channel
        && meta["channel"].as_str() != Some(value)
    {
        return Err("browser channel does not match managed profile".into());
    }
    Ok(meta)
}

pub fn preflight(state: &Path, name: &str) -> Result<Value> {
    let dir = root(state, name)?;
    let meta = checked(&dir, None, None)?;
    let lock = lock_status(&dir)?;
    if lock["held"].as_bool() == Some(true) {
        return Err(format!("profile lock held by live PID {}", lock["pid"]).into());
    }
    Ok(json!({"meta": meta, "path": dir, "lock": lock}))
}

fn profiles(state: &Path) -> Result<Vec<Value>> {
    let base = state.join("browser-profiles");
    let mut result = Vec::new();
    if !base.is_dir() {
        return Ok(result);
    }
    for item in fs::read_dir(base)? {
        let path = item?.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(meta) = read_meta(&path) else {
            continue;
        };
        result.push(json!({"name": meta["name"], "engine": meta["engine"], "channel": meta["channel"], "lock": lock_status(&path)?}));
    }
    Ok(result)
}

fn live_lock(pid: u64) -> String {
    format!("cannot remove profile locked by live PID {pid}")
}

pub fn profile(state: &Path, command: &Profile) -> Result {
    match command {
        Profile::Create {
            name,
            engine,
            channel,
            executable,
        } => {
            let dir = root(state, name)?;
            if dir.exists() {
                return Err("managed browser profile already exists".into());
            }
            fs::create_dir_all(dir.join("data"))?;
            let stamp = now();
            let found = executable.as_deref().or_else(|| Some(Path::new(channel)));
            let meta = json!({"name": name, "engine": engine, "channel": channel, "browser_version": version(found), "executable_path": executable, "created_at": stamp, "updated_at": stamp});
            fs::write(dir.join("meta.json"), serde_json::to_vec_pretty(&meta)?)?;
            Ok(json!({"name": name, "engine": engine, "channel": channel, "path": dir}))
        }
        Profile::List => Ok(json!(profiles(state)?)),
        Profile::Show { name } => {
            let dir = root(state, name)?;
            let meta = checked(&dir, None, None)?;
            Ok(json!({"meta": meta, "path": dir, "lock": lock_status(&dir)?}))
        }
        Profile::Check {
            name,
            engine,
            channel,
            env,
        } => {
            let dir = root(state, name)?;
            let meta = checked(&dir, engine.as_deref(), channel.as_deref())?;
            let lock = lock_status(&dir)?;
            if lock["held"].as_bool() == Some(true) {
                return Err(format!("profile lock held by live PID {}", lock["pid"]).into());
            }
            let stale_recovered = lock["stale"].as_bool() == Some(true);
            if stale_recovered {
                fs::remove_file(dir.join("profile.lock"))?;
            }
            let mut out = json!({"ready": true, "stale_recovered": stale_recovered, "meta": meta, "path": dir, "lock": lock});
            if *env {
                out["environment"] = json!({"WORKSHOP_BROWSER_PROFILE": name, "WORKSHOP_BROWSER_USER_DATA_DIR": dir.join("data"), "WORKSHOP_BROWSER_ENGINE": meta["engine"], "WORKSHOP_BROWSER_CHANNEL": meta["channel"]});
            }
            Ok(out)
        }
        Profile::Remove { name, force } => {
            let dir = root(state, name)?;
            let lock = lock_status(&dir)?;
            if lock["held"].as_bool() == Some(true) && !force {
                return Err(live_lock(lock["pid"].as_u64().unwrap_or(0)).into());
            }
            fs::remove_dir_all(dir)?;
            Ok(json!({"removed": name}))
        }
        Profile::Login {
            name,
            url,
            engine,
            channel,
            executable,
        } => {
            let dir = root(state, name)?;
            let meta = checked(&dir, engine.as_deref(), channel.as_deref())?;
            let lock = acquire(&dir, "login")?;
            let binary = executable
                .clone()
                .or_else(|| meta["executable_path"].as_str().map(PathBuf::from))
                .unwrap_or_else(|| PathBuf::from(meta["channel"].as_str().unwrap_or("chromium")));
            let _detected = version(Some(&binary));
            if !binary.is_file() && Command::new(&binary).arg("--version").output().is_err() {
                let _ = fs::remove_file(lock);
                return Err(format!("browser binary not found: {}", binary.display()).into());
            }
            let mut command = Command::new(binary);
            command.arg(format!("--user-data-dir={}", dir.join("data").display()));
            if let Some(url) = url {
                command.arg(url);
            }
            let status = command.status();
            let _ = fs::remove_file(lock);
            status
                .map(|s| json!({"status": s.code()}))
                .map_err(Into::into)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn rejects_bad_slugs() {
        for name in ["", "../x", "a/b", "Demo"] {
            assert!(slug(name).is_err());
        }
    }

    #[test]
    fn rejects_personal_paths() {
        for path in [
            "/tmp/Library/Application Support/Google/Chrome",
            "/tmp/Library/Application Support/Chromium",
            "/tmp/Library/Application Support/Safari",
            "/tmp/.config/microsoft-edge",
            "/tmp/.mozilla/firefox",
        ] {
            assert!(personal(Path::new(path)));
        }
    }

    #[test]
    fn locks_and_recovers_stale() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("data")).unwrap();
        fs::write(
            dir.path().join("meta.json"),
            r#"{"name":"demo","engine":"chromium","channel":"chromium"}"#,
        )
        .unwrap();
        fs::write(
            dir.path().join("profile.lock"),
            r#"{"pid":99999999,"mode":"check"}"#,
        )
        .unwrap();
        let result = checked(dir.path(), Some("chromium"), Some("chromium")).unwrap();
        assert_eq!(result["name"], "demo");
        let lock = lock_status(dir.path()).unwrap();
        assert_eq!(lock["stale"], true);
        let acquired = acquire(dir.path(), "test").unwrap();
        assert!(acquired.is_file());
    }

    #[test]
    fn rejects_live_lock_and_mismatch() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("data")).unwrap();
        fs::write(
            dir.path().join("meta.json"),
            r#"{"name":"demo","engine":"chromium","channel":"chrome"}"#,
        )
        .unwrap();
        fs::write(
            dir.path().join("profile.lock"),
            format!(r#"{{"pid":{},"mode":"login"}}"#, std::process::id()),
        )
        .unwrap();
        assert!(acquire(dir.path(), "check").is_err());
        assert!(checked(dir.path(), Some("chromium"), Some("headless-shell")).is_err());
    }

    #[test]
    fn round_trip() {
        let state = tempdir().unwrap();
        let create = Profile::Create {
            name: "demo".into(),
            engine: "chromium".into(),
            channel: "chromium".into(),
            executable: None,
        };
        profile(state.path(), &create).unwrap();
        assert_eq!(profiles(state.path()).unwrap().len(), 1);
        let check = Profile::Check {
            name: "demo".into(),
            engine: Some("chromium".into()),
            channel: Some("chromium".into()),
            env: true,
        };
        assert!(profile(state.path(), &check).is_ok());
        profile(
            state.path(),
            &Profile::Show {
                name: "demo".into(),
            },
        )
        .unwrap();
        profile(
            state.path(),
            &Profile::Remove {
                name: "demo".into(),
                force: false,
            },
        )
        .unwrap();
        assert!(root(state.path(), "demo").unwrap().exists() == false);
    }
}
