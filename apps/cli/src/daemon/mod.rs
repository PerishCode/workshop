use super::*;
use std::process::Stdio;
const LABEL: &str = "work.perish.workshopd";
const LEGACY_LABEL: &str = "test.workshop.daemon";
const AGENT_PLIST: &str = "Library/LaunchAgents/work.perish.workshopd.plist";
const LEGACY_AGENT_PLIST: &str = "Library/LaunchAgents/test.workshop.daemon.plist";
fn diagnostic_line(entry: &Value) -> String {
    let metrics = [
        ("duration_ms", entry["duration_ms"].as_u64()),
        ("count", entry["count"].as_u64()),
        ("bytes", entry["bytes"].as_u64()),
    ]
    .into_iter()
    .filter_map(|(name, value)| {
        value
            .filter(|value| *value != 0)
            .map(|value| format!(" {name}={value}"))
    })
    .collect::<String>();
    let route = entry["route"]
        .as_str()
        .map_or(String::new(), |value| format!(" route={value}"));
    let detail = entry["detail"]
        .as_str()
        .map_or(String::new(), |v| format!(" {v}"));
    format!(
        "\n{} {}{}{}{}",
        entry["at"].as_str().unwrap_or(""),
        entry["kind"].as_str().unwrap_or(""),
        route,
        metrics,
        detail
    )
}
#[derive(Subcommand)]
pub enum Daemon {
    Up,
    Down,
    Status,
    Logs,
    Diag {
        #[arg(long, default_value_t = 50)]
        limit: usize,
        #[arg(long)]
        kind: Option<String>,
    },
    Upgrade {
        #[arg(long)]
        force: bool,
        #[arg(long)]
        when_idle: bool,
        #[arg(long)]
        cancel: bool,
        #[arg(long, default_value_t = 30)]
        timeout: u64,
        #[arg(long)]
        no_wait: bool,
        #[arg(long)]
        restart_host: bool,
    },
    Gc {
        #[arg(long)]
        dry_run: bool,
        #[arg(long, default_value_t = 7)]
        older_than_days: u64,
        #[arg(long)]
        all_cargo_cache: bool,
    },
}
pub fn agent() -> Result<PathBuf> {
    Ok(env::home_dir().ok_or("missing home")?.join(AGENT_PLIST))
}
pub(crate) fn target_user_ids(
    euid: u32,
    sudo_uid: Option<&str>,
    sudo_gid: Option<&str>,
) -> Option<(u32, Option<u32>)> {
    if euid != 0 {
        return Some((euid, None));
    }
    let uid = sudo_uid?.parse().ok().filter(|uid| *uid != 0)?;
    let gid = sudo_gid.and_then(|gid| gid.parse().ok());
    Some((uid, gid))
}
fn current_euid() -> Result<u32> {
    let uid = Command::new("/usr/bin/id").arg("-u").output()?;
    if !uid.status.success() {
        return Err("cannot determine uid".into());
    }
    Ok(String::from_utf8(uid.stdout)?.trim().parse()?)
}
fn legacy_agent() -> Result<PathBuf> {
    Ok(env::home_dir()
        .ok_or("missing home")?
        .join(LEGACY_AGENT_PLIST))
}
fn domain() -> Result<Option<String>> {
    let ids = target_user_ids(
        current_euid()?,
        env::var("SUDO_UID").ok().as_deref(),
        env::var("SUDO_GID").ok().as_deref(),
    );
    Ok(ids.map(|(uid, _)| format!("gui/{uid}")))
}
fn root_message() {
    eprintln!(
        "system network configured; run 'workshop daemon up' as your normal user to start the daemon"
    );
}
pub fn checked(cmd: &mut Command) -> Result<()> {
    if !cmd.stdout(Stdio::null()).status()?.success() {
        return Err(format!("{:?} failed", cmd.get_program()).into());
    }
    Ok(())
}
fn run_cmd(program: &str, args: &[&str]) -> Result<bool> {
    Ok(Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?
        .success())
}
fn wait_unloaded<F>(job: &str, run: &mut F) -> Result<()>
where
    F: FnMut(&str, &[&str]) -> Result<bool>,
{
    for _ in 0..60 {
        if !run("/bin/launchctl", &["print", job])? {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Ok(())
}
pub(crate) fn cleanup_legacy_with<F>(domain: &str, legacy: &Path, run: &mut F) -> Result<()>
where
    F: FnMut(&str, &[&str]) -> Result<bool>,
{
    let job = format!("{domain}/{LEGACY_LABEL}");
    let exists = legacy.try_exists()?;
    let loaded = run("/bin/launchctl", &["print", &job])?;
    if !exists && !loaded {
        return Ok(());
    }
    let _ = run("/bin/launchctl", &["bootout", &job]);
    if loaded {
        wait_unloaded(&job, run)?;
    }
    if legacy.try_exists()? {
        fs::remove_file(legacy)?;
    }
    Ok(())
}
pub(crate) fn down_with<F>(domain: &str, legacy: &Path, run: &mut F) -> Result<()>
where
    F: FnMut(&str, &[&str]) -> Result<bool>,
{
    cleanup_legacy_with(domain, legacy, run)?;
    let job = format!("{domain}/{LABEL}");
    if !run("/bin/launchctl", &["print", &job])? {
        return Ok(());
    }
    if !run("/bin/launchctl", &["bootout", &job])? {
        return Err("/bin/launchctl failed".into());
    }
    wait_unloaded(&job, run)
}
pub(crate) fn up_with<F>(
    domain: &str,
    current: &Path,
    legacy: &Path,
    content: &str,
    owner: Option<(u32, Option<u32>)>,
    mut run: F,
) -> Result<()>
where
    F: FnMut(&str, &[&str]) -> Result<bool>,
{
    down_with(domain, legacy, &mut run)?;
    fs::write(current, content)?;
    if let Some((uid, gid)) = owner {
        std::os::unix::fs::chown(current, Some(uid), gid)?;
    }
    let target = current.to_str().ok_or("invalid path")?;
    if !run("/bin/launchctl", &["bootstrap", domain, target])? {
        return Err("/bin/launchctl failed".into());
    }
    Ok(())
}
pub fn down() -> Result<()> {
    let Some(domain) = domain()? else {
        root_message();
        return Ok(());
    };
    down_with(&domain, &legacy_agent()?, &mut run_cmd)
}
fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn escaped(path: &Path) -> Result<String> {
    Ok(xml(path.to_str().ok_or("invalid path")?))
}
pub fn daemon_binary(dir: &Path, cli_exe: &Path) -> PathBuf {
    let bundled = dir.join("WorkshopDaemon.app/Contents/MacOS/workshopd");
    if bundled.is_file() {
        bundled
    } else {
        cli_exe.with_file_name("workshopd")
    }
}
pub fn plist(dir: &Path) -> Result<String> {
    let binary = daemon_binary(dir, &env::current_exe()?);
    let config = workshop_tls::network::launch_agent(
        binary.to_str().ok_or("invalid binary path")?,
        &CaConfig::default(),
    );
    let log = escaped(&dir.join("daemon.log"))?;
    let path =
        env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin".into());
    let mut args = format!(
        "<string>--state-dir</string><string>{}</string>",
        escaped(dir)?
    );
    if let Some(web) = env::var_os("WORKSHOP_WEB_DIR") {
        args.push_str(&format!(
            "<string>--web-dir</string><string>{}</string>",
            escaped(&std::path::absolute(web)?)?
        ))
    }
    let env_xml = format!(
        "<key>EnvironmentVariables</key><dict><key>PATH</key><string>{}</string></dict>",
        xml(&path)
    );
    Ok(config.replacen(
        "</array>",
        &format!(
            "{args}</array>{env_xml}<key>StandardOutPath</key><string>{log}</string><key>StandardErrorPath</key><string>{log}</string>"
        ),
        1,
    ))
}
pub fn up(dir: &Path) -> Result<()> {
    let Some(domain) = domain()? else {
        root_message();
        return Ok(());
    };
    if !daemon_binary(dir, &env::current_exe()?).is_file() {
        return Err("install workshopd beside workshop".into());
    }
    let path = agent()?;
    let legacy = legacy_agent()?;
    let content = plist(dir)?;
    fs::create_dir_all(dir)?;
    fs::create_dir_all(path.parent().unwrap())?;
    let euid = current_euid()?;
    let owner = target_user_ids(
        euid,
        env::var("SUDO_UID").ok().as_deref(),
        env::var("SUDO_GID").ok().as_deref(),
    )
    .filter(|_| euid == 0);
    up_with(&domain, &path, &legacy, &content, owner, run_cmd)?;
    if let Some((uid, gid)) = owner {
        std::os::unix::fs::chown(dir, Some(uid), gid)?;
        for file in [
            CertPaths::new(dir).ca_cert,
            CertPaths::new(dir).ca_key,
            CertPaths::new(dir).leaf_cert,
            CertPaths::new(dir).leaf_key,
        ] {
            if file.try_exists()? {
                std::os::unix::fs::chown(file, Some(uid), gid)?;
            }
        }
    }
    if let Some(hint) = system::legacy_network_hint(Path::new(system::LEGACY_NETWORK)) {
        eprintln!("{hint}");
    }
    let addr = std::net::SocketAddr::from((CaConfig::default().ip, CaConfig::default().port));
    let ca = CertPaths::new(dir).ca_cert;
    for _ in 0..100 {
        if ca.is_file()
            && std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(50))
                .is_ok()
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Ok(())
}
pub async fn execute(cli: &Cli, dir: &Path, action: &Daemon) -> Result {
    match action {
        Daemon::Logs => return Ok(json!(fs::read_to_string(dir.join("daemon.log"))?)),
        Daemon::Diag { limit, kind } => {
            let client = client::Client::new(cli, dir)?;
            let mut path = format!("diagnostics/client?limit={}", (*limit).clamp(1, 500));
            if kind
                .as_ref()
                .is_some_and(|kind| !kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
            {
                return Err("invalid diagnostic kind".into());
            }
            if let Some(kind) = kind {
                path.push_str("&kind=");
                path.push_str(kind);
            }
            let result = client.get(&path).await?;
            if cli.json {
                return Ok(result);
            }
            let entries = result["entries"].as_array().map_or(0, Vec::len);
            let mut counts = std::collections::BTreeMap::new();
            for kind in result["entries"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|entry| entry["kind"].as_str())
            {
                *counts.entry(kind).or_insert(0usize) += 1;
            }
            let summary = counts
                .into_iter()
                .map(|(kind, count)| format!("{kind}={count}"))
                .collect::<Vec<_>>()
                .join(", ");
            let path = result["path"].as_str().unwrap_or("");
            let mut output = format!("path: {path}\nentries: {entries}");
            if !summary.is_empty() {
                output.push_str(&format!("\nby kind: {summary}"));
            }
            for entry in result["entries"].as_array().into_iter().flatten() {
                output.push_str(&diagnostic_line(entry));
            }
            return Ok(json!(output));
        }
        Daemon::Down => {
            down()?;
            return Ok(json!({"stopped":true}));
        }
        Daemon::Up => up(dir)?,
        Daemon::Status => {}
        Daemon::Upgrade {
            force,
            when_idle,
            cancel,
            timeout,
            no_wait,
            restart_host,
        } => {
            return upgrade(
                cli,
                dir,
                *force,
                *when_idle,
                *cancel,
                *timeout,
                *no_wait,
                *restart_host,
            )
            .await;
        }
        Daemon::Gc {
            dry_run,
            older_than_days,
            all_cargo_cache,
        } => return gc::execute(dir, *dry_run, *older_than_days, *all_cargo_cache),
    }
    for i in 0..50 {
        let response = match client::Client::new(cli, dir) {
            Ok(client) => client.get("health").await,
            Err(e) => Err(e),
        };
        if response.is_ok() || i == 49 || matches!(action, Daemon::Status) {
            return response;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await
    }
    unreachable!()
}

async fn wait_idle(client: &client::Client, old: &Value) -> Result {
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let Ok(status) = client.get("health").await else {
            continue;
        };
        if status["boot_id"] != *old {
            return Ok(status);
        }
        if status["upgrade_state"] == "idle" {
            let err = status["upgrade_error"]
                .as_str()
                .unwrap_or("queued upgrade was cancelled");
            return Err(err.into());
        }
    }
}

async fn upgrade(
    cli: &Cli,
    dir: &Path,
    force: bool,
    when_idle: bool,
    cancel: bool,
    timeout: u64,
    no_wait: bool,
    restart_host: bool,
) -> Result {
    if cancel && (force || when_idle || restart_host) {
        return Err(
            "--cancel cannot be combined with --force, --when-idle, or --restart-host".into(),
        );
    }
    if force && when_idle {
        return Err("--force cannot be combined with --when-idle".into());
    }
    let client = client::Client::new(cli, dir)?;
    if cancel {
        return client.delete("daemon/upgrade").await;
    }
    let before = client.get("health").await?;
    let body = json!({
        "force": force,
        "when_idle": when_idle,
        "timeout_secs": timeout,
        "restart_host": restart_host,
    });
    let result = client.post("daemon/upgrade", body).await?;
    if no_wait {
        return Ok(result);
    }
    let old = before["boot_id"].clone();
    if when_idle {
        return wait_idle(&client, &old).await;
    }
    let ticks = timeout.saturating_add(5).max(1) * 10;
    for _ in 0..ticks {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let Ok(status) = client.get("health").await else {
            continue;
        };
        if status["boot_id"] != old {
            return Ok(status);
        }
        if !force
            && status["upgrade_state"] == "idle"
            && let Some(err) = status["upgrade_error"].as_str()
        {
            return Err(format!("{err}; try --force").into());
        }
    }
    Err("upgrade did not restart before timeout, try --force or --when-idle".into())
}

#[cfg(test)]
mod tests;
