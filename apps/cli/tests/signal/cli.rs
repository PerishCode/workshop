use super::*;
use std::sync::{Arc, Mutex};

const GA: &str = "11111111-1111-4111-8111-111111111111";
const GB: &str = "22222222-2222-4222-8222-222222222222";
const TID: &str = "33333333-3333-4333-8333-333333333333";
const MID: &str = "44444444-4444-4444-8444-444444444444";

type Log = Arc<Mutex<Vec<(String, String)>>>;

fn row(i: usize, status: &str) -> Value {
    let id = if i == 0 {
        TID.to_string()
    } else {
        format!("5555555{i}-5555-4555-8555-555555555555")
    };
    serde_json::json!({
        "id": id,
        "status": status,
        "summary": "héllo",
        "steps": [{"status": "done"}, {"status": "todo"}, {"status": "done"}],
    })
}

fn fixture(line: &str) -> String {
    if line.contains("/scouts/fanout") {
        return serde_json::json!({"batch_id": TID, "scouts": []}).to_string();
    }
    if line.contains("/agents") && line.starts_with("POST") {
        return serde_json::json!({"agent": {"id": GA}}).to_string();
    }
    if line.contains("/tasks") && line.starts_with("POST") {
        return serde_json::json!({"task": {"id": TID}}).to_string();
    }
    if line.contains("/tasks") && line.starts_with("GET") {
        let tasks: Vec<Value> = ["running", "verified", "settled", "cancelled", "verifying"]
            .iter()
            .enumerate()
            .map(|(i, status)| row(i, status))
            .collect();
        return serde_json::json!({"tasks": tasks}).to_string();
    }
    if line.contains("/materials") && line.starts_with("GET") {
        return serde_json::json!({"materials": [{"id": MID, "name": "notes", "version": 1, "content": "body"}]}).to_string();
    }
    "{}".to_string()
}

#[test]
fn scout_target_and_watch_accept_optional_context() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, log) = spawn_http(dir.path());
    let fanout = run_ok(
        dir.path(),
        &origin,
        &[],
        &["scout", "--group", GA, "--target", "one", "--target", "two"],
    );
    assert_eq!(fanout["scouts"].as_array().unwrap().len(), 0);
    let watch = run_ok(
        dir.path(),
        &origin,
        &[],
        &["scout", "--group", GA, "--watch-ci", "42"],
    );
    assert_eq!(watch["task_id"], TID);
    assert!(
        log.lock()
            .unwrap()
            .iter()
            .any(|(line, _)| line.contains("/scouts/fanout"))
    );
}

#[test]
fn scout_target_watch_conflict_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, _) = spawn_http(dir.path());
    let result = run_cmd(
        dir.path(),
        &origin,
        &[],
        &[
            "scout",
            "--group",
            GA,
            "--target",
            "one",
            "--target",
            "two",
            "--watch-pr",
            "42",
        ],
    );
    assert!(!result.status.success());
    assert!(!result.stderr.is_empty());
}

async fn handle(mut tls: tokio_rustls::server::TlsStream<tokio::net::TcpStream>, seen: Log) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        let n = tls.read(&mut chunk).await.unwrap_or(0);
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if n == 0 {
            break buf.len();
        }
    };
    let head = String::from_utf8_lossy(&buf[..end]).to_string();
    let length = head
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
        })
        .unwrap_or(0);
    while buf.len() < end + length {
        let n = tls.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let mut first = head.lines().next().unwrap_or("").split(' ');
    let line = format!(
        "{} {}",
        first.next().unwrap_or(""),
        first.next().unwrap_or("")
    );
    let body = String::from_utf8_lossy(&buf[end..]).to_string();
    let reply = fixture(&line);
    seen.lock().unwrap().push((line, body));
    let raw = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
        reply.len()
    );
    let _ = tls.write_all(raw.as_bytes()).await;
    let _ = tls.shutdown().await;
}

async fn accept(
    listener: tokio::net::TcpListener,
    server: Arc<tokio_rustls::rustls::ServerConfig>,
    seen: Log,
) {
    let acceptor = tokio_rustls::TlsAcceptor::from(server);
    loop {
        let (tcp, _) = listener.accept().await.unwrap();
        if let Ok(tls) = acceptor.accept(tcp).await {
            handle(tls, seen.clone()).await;
        }
    }
}

pub(crate) fn spawn_http(dir: &std::path::Path) -> (String, Log) {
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
    let log: Log = Arc::new(Mutex::new(Vec::new()));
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
            accept(listener, server, seen).await;
        });
    });
    wait.recv().unwrap();
    (format!("https://127.0.0.1:{port}"), log)
}

fn ca(dir: &std::path::Path) -> String {
    workshop_tls::CertPaths::new(dir)
        .ca_cert
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn run_ok(
    state: &std::path::Path,
    origin: &str,
    envs: &[(&str, &str)],
    args: &[&str],
) -> Value {
    let out = run_cmd(state, origin, envs, args);
    assert!(
        out.status.success(),
        "args={args:?} stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

pub(crate) fn run_cmd(
    state: &std::path::Path,
    origin: &str,
    envs: &[(&str, &str)],
    args: &[&str],
) -> std::process::Output {
    let cert = ca(state);
    let mut all = vec![("WORKSHOP_CA_CERT", cert.as_str())];
    all.extend_from_slice(envs);
    super::run_cmd(state, origin, &all, args)
}

pub(crate) fn last(log: &Log) -> (String, String) {
    log.lock().unwrap().last().unwrap().clone()
}

#[test]
fn task_list_open_brief_prunes_and_filters() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, log) = spawn_http(dir.path());
    let got = run_ok(
        dir.path(),
        &origin,
        &[],
        &["task", "list", "--group", GA, "--open", "--brief"],
    );
    assert_eq!(
        last(&log).0,
        format!("GET /api/v1/groups/{GA}/tasks?open=true&brief=true")
    );
    let tasks = got["tasks"].as_array().unwrap();
    let statuses: Vec<&str> = tasks
        .iter()
        .map(|t| t["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["running", "verifying"]);
    for task in tasks {
        assert!(task.get("summary").is_none() && task.get("steps").is_none());
        assert_eq!(task["summary_bytes"], "héllo".len());
        assert_eq!(task["step_count"], 3);
        assert_eq!(task["steps_done"], 2);
    }
    let plain = run_ok(dir.path(), &origin, &[], &["task", "list", "--group", GA]);
    assert_eq!(last(&log).0, format!("GET /api/v1/groups/{GA}/tasks"));
    assert_eq!(plain["tasks"].as_array().unwrap().len(), 5);
    assert!(plain["tasks"][0].get("summary").is_some());
    let bad = run_cmd(
        dir.path(),
        &origin,
        &[],
        &[
            "task", "list", "--group", GA, "--open", "--status", "running",
        ],
    );
    assert!(!bad.status.success());
}

#[test]
fn task_verify_settle_flag_in_body() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, log) = spawn_http(dir.path());
    run_ok(
        dir.path(),
        &origin,
        &[],
        &["task", "verify", "--group", GA, "--task", TID, "--settle"],
    );
    let (line, body) = last(&log);
    assert_eq!(
        line,
        format!("POST /api/v1/groups/{GA}/tasks/{TID}/transition")
    );
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["action"], "verify");
    assert_eq!(body["settle"], true);
    run_ok(
        dir.path(),
        &origin,
        &[],
        &["task", "verify", "--group", GA, "--task", TID],
    );
    let body: Value = serde_json::from_str(&last(&log).1).unwrap();
    assert_eq!(body["action"], "verify");
    assert!(body.get("settle").is_none());
}

#[test]
fn positional_ids_match_legacy_flags() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, log) = spawn_http(dir.path());
    let s = dir.path();
    let env_a = [("WORKSHOP_GROUP_ID", GA)];
    run_ok(s, &origin, &env_a, &["group", "show"]);
    assert_eq!(last(&log).0, format!("GET /api/v1/groups/{GA}?full=false"));
    run_ok(s, &origin, &env_a, &["group", "show", GB]);
    assert_eq!(last(&log).0, format!("GET /api/v1/groups/{GB}?full=false"));
    run_ok(s, &origin, &env_a, &["group", "show", "--group", GB]);
    assert_eq!(last(&log).0, format!("GET /api/v1/groups/{GB}?full=false"));
    run_ok(s, &origin, &[], &["group", "show", "--id", GB]);
    assert_eq!(last(&log).0, format!("GET /api/v1/groups/{GB}?full=false"));
    run_ok(s, &origin, &[], &["group", "show", GB, "--full"]);
    assert_eq!(last(&log).0, format!("GET /api/v1/groups/{GB}?full=true"));
    run_ok(
        s,
        &origin,
        &[],
        &["group", "show", GB, "--include-materials"],
    );
    assert_eq!(
        last(&log).0,
        format!("GET /api/v1/groups/{GB}?include_materials=true&full=false")
    );
    run_ok(
        s,
        &origin,
        &[],
        &["group", "show", GB, "--brief", "--posts-limit", "5"],
    );
    assert_eq!(
        last(&log).0,
        format!("GET /api/v1/groups/{GB}?posts_limit=5&brief=true")
    );
    let both = run_cmd(s, &origin, &[], &["group", "show", GA, "--group", GB]);
    assert!(String::from_utf8_lossy(&both.stderr).contains("not both"));
    let none = run_cmd(s, &origin, &[], &["group", "show"]);
    assert!(!none.status.success());

    for args in [
        vec!["task", "show", TID, "--group", GA],
        vec!["task", "show", "--task", TID, "--group", GA],
        vec!["task", "show", "--id", TID, "--group", GA],
    ] {
        let got = run_ok(s, &origin, &[], &args);
        assert_eq!(got["task"]["id"], TID);
    }
    assert!(
        !run_cmd(s, &origin, &[], &["task", "show", "--group", GA])
            .status
            .success()
    );

    for args in [
        vec!["material", "show", MID, "--group", GA, "--raw"],
        vec!["material", "show", "notes", "--group", GA, "--raw"],
        vec![
            "material",
            "show",
            "--material",
            MID,
            "--group",
            GA,
            "--raw",
        ],
        vec![
            "material", "show", "--name", "notes", "--group", GA, "--raw",
        ],
    ] {
        let got = run_ok(s, &origin, &[], &args);
        assert_eq!(got, "body");
    }
    assert!(
        !run_cmd(s, &origin, &[], &["material", "show", "--group", GA])
            .status
            .success()
    );
}

#[test]
fn interact_route_hierarchical_normalizes_to_escalate() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, log) = spawn_http(dir.path());
    for route in ["hierarchical", "escalate", "direct"] {
        run_ok(
            dir.path(),
            &origin,
            &[],
            &[
                "interact", "create", "--title", "t", "--schema", SCHEMA_MIN, "--group", GA,
                "--route", route,
            ],
        );
        let body: Value = serde_json::from_str(&last(&log).1).unwrap();
        let want = if route == "direct" {
            "direct"
        } else {
            "escalate"
        };
        assert_eq!(body["route"], want);
    }
}

const SCHEMA_MIN: &str = r#"{"type":"object","properties":{"a":{"type":"string"}}}"#;

#[test]
fn closed_stdout_exits_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, _log) = spawn_http(dir.path());
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshop"));
    cmd.env_remove("WORKSHOP_GROUP_ID")
        .env_remove("WORKSHOP_LEASE_TOKEN")
        .env_remove("WORKSHOP_API_URL")
        .env_remove("WORKSHOP_STATE_DIR")
        .env("WORKSHOP_CA_CERT", ca(dir.path()))
        .arg("--state-dir")
        .arg(dir.path())
        .args([
            "--api-url",
            &origin,
            "--json",
            "task",
            "list",
            "--group",
            GA,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(
        out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn agent_spawn_task_kind_normalizes_case() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, log) = spawn_http(dir.path());
    for (raw, want) in [
        ("investigate", "investigate"),
        ("VERIFY", "verify"),
        ("implement", "implement"),
        ("Repair", "repair"),
        ("DECIDE", "decide"),
    ] {
        run_ok(
            dir.path(),
            &origin,
            &[],
            &[
                "agent",
                "spawn",
                "--group",
                GA,
                "--name",
                "Worker",
                "--task-kind",
                raw,
                "--tier-reason",
                "explicit test reason",
            ],
        );
        let (line, body) = last(&log);
        assert_eq!(line, format!("POST /api/v1/groups/{GA}/agents"));
        let parsed: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(parsed["task_kind"], want);
        assert_eq!(parsed["tier_reason"], "explicit test reason");
    }
    run_ok(
        dir.path(),
        &origin,
        &[],
        &["agent", "spawn", "--group", GA, "--name", "Plain"],
    );
    let plain: Value = serde_json::from_str(&last(&log).1).unwrap();
    assert!(plain.get("task_kind").is_none());
    let bad = run_cmd(
        dir.path(),
        &origin,
        &[],
        &[
            "agent",
            "spawn",
            "--group",
            GA,
            "--name",
            "Bad",
            "--task-kind",
            "bogus",
        ],
    );
    assert!(!bad.status.success());
}
