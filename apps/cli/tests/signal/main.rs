use serde_json::Value;
use std::{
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

fn run_cmd(
    state: &std::path::Path,
    origin: &str,
    envs: &[(&str, &str)],
    args: &[&str],
) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshop"));
    cmd.env_remove("WORKSHOP_CA_CERT")
        .env_remove("WORKSHOP_LEASE_TOKEN")
        .env_remove("WORKSHOP_API_URL")
        .env_remove("WORKSHOP_STATE_DIR")
        .env_remove("WORKSHOP_GROUP_ID")
        .env_remove("WORKSHOP_AGENT_ID")
        .arg("--state-dir")
        .arg(state)
        .args(["--api-url", origin, "--json"])
        .args(args);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.output().unwrap()
}

fn run_ok(state: &std::path::Path, origin: &str, envs: &[(&str, &str)], args: &[&str]) -> Value {
    let out = run_cmd(state, origin, envs, args);
    assert!(
        out.status.success(),
        "args={args:?} stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn report_signal_and_feedback_sink_cli_flow() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let (_daemon, origin) = spawn_daemon(&state, free_port());

    let work = run_ok(
        &state,
        &origin,
        &[],
        &[
            "group",
            "create",
            "--title",
            "Delivery",
            "--harness",
            "codex",
            "--model",
            "mock",
        ],
    );
    let work_tok = work["lease_token"].as_str().unwrap();

    let sink = run_ok(
        &state,
        &origin,
        &[],
        &[
            "group",
            "create",
            "--title",
            "Platform Feedback",
            "--harness",
            "codex",
            "--model",
            "mock",
        ],
    );
    let sink_gid = sink["group"]["id"].as_str().unwrap();
    let sink_tok = sink["lease_token"].as_str().unwrap();

    let bound = run_ok(
        &state,
        &origin,
        &[],
        &["group", "feedback-sink", "--group", "Platform Feedback"],
    );
    assert_eq!(bound["feedback"]["group_id"], sink_gid);

    let shown = run_ok(&state, &origin, &[], &["group", "feedback-sink"]);
    assert_eq!(shown["feedback"]["group_id"], sink_gid);

    let reported = run_ok(
        &state,
        &origin,
        &[("WORKSHOP_LEASE_TOKEN", work_tok)],
        &[
            "report",
            "--kind",
            "context",
            "--title",
            "Missing staging VPN note",
            "--detail",
            "Hit twice in onboarding",
            "--target",
            "deploy.guide",
        ],
    );
    let sig_id = reported["signal"]["id"].as_str().unwrap();
    assert_eq!(reported["signal"]["kind"], "context");
    assert_eq!(reported["signal"]["status"], "open");

    let denied = run_cmd(
        &state,
        &origin,
        &[("WORKSHOP_LEASE_TOKEN", work_tok)],
        &["signal", "list", "--status", "open"],
    );
    assert!(!denied.status.success());

    let listed = run_ok(
        &state,
        &origin,
        &[("WORKSHOP_LEASE_TOKEN", sink_tok)],
        &["signal", "list", "--status", "open", "--kind", "context"],
    );
    assert_eq!(listed["signals"].as_array().unwrap().len(), 1);
    assert_eq!(listed["signals"][0]["id"], sig_id);

    let triaged = run_ok(
        &state,
        &origin,
        &[("WORKSHOP_LEASE_TOKEN", sink_tok)],
        &[
            "signal",
            "triage",
            "--id",
            sig_id,
            "--resolution",
            "Added to skill doc",
            "--external-ref",
            "DOC-9",
        ],
    );
    assert_eq!(triaged["signal"]["status"], "triaged");
    assert_eq!(triaged["signal"]["external_ref"], "DOC-9");

    let second = run_ok(
        &state,
        &origin,
        &[("WORKSHOP_LEASE_TOKEN", work_tok)],
        &["report", "--kind", "friction", "--title", "Duplicate ping"],
    );
    let second_id = second["signal"]["id"].as_str().unwrap();
    let dismissed = run_ok(
        &state,
        &origin,
        &[("WORKSHOP_LEASE_TOKEN", sink_tok)],
        &[
            "signal",
            "dismiss",
            "--id",
            second_id,
            "--resolution",
            "duplicate",
        ],
    );
    assert_eq!(dismissed["signal"]["status"], "dismissed");

    let cleared = run_ok(&state, &origin, &[], &["group", "feedback-sink", "--clear"]);
    assert!(cleared["feedback"]["group_id"].is_null());
}

async fn serve(
    mut tls: tokio_rustls::server::TlsStream<tokio::net::TcpStream>,
    seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        let n = tls.read(&mut chunk).await.unwrap();
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if n == 0 {
            break buf.len();
        }
    };
    let head = String::from_utf8_lossy(&buf[..end]).to_string();
    let mut first = head.lines().next().unwrap_or("").split(' ');
    let line = format!(
        "{} {}",
        first.next().unwrap_or(""),
        first.next().unwrap_or("")
    );
    let length = head
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
        })
        .unwrap_or(0);
    while buf.len() < end + length {
        let n = tls.read(&mut chunk).await.unwrap();
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    seen.lock().unwrap().push(line);
    let _ = tls
        .write_all(b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}")
        .await;
    let _ = tls.shutdown().await;
}

fn spawn_mock(
    dir: &std::path::Path,
) -> (
    String,
    std::path::PathBuf,
    std::sync::Arc<std::sync::Mutex<Vec<String>>>,
) {
    use std::sync::{Arc, Mutex};
    let paths = workshop_tls::CertPaths::new(dir);
    let port = free_port();
    let config = workshop_tls::CaConfig {
        host: "workshop.perish".into(),
        ip: std::net::Ipv4Addr::new(127, 0, 0, 1),
        port,
    };
    workshop_tls::ensure_ca(&paths).unwrap();
    workshop_tls::ensure_leaf(&paths, &config).unwrap();
    let server = Arc::new(workshop_tls::build_server_config(&paths).unwrap());
    let log = Arc::new(Mutex::new(Vec::new()));
    let seen = log.clone();
    let (ready, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
                .await
                .unwrap();
            ready.send(()).unwrap();
            let acceptor = tokio_rustls::TlsAcceptor::from(server);
            loop {
                let (tcp, _) = listener.accept().await.unwrap();
                let tls = acceptor.accept(tcp).await.unwrap();
                serve(tls, seen.clone()).await;
            }
        });
    });
    wait.recv().unwrap();
    (format!("https://127.0.0.1:{port}"), paths.ca_cert, log)
}

#[test]
fn context_pruning_quota_dashboard_radar_requests() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, ca, log) = spawn_mock(dir.path());
    let ca = ca.to_str().unwrap().to_string();
    let state = dir.path().join("state");
    let gid = "0198a3f4-4768-704b-b600-83415b93c331";
    let cases: Vec<(Vec<&str>, Vec<(&str, &str)>, String)> = vec![
        (
            vec![
                "group",
                "show",
                "--group",
                gid,
                "--posts-limit",
                "0",
                "--turns-limit",
                "0",
            ],
            vec![],
            format!("GET /api/v1/groups/{gid}?posts_limit=0&turns_limit=0&full=false"),
        ),
        (
            vec!["group", "show", "--group", gid, "--brief"],
            vec![],
            format!("GET /api/v1/groups/{gid}?brief=true"),
        ),
        (
            vec!["group", "show", "--group", gid],
            vec![],
            format!("GET /api/v1/groups/{gid}?full=false"),
        ),
        (
            vec!["preferences", "show"],
            vec![],
            "GET /api/v1/preferences".into(),
        ),
        (
            vec!["preferences", "set", "--theme", "light"],
            vec![],
            "PATCH /api/v1/preferences".into(),
        ),
        (
            vec!["secretary", "pulse", "--ack", "--no-quota"],
            vec![],
            "GET /api/v1/secretary/pulse?ack=true&include_quota=false".into(),
        ),
        (vec!["quota"], vec![], "GET /api/v1/quota".into()),
        (
            vec!["quota", "--refresh"],
            vec![],
            "POST /api/v1/quota/refresh".into(),
        ),
        (
            vec!["dashboard", "--window", "7d", "--global"],
            vec![("WORKSHOP_GROUP_ID", gid)],
            "GET /api/v1/dashboard?window=7d".into(),
        ),
        (
            vec!["dashboard", "--group", gid, "--window", "24h"],
            vec![],
            format!("GET /api/v1/dashboard?group_id={gid}&window=24h"),
        ),
        (
            vec!["secretary", "radar", "--include-quota"],
            vec![],
            "GET /api/v1/secretary/radar?include_quota=true".into(),
        ),
        (
            vec!["secretary", "radar"],
            vec![],
            "GET /api/v1/secretary/radar".into(),
        ),
    ];
    for (args, envs, expected) in cases {
        let mut all = vec![("WORKSHOP_CA_CERT", ca.as_str())];
        all.extend(envs);
        run_ok(&state, &origin, &all, &args);
        assert_eq!(log.lock().unwrap().last().unwrap(), &expected);
    }
}
mod channel;
mod charter;
mod cli;
mod inspect;
mod interact;
