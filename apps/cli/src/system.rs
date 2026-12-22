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
const NETWORK: &str = "/Library/LaunchDaemons/test.workshop.network.plist";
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
    let job = "system/test.workshop.network";
    if Command::new("/bin/launchctl")
        .args(["print", job])
        .output()?
        .status
        .success()
    {
        checked(Command::new("/usr/bin/sudo").args(["/bin/launchctl", "bootout", job]))?;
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
        assert_eq!(full["codesign_cert"], expected);
    }
}
