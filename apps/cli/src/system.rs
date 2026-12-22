use super::*;
use daemon::checked;
use std::{
    io::{self, Write},
    process::Stdio,
};
use workshop_tls::{codesign, ensure_ca, ensure_leaf, network as net, trust};

const HOSTS: &str = "/etc/hosts";
const PF: &str = "/etc/pf.conf";
const ANCHOR: &str = "/etc/pf.anchors/workshop";
const NETWORK: &str = "/Library/LaunchDaemons/work.perish.workshop.network.plist";
const JOB: &str = "system/work.perish.workshop.network";
pub(crate) const LEGACY_NETWORK: &str = "/Library/LaunchDaemons/test.workshop.network.plist";
const LEGACY_JOB: &str = "system/test.workshop.network";
#[derive(Subcommand)]
pub enum Ca {
    Init,
    Install,
    Uninstall,
    Status,
}
struct Elevated;
impl trust::Runner for Elevated {
    fn run(&mut self, cmd: Command) -> io::Result<bool> {
        Ok(Command::new("/usr/bin/sudo")
            .arg(cmd.get_program())
            .args(cmd.get_args())
            .stdout(Stdio::null())
            .status()?
            .success())
    }
}
pub fn ca(dir: &Path, action: &Ca) -> Result {
    let p = CertPaths::new(dir);
    if matches!(action, Ca::Init | Ca::Install) {
        ensure_ca(&p)?;
        ensure_leaf(&p, &CaConfig::default())?;
    }
    let path = &p.ca_cert;
    match action {
        Ca::Install if !trust::install_ca(&mut Elevated, path)? => {
            return Err("trust installation failed".into());
        }
        Ca::Uninstall if path.exists() && !trust::uninstall_ca(&mut Elevated, path)? => {
            return Err("trust removal failed".into());
        }
        _ => {}
    }
    let trusted = if matches!(action, Ca::Status) && path.exists() {
        Some(trust::verify_command(path).output()?.status.success())
    } else {
        None
    };
    Ok(
        json!({"ca_cert":path,"leaf_cert":p.leaf_cert,"initialized":path.is_file()&&p.leaf_cert.is_file(),"trusted":trusted}),
    )
}
fn write(path: &str, content: &str) -> Result<()> {
    pipe(&["/usr/bin/tee", path], content)
}
fn pipe(args: &[&str], content: &str) -> Result<()> {
    let mut child = Command::new("/usr/bin/sudo")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    let result = child.stdin.take().unwrap().write_all(content.as_bytes());
    if !child.wait()?.success() {
        return Err(format!("{} failed", args[0]).into());
    }
    result?;
    Ok(())
}
fn remove(path: &str) -> Result<()> {
    checked(Command::new("/usr/bin/sudo").args(["/bin/rm", "-f", path]))
}
fn unload() -> Result<()> {
    if Command::new("/bin/launchctl")
        .args(["print", JOB])
        .output()?
        .status
        .success()
    {
        checked(Command::new("/usr/bin/sudo").args(["/bin/launchctl", "bootout", JOB]))?;
    }
    Ok(())
}
fn is_root() -> bool {
    Command::new("/usr/bin/id")
        .arg("-u")
        .output()
        .is_ok_and(|out| out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "0")
}
fn sudo_ready() -> bool {
    Command::new("/usr/bin/sudo")
        .args(["-n", "true"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}
fn run_privileged(program: &str, args: &[&str]) -> Result<bool> {
    if is_root() {
        return Ok(Command::new(program)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?
            .success());
    }
    Ok(Command::new("/usr/bin/sudo")
        .arg(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?
        .success())
}
pub(crate) fn legacy_network_hint(path: &Path) -> Option<String> {
    if !path.exists() {
        return None;
    }
    let display = path.display();
    Some(format!(
        "legacy launchd daemon found at {display}; run once: sudo sh -c '/bin/launchctl bootout {LEGACY_JOB} 2>/dev/null || true; /bin/rm -f {display}'"
    ))
}
fn cleanup_legacy_network_with<F>(
    path: &Path,
    privileged: bool,
    mut run: F,
) -> Result<Option<String>>
where
    F: FnMut(&str, &[&str]) -> Result<bool>,
{
    let exists = path.exists();
    if !privileged {
        return Ok(if exists {
            legacy_network_hint(path)
        } else {
            None
        });
    }
    let loaded = run("/bin/launchctl", &["print", LEGACY_JOB])?;
    if loaded || exists {
        let _ = run("/bin/launchctl", &["bootout", LEGACY_JOB]);
    }
    if exists {
        let target = path.to_str().ok_or("invalid legacy path")?;
        let _ = run("/bin/rm", &["-f", target]);
    }
    Ok(None)
}
fn cleanup_legacy_network() -> Result<()> {
    let privileged = is_root() || sudo_ready();
    if let Some(hint) =
        cleanup_legacy_network_with(Path::new(LEGACY_NETWORK), privileged, run_privileged)?
    {
        eprintln!("{hint}");
    }
    Ok(())
}
fn login_keychain() -> Result<PathBuf> {
    Ok(env::home_dir()
        .ok_or("missing home")?
        .join("Library/Keychains/login.keychain-db"))
}
fn codesign_trust(dir: &Path, install: bool) -> Result<()> {
    let cert = codesign::codesign_cert_path(dir);
    if install {
        let keychain = login_keychain()?;
        codesign::ensure_codesign_cert(&cert, &keychain)?;
        if !codesign::install_codesign(&mut Elevated, &cert)? {
            return Err("codesign trust installation failed".into());
        }
        if !codesign::verify_codesign_command(&cert)
            .output()?
            .status
            .success()
        {
            return Err("codesign trust verification failed".into());
        }
    } else if cert.exists() && !codesign::uninstall_codesign(&mut Elevated, &cert)? {
        return Err("codesign trust removal failed".into());
    }
    Ok(())
}
fn setup_system(
    dir: &Path,
    config: &CaConfig,
    anchor: &str,
    network: &str,
    hosts: &str,
    pf: &str,
) -> Result<()> {
    if !daemon::daemon_binary(dir, &env::current_exe()?).is_file() {
        return Err("install workshopd beside workshop".into());
    }
    ca(dir, &Ca::Install)?;
    codesign_trust(dir, true)?;
    write(ANCHOR, anchor)?;
    let candidate = net::apply_pf_block(pf);
    pipe(&["/sbin/pfctl", "-nf", "-"], &candidate)?;
    write(NETWORK, network)?;
    write(HOSTS, &net::apply_hosts_block(hosts, config))?;
    write(PF, &candidate)?;
    cleanup_legacy_network()?;
    unload()?;
    checked(Command::new("/usr/bin/sudo").args([
        "/bin/launchctl",
        "bootstrap",
        "system",
        NETWORK,
    ]))?;
    daemon::up(dir)
}
fn teardown_system(
    dir: &Path,
    config: &CaConfig,
    agent: &Path,
    hosts: &str,
    pf: &str,
) -> Result<()> {
    daemon::down()?;
    if agent.try_exists()? {
        fs::remove_file(agent)?;
    }
    unload()?;
    cleanup_legacy_network()?;
    let cleaned = net::remove_pf_block(pf);
    if cleaned != pf {
        pipe(&["/sbin/pfctl", "-nf", "-"], &cleaned)?;
        write(PF, &cleaned)?;
        checked(Command::new("/usr/bin/sudo").args(["/sbin/pfctl", "-f", PF]))?;
    }
    if Path::new(NETWORK).exists() {
        let ip = config.ip.to_string();
        let lo = Command::new("/sbin/ifconfig").arg("lo0").output()?;
        let has_alias = String::from_utf8_lossy(&lo.stdout)
            .split_whitespace()
            .any(|s| s == ip);
        if has_alias {
            checked(Command::new("/usr/bin/sudo").args(["/sbin/ifconfig", "lo0", "-alias", &ip]))?;
        }
        remove(NETWORK)?;
    }
    if Path::new(ANCHOR).exists() {
        remove(ANCHOR)?;
    }
    let cleaned = net::remove_hosts_block(hosts);
    if cleaned != hosts {
        write(HOSTS, &cleaned)?;
    }
    ca(dir, &Ca::Uninstall)?;
    codesign_trust(dir, false)?;
    Ok(())
}
pub fn configure(dir: &Path, install: bool, dry: bool, codesign_only: bool) -> Result {
    let config = CaConfig::default();
    let agent = daemon::agent()?;
    let codesign_cert = codesign::codesign_cert_path(dir);
    let summary = if codesign_only {
        json!({
            "dry_run": dry,
            "action": "setup",
            "codesign_only": true,
            "codesign_cert": codesign_cert,
        })
    } else {
        json!({
            "dry_run": dry,
            "action": if install { "setup" } else { "teardown" },
            "hosts": HOSTS,
            "pf": PF,
            "anchor": ANCHOR,
            "rule": net::pf_anchor(&config),
            "network": NETWORK,
            "agent": agent,
            "ca_cert": CertPaths::new(dir).ca_cert,
            "codesign_cert": codesign_cert,
        })
    };
    if dry {
        if let Some(hint) = legacy_network_hint(Path::new(LEGACY_NETWORK)) {
            eprintln!("{hint}");
        }
        return Ok(summary);
    }
    if !cfg!(target_os = "macos") {
        return Err("macOS required".into());
    }
    if install && codesign_only {
        codesign_trust(dir, true)?;
        return Ok(summary);
    }
    let hosts = fs::read_to_string(HOSTS)?;
    let pf = fs::read_to_string(PF)?;
    let anchor = net::pf_anchor(&config);
    let network = net::launch_daemon(&config);
    for (path, expected) in [(ANCHOR, &anchor), (NETWORK, &network)] {
        if Path::new(path).try_exists()? && fs::read_to_string(path)? != *expected {
            return Err(format!("unrecognized file {path}").into());
        }
    }
    if install {
        setup_system(dir, &config, &anchor, &network, &hosts, &pf)?;
    } else {
        teardown_system(dir, &config, &agent, &hosts, &pf)?;
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_flags_and_dry_run() {
        let parsed = Cli::try_parse_from(["workshop", "setup"]).unwrap();
        assert!(matches!(
            parsed.cmd,
            Action::Setup {
                dry_run: false,
                codesign_only: false,
            }
        ));

        let parsed =
            Cli::try_parse_from(["workshop", "setup", "--codesign-only", "--dry-run"]).unwrap();
        assert!(matches!(
            parsed.cmd,
            Action::Setup {
                dry_run: true,
                codesign_only: true,
            }
        ));

        let dir = tempfile::tempdir().unwrap();
        let expected = dir
            .path()
            .join("codesign.pem")
            .to_string_lossy()
            .into_owned();
        let only = configure(dir.path(), true, true, true).unwrap();
        assert_eq!(only["dry_run"], true);
        assert_eq!(only["codesign_only"], true);
        assert_eq!(only["codesign_cert"], expected);
        assert!(only.get("hosts").is_none());

        let full = configure(dir.path(), true, true, false).unwrap();
        assert_eq!(full["dry_run"], true);
        assert_eq!(full["action"], "setup");
        assert_eq!(full["network"], NETWORK);
        assert_eq!(
            NETWORK,
            "/Library/LaunchDaemons/work.perish.workshop.network.plist"
        );
        assert_eq!(JOB, "system/work.perish.workshop.network");
        assert_eq!(full["codesign_cert"], expected);
    }

    #[test]
    fn legacy_network_non_root_hints_without_failing() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join("test.workshop.network.plist");
        fs::write(&legacy, "<plist/>").unwrap();
        let mut called = false;
        let hint = cleanup_legacy_network_with(&legacy, false, |_, _| {
            called = true;
            Ok(true)
        })
        .unwrap()
        .unwrap();
        assert!(!called);
        assert!(legacy.exists());
        assert!(hint.contains("sudo"));
        assert!(hint.contains("bootout system/test.workshop.network"));
        assert!(hint.contains(&legacy.display().to_string()));

        let absent = dir.path().join("missing.plist");
        assert!(
            cleanup_legacy_network_with(&absent, false, |_, _| Ok(true))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn legacy_network_privileged_boots_out_and_removes() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join("test.workshop.network.plist");
        fs::write(&legacy, "<plist/>").unwrap();
        let mut calls = Vec::new();
        let hint = cleanup_legacy_network_with(&legacy, true, |prog, args| {
            calls.push(format!("{prog} {}", args.join(" ")));
            if args == ["print", LEGACY_JOB] {
                return Ok(true);
            }
            if args == ["bootout", LEGACY_JOB] {
                return Ok(false);
            }
            Ok(true)
        })
        .unwrap();
        assert!(hint.is_none());
        assert_eq!(
            calls,
            vec![
                "/bin/launchctl print system/test.workshop.network".to_string(),
                "/bin/launchctl bootout system/test.workshop.network".to_string(),
                format!("/bin/rm -f {}", legacy.display()),
            ]
        );
    }
}
