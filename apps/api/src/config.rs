use crate::Result;
use std::{
    env, fs,
    net::SocketAddrV4,
    path::{Path, PathBuf},
    time::Duration,
};
pub struct Settings {
    pub codex: PathBuf,
    pub agy: PathBuf,
    pub pi: PathBuf,
    pub workshop: PathBuf,
    pub url: Option<String>,
}
pub struct Config {
    pub runtime: Option<Settings>,
    pub dir: PathBuf,
    pub bind: SocketAddrV4,
    pub host: String,
    pub web: Option<PathBuf>,
    pub inbox_timeout: Duration,
}
fn default_web_dir(dir: &Path, exe: Option<&PathBuf>) -> Option<PathBuf> {
    let bundled = exe
        .and_then(|p| p.parent())
        .map(|p| p.join("../share/workshop/web"));
    std::iter::once(dir.join("web"))
        .chain(bundled)
        .find(|p| p.join("index.html").is_file())
}
fn workshop_bin(exe: Option<PathBuf>) -> PathBuf {
    env::var_os("WORKSHOP_BIN")
        .map(PathBuf::from)
        .or_else(|| {
            exe.map(|p| p.with_file_name("workshop"))
                .filter(|p| p.is_file())
        })
        .unwrap_or_else(|| "workshop".into())
}
fn pi_bin(exe: Option<&PathBuf>) -> PathBuf {
    if let Some(explicit) = env::var_os("WORKSHOP_PI_BIN").filter(|v| !v.is_empty()) {
        return PathBuf::from(explicit);
    }
    if env::var("WORKSHOP_PI_LEGACY_BIN").ok().as_deref() == Some("1") {
        return "pi".into();
    }
    if let Some(sibling) = exe
        .map(|p| p.with_file_name("lathe"))
        .filter(|p| p.is_file())
    {
        return sibling;
    }
    if let Some(local) = env::home_dir()
        .map(|h| h.join(".local/bin/lathe"))
        .filter(|p| p.is_file())
    {
        return local;
    }
    if command_exists("lathe") {
        "lathe".into()
    } else {
        "pi".into()
    }
}

fn command_exists(name: &str) -> bool {
    let Some(path) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path).any(|dir| dir.join(name).is_file())
}
fn parse_inbox_timeout() -> Duration {
    if let Some(ms) = env::var("WORKSHOP_INBOX_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&v| v > 0)
    {
        return Duration::from_millis(ms);
    }
    if let Some(secs) = env::var("WORKSHOP_INBOX_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&v| v > 0)
    {
        return Duration::from_secs(secs);
    }
    Duration::from_secs(300)
}

fn parse_runtime(mode: &str, exe: Option<PathBuf>) -> Result<Option<Settings>> {
    let binary = |name| env::var_os(name).map(PathBuf::from);
    match mode {
        "stub" => Ok(None),
        "live" => Ok(Some(Settings {
            codex: binary("WORKSHOP_CODEX_BIN").unwrap_or_else(|| "codex".into()),
            agy: binary("WORKSHOP_AGY_BIN").unwrap_or_else(|| "agy".into()),
            pi: pi_bin(exe.as_ref()),
            workshop: workshop_bin(exe),
            url: env::var("WORKSHOP_API_URL").ok(),
        })),
        _ => Err("invalid runtime mode".into()),
    }
}
impl Config {
    pub fn parse() -> Result<Self> {
        let mut dir = env::var_os("WORKSHOP_STATE_DIR").map(PathBuf::from);
        let mut bind = env::var("WORKSHOP_BIND").unwrap_or_else(|_| "127.0.0.42:9443".into());
        let mut host = env::var("WORKSHOP_HOST").unwrap_or_else(|_| "workshop.perish".into());
        let mut web = env::var_os("WORKSHOP_WEB_DIR").map(PathBuf::from);
        let mut mode = env::var("WORKSHOP_RUNTIME_MODE").unwrap_or_else(|_| "live".into());
        let mut args = env::args().skip(1);
        while let Some(arg) = args.next() {
            let (key, value) = match arg.split_once('=') {
                Some((k, v)) => (k, v.to_owned()),
                None => (arg.as_str(), args.next().ok_or("missing argument")?),
            };
            match key {
                "--state-dir" => dir = Some(value.into()),
                "--bind" | "--listen" => bind = value,
                "--runtime-mode" => mode = value,
                "--host" => host = value,
                "--web-dir" => web = Some(value.into()),
                _ => return Err(format!("unknown argument {key}").into()),
            }
        }
        let dir = dir
            .or_else(|| env::home_dir().map(|h| h.join(".local/state/workshop")))
            .ok_or("missing state directory")?;
        let bind: SocketAddrV4 = bind.parse()?;
        if !bind.ip().is_loopback()
            || host.is_empty()
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        {
            return Err("invalid local address".into());
        }
        let exe = env::current_exe().ok();
        let web = web.or_else(|| default_web_dir(&dir, exe.as_ref()));
        let runtime = parse_runtime(&mode, exe)?;
        let inbox_timeout = parse_inbox_timeout();
        Ok(Self {
            runtime,
            dir,
            bind,
            host: host.to_ascii_lowercase(),
            web: web.map(fs::canonicalize).transpose()?,
            inbox_timeout,
        })
    }
}
