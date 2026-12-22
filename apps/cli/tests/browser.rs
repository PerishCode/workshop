use base64::{Engine, engine::general_purpose::STANDARD};
use rustls::{
    ClientConfig, RootCertStore,
    pki_types::{CertificateDer, ServerName},
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    path::Path,
    process::{Child, Command, Stdio},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_rustls::{TlsConnector, client::TlsStream};

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct WsClient {
    stream: TlsStream<TcpStream>,
    buf: Vec<u8>,
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn load_ca(pem: &str) -> CertificateDer<'static> {
    let mut b64 = String::new();
    let mut inside = false;
    for line in pem.lines() {
        let trimmed = line.trim();
        if trimmed == "-----BEGIN CERTIFICATE-----" {
            inside = true;
            continue;
        }
        if trimmed == "-----END CERTIFICATE-----" {
            break;
        }
        if inside {
            b64.push_str(trimmed);
        }
    }
    CertificateDer::from(STANDARD.decode(b64).unwrap())
}

#[allow(deprecated)]
async fn ws_connect(origin: &str, ca_path: &Path) -> WsClient {
    let authority = origin.strip_prefix("https://").unwrap();
    let (host, _) = authority.split_once(':').unwrap();
    let pem = fs::read_to_string(ca_path).unwrap();
    let mut roots = RootCertStore::empty();
    roots.add(load_ca(&pem)).unwrap();
    let config =
        ClientConfig::builder_with_provider(rustls::crypto::ring::default_provider().into())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(config));
    let tcp = TcpStream::connect(authority).await.unwrap();
    let name = ServerName::try_from(host.to_string()).unwrap();
    let mut stream = connector.connect(name, tcp).await.unwrap();
    let key = STANDARD.encode(rand::random::<[u8; 16]>());
    let req = format!(
        "GET /api/v1/browser/stream HTTP/1.1\r\nHost: {authority}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    let end = loop {
        let mut chunk = [0u8; 1024];
        let n = stream.read(&mut chunk).await.unwrap();
        assert!(n > 0);
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..end]).to_string();
    assert!(head.contains("101"), "{head}");
    buf.drain(..end);
    WsClient { stream, buf }
}

impl WsClient {
    async fn read_exact_buf(&mut self, n: usize) -> Option<Vec<u8>> {
        while self.buf.len() < n {
            let mut chunk = [0u8; 2048];
            let Ok(read) = self.stream.read(&mut chunk).await else {
                return None;
            };
            if read == 0 {
                return None;
            }
            self.buf.extend_from_slice(&chunk[..read]);
        }
        Some(self.buf.drain(..n).collect())
    }

    async fn send_frame(&mut self, opcode: u8, payload: &[u8]) {
        let mut out = vec![0x80 | opcode];
        let len = payload.len();
        if len <= 125 {
            out.push(0x80 | len as u8);
        } else if len <= 65535 {
            out.push(0x80 | 126);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            out.push(0x80 | 127);
            out.extend_from_slice(&(len as u64).to_be_bytes());
        }
        let mask: [u8; 4] = rand::random();
        out.extend_from_slice(&mask);
        for (i, b) in payload.iter().enumerate() {
            out.push(b ^ mask[i % 4]);
        }
        self.stream.write_all(&out).await.unwrap();
    }

    async fn send_json(&mut self, val: &Value) {
        self.send_frame(0x1, val.to_string().as_bytes()).await;
    }

    async fn read_frame(&mut self) -> Option<(u8, Vec<u8>)> {
        let head = self.read_exact_buf(2).await?;
        let opcode = head[0] & 0x0f;
        let masked = (head[1] & 0x80) != 0;
        let mut len = (head[1] & 0x7f) as usize;
        if len == 126 {
            let ext = self.read_exact_buf(2).await?;
            len = u16::from_be_bytes([ext[0], ext[1]]) as usize;
        } else if len == 127 {
            let ext = self.read_exact_buf(8).await?;
            len = u64::from_be_bytes(ext.try_into().unwrap()) as usize;
        }
        let mask = if masked {
            Some(self.read_exact_buf(4).await?)
        } else {
            None
        };
        let mut payload = self.read_exact_buf(len).await?;
        if let Some(m) = mask {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= m[i % 4];
            }
        }
        Some((opcode, payload))
    }

    async fn recv_json(&mut self) -> Option<Value> {
        loop {
            let (opcode, payload) = self.read_frame().await?;
            match opcode {
                0x8 => return None,
                0x9 => self.send_frame(0xA, &payload).await,
                0x1 => return Some(serde_json::from_slice(&payload).unwrap()),
                _ => {}
            }
        }
    }
}

fn spawn_daemon(state: &Path, port: u16) -> (Process, String) {
    let exe = Path::new(env!("CARGO_BIN_EXE_workshop")).with_file_name("workshopd");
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

fn run_cli(state: &Path, origin: &str, args: &[&str]) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshop"));
    cmd.env_remove("WORKSHOP_CA_CERT")
        .env_remove("WORKSHOP_LEASE_TOKEN")
        .env_remove("WORKSHOP_API_URL")
        .env_remove("WORKSHOP_STATE_DIR")
        .env_remove("WORKSHOP_GROUP_ID")
        .env_remove("WORKSHOP_AGENT_ID")
        .arg("--state-dir")
        .arg(state)
        .arg("--api-url")
        .arg(origin)
        .arg("--json")
        .args(args);
    cmd.output().unwrap()
}

async fn run_ok(state: &Path, origin: &str, args: &[String]) -> Value {
    let state = state.to_path_buf();
    let origin = origin.to_string();
    let args = args.to_vec();
    tokio::task::spawn_blocking(move || {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = run_cli(&state, &origin, &refs);
        assert!(
            out.status.success(),
            "stderr={} stdout={}",
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    })
    .await
    .unwrap()
}

fn mock_reply(req: &Value, png_b64: &str) -> Value {
    let data = &req["data"];
    let id = data["id"].as_str().unwrap();
    let cmd = data["command"].as_str().unwrap();
    let payload = match cmd {
        "tabs" => {
            json!({"tabs": [{"id": 7, "url": "http://localhost:5173/", "title": "App", "active": true}]})
        }
        "dom" => json!({
            "url": "http://localhost:5173/",
            "selector": data["selector"],
            "max_chars": data["max_chars"],
            "text": "DOM snapshot"
        }),
        "console" => json!({"entries": [{"level": "error", "message": "boom"}]}),
        "network" => json!({"requests": [{"url": "http://localhost:5173/api", "status": 500}]}),
        "navigate" => json!({"tab_id": data["tab_id"], "url": data["url"]}),
        "reload" => json!({"tab_id": data["tab_id"], "reloaded": true}),
        "screenshot" => json!({"mime": "image/png", "data_base64": png_b64}),
        _ => Value::Null,
    };
    json!({"type": "response", "data": {"id": id, "ok": true, "data": payload}})
}

#[tokio::test]
async fn browser_cli_commands() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).unwrap();
    let port = free_port();
    let (_daemon, origin) = spawn_daemon(&state, port);

    let offline_status = run_ok(&state, &origin, &["browser".into(), "status".into()]).await;
    assert_eq!(offline_status["connected"], false);

    let state_clone = state.clone();
    let origin_clone = origin.clone();
    let offline_tabs = tokio::task::spawn_blocking(move || {
        run_cli(&state_clone, &origin_clone, &["browser", "tabs"])
    })
    .await
    .unwrap();
    assert!(!offline_tabs.status.success());
    let err = String::from_utf8_lossy(&offline_tabs.stderr);
    assert!(err.contains("503"), "{err}");
    assert!(err.contains("chrome extension not connected"), "{err}");

    let png_bytes = b"\x89PNG\r\n\x1a\nMOCKPNG";
    let png_b64 = STANDARD.encode(png_bytes);
    let mut ws = ws_connect(&origin, &state.join("ca.pem")).await;
    ws.send_json(&json!({
        "type": "hello",
        "data": {
            "extension_id": "cccccccccccccccccccccccccccccccc",
            "version": "0.1.0",
            "tabs": [{"id": 7, "url": "http://localhost:5173/", "title": "App", "active": true}]
        }
    }))
    .await;
    tokio::time::sleep(Duration::from_millis(40)).await;

    let png_reply = png_b64.clone();
    let responder = tokio::spawn(async move {
        while let Some(req) = ws.recv_json().await {
            if req["type"] == "request" {
                let reply = mock_reply(&req, &png_reply);
                ws.send_json(&reply).await;
            }
        }
    });

    let status = run_ok(&state, &origin, &["browser".into(), "status".into()]).await;
    assert_eq!(status["connected"], true);

    let tabs = run_ok(&state, &origin, &["browser".into(), "tabs".into()]).await;
    assert_eq!(tabs["data"]["tabs"][0]["id"], 7);

    let dom = run_ok(
        &state,
        &origin,
        &[
            "browser".into(),
            "dom".into(),
            "--tab".into(),
            "7".into(),
            "--selector".into(),
            "main".into(),
            "--max-chars".into(),
            "1200".into(),
        ],
    )
    .await;
    assert_eq!(dom["data"]["selector"], "main");
    assert_eq!(dom["data"]["max_chars"], 1200);

    let console = run_ok(
        &state,
        &origin,
        &[
            "browser".into(),
            "console".into(),
            "--tab".into(),
            "7".into(),
        ],
    )
    .await;
    assert_eq!(console["data"]["entries"][0]["level"], "error");

    let network = run_ok(
        &state,
        &origin,
        &[
            "browser".into(),
            "network".into(),
            "--tab".into(),
            "7".into(),
        ],
    )
    .await;
    assert_eq!(network["data"]["requests"][0]["status"], 500);

    let nav = run_ok(
        &state,
        &origin,
        &[
            "browser".into(),
            "navigate".into(),
            "--url".into(),
            "https://workshop.perish/".into(),
            "--tab".into(),
            "7".into(),
        ],
    )
    .await;
    assert_eq!(nav["data"]["url"], "https://workshop.perish/");

    let reload = run_ok(
        &state,
        &origin,
        &[
            "browser".into(),
            "reload".into(),
            "--tab".into(),
            "7".into(),
        ],
    )
    .await;
    assert_eq!(reload["data"]["reloaded"], true);

    let shot_path = tmp.path().join("out/shot.png");
    let shot_saved = run_ok(
        &state,
        &origin,
        &[
            "browser".into(),
            "screenshot".into(),
            "--tab".into(),
            "7".into(),
            "--out".into(),
            shot_path.to_str().unwrap().into(),
        ],
    )
    .await;
    assert_eq!(shot_saved["ok"], true);
    assert_eq!(shot_saved["bytes"], png_bytes.len());
    assert_eq!(fs::read(&shot_path).unwrap(), png_bytes);

    let shot_raw = run_ok(
        &state,
        &origin,
        &[
            "browser".into(),
            "screenshot".into(),
            "--tab".into(),
            "7".into(),
        ],
    )
    .await;
    assert_eq!(shot_raw["data"]["data_base64"], png_b64);

    responder.abort();
}

#[test]
fn browser_setup_command() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).unwrap();

    let missing = run_cli(
        &state,
        "https://workshop.perish",
        &["browser", "setup", "--no-open"],
    );
    assert!(!missing.status.success());
    let err = String::from_utf8_lossy(&missing.stderr);
    assert!(err.contains("chrome extension not installed"), "{err}");

    let ext = state.join("embeds").join("chrome");
    fs::create_dir_all(&ext).unwrap();
    fs::write(ext.join("manifest.json"), "{}").unwrap();

    let ok = run_cli(
        &state,
        "https://workshop.perish/",
        &["browser", "setup", "--no-open"],
    );
    assert!(
        ok.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let stdout = String::from_utf8_lossy(&ok.stdout);
    let body: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(body["api_url"], "https://workshop.perish");
    assert_eq!(body["extension_dir"], ext.to_string_lossy().as_ref());
    assert_eq!(body["clipboard"], false);
    assert_eq!(body["revealed"], false);

    let boot_path = ext.join("bootstrap.json");
    let boot: Value = serde_json::from_str(&fs::read_to_string(&boot_path).unwrap()).unwrap();
    assert_eq!(boot["apiUrl"], "https://workshop.perish");
}
