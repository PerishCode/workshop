use crate::trust::Runner;
use std::{
    fs::{self, DirBuilder, File, Permissions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub const SIGNER_NAME: &str = "Workshop Local Signer";
const SYSTEM_KEYCHAIN: &str = "/Library/Keychains/System.keychain";

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn codesign_cert_path(dir: &Path) -> PathBuf {
    dir.join("codesign.pem")
}

fn security(args: &[&str], path: &Path) -> Command {
    let mut cmd = Command::new("/usr/bin/security");
    cmd.args(args).arg(path);
    cmd
}

pub fn install_codesign_command(path: &Path) -> Command {
    security(
        &[
            "add-trusted-cert",
            "-d",
            "-r",
            "trustRoot",
            "-p",
            "codeSign",
            "-k",
            SYSTEM_KEYCHAIN,
        ],
        path,
    )
}

pub fn uninstall_codesign_command(path: &Path) -> Command {
    security(&["remove-trusted-cert", "-d"], path)
}

pub fn verify_codesign_command(path: &Path) -> Command {
    security(&["verify-cert", "-p", "codeSign", "-c"], path)
}

pub fn find_identities_command(valid_only: bool) -> Command {
    let mut cmd = Command::new("/usr/bin/security");
    if valid_only {
        cmd.args(["find-identity", "-v", "-p", "codesigning"]);
    } else {
        cmd.args(["find-identity", "-p", "codesigning"]);
    }
    cmd
}

pub fn find_certificate_command(name: &str, keychain: &Path) -> Command {
    let mut cmd = Command::new("/usr/bin/security");
    cmd.args(["find-certificate", "-c", name, "-p"])
        .arg(keychain);
    cmd
}

pub fn install_codesign(runner: &mut impl Runner, path: &Path) -> io::Result<bool> {
    runner.run(install_codesign_command(path))
}

pub fn uninstall_codesign(runner: &mut impl Runner, path: &Path) -> io::Result<bool> {
    runner.run(uninstall_codesign_command(path))
}

pub fn verify_codesign_trusted(runner: &mut impl Runner, path: &Path) -> io::Result<bool> {
    runner.run(verify_codesign_command(path))
}

pub fn has_trusted_signer(output: &str, name: &str) -> bool {
    let target = format!("\"{name}\"");
    for line in output.lines() {
        let Some((index, rest)) = line.trim().split_once(')') else {
            continue;
        };
        if index.is_empty() || !index.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Some((hash, tail)) = rest.trim_start().split_once(char::is_whitespace) else {
            continue;
        };
        let valid_hash = hash.len() == 40 && hash.chars().all(|c| c.is_ascii_hexdigit());
        if valid_hash && tail.trim() == target {
            return true;
        }
    }
    false
}

fn random_hex(len: usize) -> io::Result<String> {
    let mut buf = vec![0u8; len];
    File::open("/dev/urandom")?.read_exact(&mut buf)?;
    Ok(hex::encode(buf))
}

fn write_tmp(tmp: &Path, path: &Path, content: &str, mode: u32) -> io::Result<()> {
    let mut file = File::options()
        .create_new(true)
        .write(true)
        .mode(mode)
        .open(tmp)?;
    file.set_permissions(Permissions::from_mode(mode))?;
    file.write_all(content.as_bytes())?;
    file.sync_all()?;
    fs::rename(tmp, path)
}

fn write_atomic(path: &Path, content: &str, mode: u32) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let suffix = random_hex(8)?;
    let tmp = path.with_extension(format!("tmp.{}.{suffix}", std::process::id()));
    let res = write_tmp(&tmp, path, content, mode);
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

fn cert_config(name: &str) -> String {
    format!(
        "[req]\ndistinguished_name = dn\nx509_extensions = ext\nprompt = no\n[dn]\nCN = {name}\n[ext]\nbasicConstraints = critical,CA:FALSE\nkeyUsage = critical,digitalSignature\nextendedKeyUsage = critical,codeSigning\n"
    )
}

pub fn ensure_codesign_cert(cert_path: &Path, login_keychain: &Path) -> Result<bool> {
    ensure_codesign_cert_with(cert_path, login_keychain, |cmd| cmd.output())
}

pub fn ensure_codesign_cert_with<F>(
    cert_path: &Path,
    login_keychain: &Path,
    mut exec: F,
) -> Result<bool>
where
    F: FnMut(&mut Command) -> io::Result<Output>,
{
    let mut find = find_certificate_command(SIGNER_NAME, login_keychain);
    let found = exec(&mut find)?;
    if found.status.success() {
        let pem = String::from_utf8_lossy(&found.stdout);
        if pem.contains("-----BEGIN CERTIFICATE-----") {
            write_atomic(cert_path, &pem, 0o644)?;
            return Ok(false);
        }
    }
    let dir_path = std::env::temp_dir().join(format!("workshop-codesign-{}", random_hex(12)?));
    DirBuilder::new().mode(0o700).create(&dir_path)?;
    let _guard = TempDir(dir_path.clone());
    let cnf = dir_path.join("cert.cnf");
    let key = dir_path.join("key.pem");
    let cert = dir_path.join("cert.pem");
    let p12 = dir_path.join("cert.p12");
    let pass = random_hex(24)?;
    write_atomic(&cnf, &cert_config(SIGNER_NAME), 0o600)?;
    let mut req = Command::new("/usr/bin/openssl");
    req.args(["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout"])
        .arg(&key)
        .arg("-out")
        .arg(&cert)
        .args(["-days", "3650", "-config"])
        .arg(&cnf)
        .arg("-sha256");
    if !exec(&mut req)?.status.success() {
        return Err("openssl req failed".into());
    }
    let mut exp = Command::new("/usr/bin/openssl");
    exp.args(["pkcs12", "-export", "-inkey"])
        .arg(&key)
        .arg("-in")
        .arg(&cert)
        .arg("-out")
        .arg(&p12)
        .args(["-passout", &format!("pass:{pass}")]);
    if !exec(&mut exp)?.status.success() {
        return Err("openssl pkcs12 failed".into());
    }
    let mut imp = Command::new("/usr/bin/security");
    imp.arg("import")
        .arg(&p12)
        .arg("-k")
        .arg(login_keychain)
        .args(["-P", &pass, "-T", "/usr/bin/codesign"]);
    if !exec(&mut imp)?.status.success() {
        return Err("security import failed".into());
    }
    let pem = fs::read_to_string(&cert)?;
    write_atomic(cert_path, &pem, 0o644)?;
    Ok(true)
}
