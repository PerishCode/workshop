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
        Cli::try_parse_from(["workshop", "daemon", "upgrade", "--when-idle", "--no-wait"]).unwrap();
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
    assert!(xml.contains("<key>Label</key><string>work.perish.workshopd</string>"));
    assert!(!xml.contains("test.workshop."));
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

#[test]
fn agent_path_uses_new_label() {
    let path = agent().unwrap();
    assert!(path.ends_with("Library/LaunchAgents/work.perish.workshopd.plist"));
    let legacy = legacy_agent().unwrap();
    assert!(legacy.ends_with("Library/LaunchAgents/test.workshop.daemon.plist"));
}

#[test]
fn target_user_ids_resolves_sudo_and_root() {
    assert_eq!(target_user_ids(501, None, None), Some((501, None)));
    assert_eq!(
        target_user_ids(0, Some("501"), Some("20")),
        Some((501, Some(20)))
    );
    assert_eq!(target_user_ids(0, Some("0"), Some("20")), None);
    assert_eq!(target_user_ids(0, Some("abc"), Some("20")), None);
    assert_eq!(target_user_ids(0, None, None), None);
    assert_eq!(
        target_user_ids(0, Some("501"), Some("abc")),
        Some((501, None))
    );
}

#[test]
fn domain_uses_target_sudo_uid() {
    assert_eq!(
        target_user_ids(0, Some("501"), Some("20")).map(|(uid, _)| format!("gui/{uid}")),
        Some("gui/501".to_string())
    );
    assert!(target_user_ids(0, None, None).is_none());
}

#[test]
fn up_migrates_legacy_agent_before_bootstrap() {
    let dir = tempfile::tempdir().unwrap();
    let legacy = dir.path().join("test.workshop.daemon.plist");
    let current = dir.path().join("work.perish.workshopd.plist");
    fs::write(&legacy, "<plist/>").unwrap();
    let mut calls = Vec::new();
    let mut legacy_loaded = true;
    let mut removed_before_bootstrap = false;
    up_with(
        "gui/501",
        &current,
        &legacy,
        "<plist>new</plist>",
        None,
        |prog, args| {
            calls.push(format!("{prog} {}", args.join(" ")));
            if args == ["print", "gui/501/test.workshop.daemon"] {
                return Ok(legacy_loaded);
            }
            if args == ["bootout", "gui/501/test.workshop.daemon"] {
                legacy_loaded = false;
                return Ok(true);
            }
            if args[0] == "bootstrap" {
                removed_before_bootstrap = !legacy.exists() && current.exists();
                return Ok(true);
            }
            Ok(false)
        },
    )
    .unwrap();
    assert!(!legacy.exists());
    assert_eq!(fs::read_to_string(&current).unwrap(), "<plist>new</plist>");
    assert!(removed_before_bootstrap);
    let bootout_idx = calls
        .iter()
        .position(|c| c == "/bin/launchctl bootout gui/501/test.workshop.daemon")
        .unwrap();
    let bootstrap_idx = calls
        .iter()
        .position(|c| c == &format!("/bin/launchctl bootstrap gui/501 {}", current.display()))
        .unwrap();
    assert!(bootout_idx < bootstrap_idx);
}

#[test]
fn up_ignores_not_loaded_legacy_bootout_and_removes_plist() {
    let dir = tempfile::tempdir().unwrap();
    let legacy = dir.path().join("test.workshop.daemon.plist");
    let current = dir.path().join("work.perish.workshopd.plist");
    fs::write(&legacy, "<plist/>").unwrap();
    let mut calls = Vec::new();
    up_with(
        "gui/501",
        &current,
        &legacy,
        "<plist>new</plist>",
        None,
        |prog, args| {
            calls.push(format!("{prog} {}", args.join(" ")));
            if args == ["bootout", "gui/501/test.workshop.daemon"] {
                return Ok(false);
            }
            Ok(args[0] == "bootstrap")
        },
    )
    .unwrap();
    assert!(!legacy.exists());
    assert!(current.exists());
    assert!(
        calls
            .iter()
            .any(|c| c == "/bin/launchctl bootout gui/501/test.workshop.daemon")
    );
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("/bin/launchctl bootstrap gui/501 "))
    );
}
