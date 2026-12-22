use std::{
    fs,
    os::unix::{fs::PermissionsExt, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Output},
};
use workshop_tls::{CaConfig, codesign::*, network::*, trust::*};
#[test]
fn patches() {
    let c = CaConfig::default();
    for text in ["", "127.0.0.1 localhost\n", "local", "first\nsecond\n"] {
        let hosts = apply_hosts_block(text, &c);
        assert!(hosts.contains("# BEGIN workshop\n127.0.0.42 workshop.perish\n# END workshop"));
        assert_eq!(apply_hosts_block(&hosts, &c), hosts);
        assert_eq!(remove_hosts_block(&hosts), text);
        assert_eq!(remove_hosts_block(text), text);
    }
    let pf = "scrub-anchor \"base\"\nrdr-anchor \"base\"\ndummynet-anchor \"base\"\npass all\n";
    let patched = apply_pf_block(pf);
    assert!(patched.find("workshop").unwrap() < patched.find("dummynet").unwrap());
    assert_eq!(apply_pf_block(&patched), patched);
    assert_eq!(remove_pf_block(&patched), pf);
    assert_eq!(remove_pf_block(pf), pf);
    assert_eq!(
        pf_anchor(&c).trim(),
        "rdr pass on lo0 inet proto tcp from any to 127.0.0.42 port 443 -> 127.0.0.42 port 9443"
    );
}
#[test]
fn plists() {
    let c = CaConfig::default();
    let daemon = launch_daemon(&c);
    let agent = launch_agent("/a&b/workshopd", &c);
    assert_eq!(daemon, launch_daemon(&c));
    assert_eq!(agent, launch_agent("/a&b/workshopd", &c));
    assert!(daemon.contains("<key>Label</key><string>work.perish.workshop.network</string>"));
    assert!(daemon.contains("ifconfig lo0 alias 127.0.0.42 up"));
    assert!(daemon.contains("pfctl -E -f /etc/pf.conf"));
    assert!(!daemon.contains("AssociatedBundleIdentifiers"));
    assert!(!daemon.contains("test.workshop."));
    assert!(agent.contains("<key>Label</key><string>work.perish.workshopd</string>"));
    assert!(agent.contains("127.0.0.42:9443"));
    assert!(agent.contains("/a&amp;b/workshopd"));
    assert!(!agent.contains("test.workshop."));
    assert!(
        agent.contains(
            "<key>AssociatedBundleIdentifiers</key><array><string>work.perish.workshopd</string></array>"
        )
    );
    #[cfg(target_os = "macos")]
    for xml in [daemon, agent] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.plist");
        std::fs::write(&path, xml).unwrap();
        assert!(
            Command::new("/usr/bin/plutil")
                .arg("-lint")
                .arg(path)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
}
#[test]
fn commands() {
    struct Dry(Vec<Command>);
    impl Runner for Dry {
        fn run(&mut self, c: Command) -> std::io::Result<bool> {
            self.0.push(c);
            Ok(true)
        }
    }
    let mut dry = Dry(vec![]);
    let path = Path::new("/a b/ca.pem");
    assert!(install_ca(&mut dry, path).unwrap());
    assert!(verify_ca_trusted(&mut dry, path).unwrap());
    assert!(uninstall_ca(&mut dry, path).unwrap());
    for (cmd, op) in dry
        .0
        .iter()
        .zip(["add-trusted-cert", "verify-cert", "remove-trusted-cert"])
    {
        assert_eq!(cmd.get_program(), "/usr/bin/security");
        assert_eq!(cmd.get_args().next().unwrap(), op);
        assert_eq!(cmd.get_args().last().unwrap(), path);
    }
}

fn arg_list(cmd: &Command) -> Vec<String> {
    cmd.get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn codesign_commands_and_parser() {
    let path = Path::new("/tmp/workshop/codesign.pem");
    assert_eq!(codesign_cert_path(Path::new("/tmp/workshop")), path);
    let install = install_codesign_command(path);
    assert_eq!(install.get_program(), "/usr/bin/security");
    assert_eq!(
        arg_list(&install),
        vec![
            "add-trusted-cert",
            "-d",
            "-r",
            "trustRoot",
            "-p",
            "codeSign",
            "-k",
            "/Library/Keychains/System.keychain",
            "/tmp/workshop/codesign.pem",
        ]
    );
    let uninstall = uninstall_codesign_command(path);
    assert_eq!(uninstall.get_program(), "/usr/bin/security");
    assert_eq!(
        arg_list(&uninstall),
        vec!["remove-trusted-cert", "-d", "/tmp/workshop/codesign.pem"]
    );
    let verify = verify_codesign_command(path);
    assert_eq!(verify.get_program(), "/usr/bin/security");
    assert_eq!(
        arg_list(&verify),
        vec![
            "verify-cert",
            "-p",
            "codeSign",
            "-c",
            "/tmp/workshop/codesign.pem"
        ]
    );
    assert_eq!(
        arg_list(&find_identities_command(true)),
        vec!["find-identity", "-v", "-p", "codesigning"]
    );
    assert_eq!(
        arg_list(&find_identities_command(false)),
        vec!["find-identity", "-p", "codesigning"]
    );

    let trusted = format!(
        "  1) 4D3288287E10147E78FE145B767021673D881118 \"{SIGNER_NAME}\"\n     1 valid identities found\n"
    );
    let untrusted = format!(
        "  1) 4D3288287E10147E78FE145B767021673D881118 \"{SIGNER_NAME}\" (CSSMERR_TP_NOT_TRUSTED)\n     1 identities found\n"
    );
    let other = "  1) 4D3288287E10147E78FE145B767021673D881118 \"Other Signer\"\n";
    assert!(has_trusted_signer(&trusted, SIGNER_NAME));
    assert!(!has_trusted_signer(&untrusted, SIGNER_NAME));
    assert!(!has_trusted_signer(other, SIGNER_NAME));
    assert!(!has_trusted_signer(
        "     0 valid identities found\n",
        SIGNER_NAME
    ));
}

fn mock_output(code: i32, stdout: &str) -> Output {
    Output {
        status: ExitStatus::from_raw(code << 8),
        stdout: stdout.as_bytes().to_vec(),
        stderr: Vec::new(),
    }
}

#[test]
fn ensure_codesign_reuses_and_creates_without_keychain() {
    let dir = tempfile::tempdir().unwrap();
    let cert_path = codesign_cert_path(dir.path());
    let keychain = dir.path().join("login.keychain-db");
    let pem = "-----BEGIN CERTIFICATE-----\nMOCK\n-----END CERTIFICATE-----\n";
    let mut seen = Vec::new();
    let created = ensure_codesign_cert_with(&cert_path, &keychain, |cmd| {
        seen.push((
            cmd.get_program().to_string_lossy().into_owned(),
            arg_list(cmd),
        ));
        Ok(mock_output(0, pem))
    })
    .unwrap();
    assert!(!created);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, "/usr/bin/security");
    assert_eq!(fs::read_to_string(&cert_path).unwrap(), pem);
    assert_eq!(
        fs::metadata(&cert_path).unwrap().permissions().mode() & 0o777,
        0o644
    );

    let fresh_path = dir.path().join("fresh/codesign.pem");
    let mut temp_dir: Option<PathBuf> = None;
    let mut ops = Vec::new();
    let created = ensure_codesign_cert_with(&fresh_path, &keychain, |cmd| {
        let prog = cmd.get_program().to_string_lossy().into_owned();
        let args = arg_list(cmd);
        ops.push((prog.clone(), args.clone()));
        if prog == "/usr/bin/security" && args[0] == "find-certificate" {
            return Ok(mock_output(44, ""));
        }
        if prog == "/usr/bin/openssl" && args[0] == "req" {
            let out_idx = args.iter().position(|a| a == "-out").unwrap();
            let out_path = PathBuf::from(&args[out_idx + 1]);
            temp_dir = out_path.parent().map(Path::to_path_buf);
            fs::write(&out_path, pem).unwrap();
        }
        Ok(mock_output(0, ""))
    })
    .unwrap();
    assert!(created);
    assert_eq!(ops.len(), 4);
    assert_eq!(ops[1].0, "/usr/bin/openssl");
    assert_eq!(ops[2].0, "/usr/bin/openssl");
    assert_eq!(ops[3].0, "/usr/bin/security");
    assert!(ops[3].1.contains(&"-T".to_string()));
    assert!(ops[3].1.contains(&"/usr/bin/codesign".to_string()));
    assert_eq!(fs::read_to_string(&fresh_path).unwrap(), pem);
    assert_eq!(
        fs::metadata(&fresh_path).unwrap().permissions().mode() & 0o777,
        0o644
    );
    assert!(!temp_dir.unwrap().exists());
}
