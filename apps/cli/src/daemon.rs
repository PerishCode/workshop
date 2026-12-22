use super::*;
use std::process::Stdio;
const LABEL: &str = "test.workshop.daemon";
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
    Ok(env::home_dir()
        .ok_or("missing home")?
        .join("Library/LaunchAgents/test.workshop.daemon.plist"))
}
fn domain() -> Result<String> {
    let uid = Command::new("/usr/bin/id").arg("-u").output()?;
    if !uid.status.success() {
        return Err("cannot determine uid".into());
    }
    Ok(format!(
        "gui/{}",
        String::from_utf8(uid.stdout)?.trim().parse::<u32>()?
    ))
}
pub fn checked(cmd: &mut Command) -> Result<()> {
    if !cmd.stdout(Stdio::null()).status()?.success() {
        return Err(format!("{:?} failed", cmd.get_program()).into());
    }
    Ok(())
}
fn loaded(job: &str) -> Result<bool> {
    Ok(Command::new("/bin/launchctl")
        .args(["print", job])
        .output()?
        .status
        .success())
}
pub fn down() -> Result<()> {
    let job = format!("{}/{LABEL}", domain()?);
    if loaded(&job)? {
        checked(Command::new("/bin/launchctl").args(["bootout", &job]))?;
        for _ in 0..60 {
            if !loaded(&job)? {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    Ok(())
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
    if !daemon_binary(dir, &env::current_exe()?).is_file() {
        return Err("install workshopd beside workshop".into());
    }
    let path = agent()?;
    fs::create_dir_all(dir)?;
    fs::create_dir_all(path.parent().unwrap())?;
    down()?;
    fs::write(&path, plist(dir)?)?;
    checked(
        Command::new("/bin/launchctl")
            .args(["bootstrap", &domain()?])
            .arg(path),
    )?;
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
mod tests {
    use super::*;

    #[test]
    fn upgrade_flags() {
        let parsed = Cli::try_parse_from(["workshop", "daemon", "upgrade"]).unwrap();
        let Action::Daemon(Daemon::Upgrade {
            force,
            when_idle,
            cancel,
            timeout,
            no_wait,
            restart_host,
        }) = parsed.cmd
        else {
            panic!("expected daemon upgrade");
        };
        assert!(!force);
        assert!(!when_idle);
        assert!(!cancel);
        assert_eq!(timeout, 30);
        assert!(!no_wait);
        assert!(!restart_host);

        let parsed = Cli::try_parse_from([
            "workshop",
            "daemon",
            "upgrade",
            "--force",
            "--timeout",
            "12",
            "--no-wait",
            "--restart-host",
        ])
        .unwrap();
        let Action::Daemon(Daemon::Upgrade {
            force,
            when_idle,
            cancel,
            timeout,
            no_wait,
            restart_host,
        }) = parsed.cmd
        else {
            panic!("expected daemon upgrade");
        };
        assert!(force);
        assert!(!when_idle);
        assert!(!cancel);
        assert_eq!(timeout, 12);
        assert!(no_wait);
        assert!(restart_host);

        let parsed =
            Cli::try_parse_from(["workshop", "daemon", "upgrade", "--when-idle", "--no-wait"])
                .unwrap();
        assert!(matches!(
            parsed.cmd,
            Action::Daemon(Daemon::Upgrade {
                force: false,
                when_idle: true,
                cancel: false,
                no_wait: true,
                ..
            })
        ));
        let parsed = Cli::try_parse_from(["workshop", "daemon", "upgrade", "--cancel"]).unwrap();
        assert!(matches!(
            parsed.cmd,
            Action::Daemon(Daemon::Upgrade {
                force: false,
                when_idle: false,
                cancel: true,
                ..
            })
        ));
    }

    #[test]
    fn gc_flags() {
        let parsed = Cli::try_parse_from(["workshop", "daemon", "gc"]).unwrap();
        assert!(matches!(
            parsed.cmd,
            Action::Daemon(Daemon::Gc {
                dry_run: false,
                older_than_days: 7,
                all_cargo_cache: false,
            })
        ));

        let parsed = Cli::try_parse_from([
            "workshop",
            "daemon",
            "gc",
            "--dry-run",
            "--older-than-days",
            "3",
            "--all-cargo-cache",
        ])
        .unwrap();
        assert!(matches!(
            parsed.cmd,
            Action::Daemon(Daemon::Gc {
                dry_run: true,
                older_than_days: 3,
                all_cargo_cache: true,
            })
        ));
    }

    #[test]
    fn daemon_binary_prefers_app_bundle() {
        let dir = tempfile::tempdir().unwrap();
        let cli = dir.path().join("bin/workshop");
        let sibling = dir.path().join("bin/workshopd");
        assert_eq!(daemon_binary(dir.path(), &cli), sibling);

        let bundled = dir
            .path()
            .join("WorkshopDaemon.app/Contents/MacOS/workshopd");
        fs::create_dir_all(bundled.parent().unwrap()).unwrap();
        fs::write(&bundled, "daemon").unwrap();
        assert_eq!(daemon_binary(dir.path(), &cli), bundled);
    }

    #[test]
    fn plist_preserves_associated_bundle_and_validates() {
        let dir = tempfile::tempdir().unwrap();
        let bundled = dir
            .path()
            .join("WorkshopDaemon.app/Contents/MacOS/workshopd");
        fs::create_dir_all(bundled.parent().unwrap()).unwrap();
        fs::write(&bundled, "daemon").unwrap();

        let xml = plist(dir.path()).unwrap();
        let assoc = "<key>AssociatedBundleIdentifiers</key><array><string>work.perish.workshopd</string></array>";
        assert!(xml.contains(assoc));
        assert_eq!(xml.matches("--state-dir").count(), 1);
        assert!(xml.contains(&bundled.to_string_lossy().into_owned()));
        assert!(xml.find("--state-dir").unwrap() < xml.find(assoc).unwrap());
        assert_eq!(xml.matches("<key>StandardOutPath</key>").count(), 1);
        #[cfg(target_os = "macos")]
        {
            let path = dir.path().join("agent.plist");
            fs::write(&path, &xml).unwrap();
            let out = Command::new("/usr/bin/plutil")
                .args(["-lint"])
                .arg(&path)
                .output();
            assert!(out.unwrap().status.success());
        }
    }
}
