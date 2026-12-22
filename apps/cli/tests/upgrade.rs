use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    process::{Child, Command, Stdio},
};

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn spawn_daemon(state: &std::path::Path, port: u16) -> (Process, String) {
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_workshop")).with_file_name("workshopd");
    let mut child = Command::new(exe)
        .env("WORKSHOP_RUNTIME_MODE", "stub")
        .env_remove("WORKSHOP_WEB_DIR")
        .arg("--state-dir")
        .arg(state)
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut origin = String::new();
    reader.read_line(&mut origin).unwrap();
    std::thread::spawn(move || {
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            line.clear();
        }
    });
    (Process(child), origin.trim().to_string())
}

fn run_cli(state: &std::path::Path, origin: &str, args: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_workshop"))
        .env_remove("WORKSHOP_CA_CERT")
        .env_remove("WORKSHOP_LEASE_TOKEN")
        .env_remove("WORKSHOP_API_URL")
        .env_remove("WORKSHOP_STATE_DIR")
        .arg("--state-dir")
        .arg(state)
        .arg("--api-url")
        .arg(origin)
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn upgrade() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).unwrap();
    let port = free_port();
    let (_daemon, origin) = spawn_daemon(&state, port);
    let initial = run_cli(&state, &origin, &["daemon", "upgrade", "--no-wait"]);
    assert_eq!(initial["accepted"], true);
    let first_boot = initial["daemon"]["boot_id"].as_str().unwrap().to_string();
    let first_pid = initial["daemon"]["pid"].as_u64().unwrap();
    let mut mid_boot = String::new();
    for _ in 0..80 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let out = Command::new(env!("CARGO_BIN_EXE_workshop"))
            .env_remove("WORKSHOP_CA_CERT")
            .env_remove("WORKSHOP_LEASE_TOKEN")
            .env_remove("WORKSHOP_API_URL")
            .env_remove("WORKSHOP_STATE_DIR")
            .arg("--state-dir")
            .arg(&state)
            .arg("--api-url")
            .arg(&origin)
            .arg("--json")
            .args(["daemon", "status"])
            .output()
            .unwrap();
        if out.status.success()
            && let Ok(status) = serde_json::from_slice::<Value>(&out.stdout)
            && status["boot_id"].as_str() != Some(first_boot.as_str())
        {
            mid_boot = status["boot_id"].as_str().unwrap().to_string();
            break;
        }
    }
    assert!(!mid_boot.is_empty());
    let second = run_cli(
        &state,
        &origin,
        &["daemon", "upgrade", "--force", "--timeout", "10"],
    );
    assert_ne!(second["boot_id"].as_str().unwrap(), mid_boot);
    assert_eq!(second["pid"].as_u64().unwrap(), first_pid);
    assert_eq!(second["upgrade_state"], "idle");
    let third = run_cli(&state, &origin, &["daemon", "upgrade", "--when-idle"]);
    assert_ne!(
        third["boot_id"].as_str().unwrap(),
        second["boot_id"].as_str().unwrap()
    );
    assert_eq!(third["pid"].as_u64().unwrap(), first_pid);
    let cancel_idle = run_cli(&state, &origin, &["daemon", "upgrade", "--cancel"]);
    assert_eq!(cancel_idle["cancelled"], false);
}
