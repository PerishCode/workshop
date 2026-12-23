use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{Certificate, Client, RequestBuilder};
use rustls::{
    ClientConfig, RootCertStore,
    pki_types::{CertificateDer, ServerName},
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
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
async fn ws_connect_raw(
    origin: &str,
    ca_path: &Path,
    path: &str,
    headers: &[(&str, &str)],
) -> std::result::Result<WsClient, u16> {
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
    let mut req = format!(
        "GET {path} HTTP/1.1\r\nHost: {authority}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n"
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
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
    let status: u16 = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    if status != 101 {
        return Err(status);
    }
    buf.drain(..end);
    Ok(WsClient { stream, buf })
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

    async fn close(mut self) {
        let _ = self.send_frame(0x8, &[]).await;
        let _ = self.stream.shutdown().await;
    }
}

async fn send(req: RequestBuilder, status: u16) -> Value {
    let reply = req.send().await.unwrap();
    let code = reply.status().as_u16();
    let data = reply.text().await.unwrap();
    assert_eq!(code, status, "{data}");
    serde_json::from_str(&data).unwrap()
}

fn spawn_daemon(path: &Path) -> (Process, String, Client) {
    let web = path.join("web");
    fs::create_dir(&web).unwrap();
    fs::write(web.join("index.html"), "Workshop").unwrap();
    let mut daemon = Process(
        Command::new(env!("CARGO_BIN_EXE_workshopd"))
            .env("WORKSHOP_RUNTIME_MODE", "stub")
            .env_remove("WORKSHOP_WEB_DIR")
            .arg("--state-dir")
            .arg(path)
            .args(["--bind", "127.0.0.1:0", "--host", "workshop.perish"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let origin = BufReader::new(daemon.0.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap();
    let cert = Certificate::from_pem(&fs::read(path.join("ca.pem")).unwrap()).unwrap();
    let client = Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .add_root_certificate(cert)
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    (daemon, origin, client)
}

#[tokio::test]
async fn browser_relay_lifecycle() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let (_daemon, origin, client) = spawn_daemon(path);
    let api = format!("{origin}/api/v1");
    let ca = path.join("ca.pem");

    let initial = send(client.get(format!("{api}/browser/status")), 200).await;
    assert_eq!(initial["connected"], false);
    assert!(initial["extension_version"].is_null());
    assert!(initial["connected_at"].is_null());
    assert_eq!(initial["tabs"], json!([]));

    let offline = send(
        client
            .post(format!("{api}/browser/command"))
            .json(&json!({"command": "tabs"})),
        503,
    )
    .await;
    assert_eq!(
        offline["error"],
        "chrome extension not connected; load ~/.local/state/workshop/embeds/chrome"
    );

    let group = send(
        client
            .post(format!("{api}/groups"))
            .json(&json!({"title": "Browser"})),
        201,
    )
    .await;
    let lease_token = group["lease_token"].as_str().unwrap();

    assert_eq!(
        ws_connect_raw(
            &origin,
            &ca,
            "/api/v1/browser/stream",
            &[("Authorization", &format!("Bearer {lease_token}"))],
        )
        .await
        .err(),
        Some(403)
    );
    assert_eq!(
        ws_connect_raw(
            &origin,
            &ca,
            &format!("/api/v1/browser/stream?token={lease_token}"),
            &[],
        )
        .await
        .err(),
        Some(403)
    );
    assert_eq!(
        ws_connect_raw(&origin, &ca, "/api/v1/browser/stream?token=bad.token", &[])
            .await
            .err(),
        Some(401)
    );
    assert_eq!(
        ws_connect_raw(
            &origin,
            &ca,
            "/api/v1/browser/stream",
            &[
                ("Origin", "https://evil.test"),
                ("Sec-Fetch-Site", "cross-site"),
            ],
        )
        .await
        .err(),
        Some(403)
    );

    let mut ws = ws_connect_raw(
        &origin,
        &ca,
        "/api/v1/browser/stream",
        &[
            (
                "Origin",
                "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            ),
            ("Sec-Fetch-Site", "cross-site"),
        ],
    )
    .await
    .unwrap();

    ws.send_json(&json!({
        "type": "hello",
        "data": {
            "extension_id": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "version": "0.1.0",
            "tabs": [{"id": 1, "url": "https://workshop.perish/", "title": "Workshop", "active": true}]
        }
    }))
    .await;

    let mut connected = Value::Null;
    for _ in 0..20 {
        let s = send(
            client
                .get(format!("{api}/browser/status"))
                .bearer_auth(lease_token),
            200,
        )
        .await;
        if s["connected"] == true {
            connected = s;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(connected["connected"], true);
    assert_eq!(connected["extension_version"], "0.1.0");
    assert!(connected["connected_at"].is_string());
    assert_eq!(connected["tabs"].as_array().unwrap().len(), 1);

    ws.send_json(&json!({"type": "ping"})).await;
    let pong = ws.recv_json().await.unwrap();
    assert_eq!(pong["type"], "pong");

    ws.send_json(&json!({
        "type": "tabs",
        "data": {
            "tabs": [
                {"id": 1, "url": "https://workshop.perish/", "title": "Workshop", "active": false},
                {"id": 2, "url": "http://localhost:5173/", "title": "Dev", "active": true}
            ]
        }
    }))
    .await;
    tokio::time::sleep(Duration::from_millis(40)).await;
    let updated = send(client.get(format!("{api}/browser/status")), 200).await;
    assert_eq!(updated["tabs"].as_array().unwrap().len(), 2);

    send(
        client
            .post(format!("{api}/browser/command"))
            .json(&json!({"command": "bogus"})),
        400,
    )
    .await;
    send(
        client
            .post(format!("{api}/browser/command"))
            .json(&json!({"command": "navigate"})),
        400,
    )
    .await;

    let http_client = client.clone();
    let cmd_url = format!("{api}/browser/command");
    let lease = lease_token.to_string();
    let cmd_task = tokio::spawn(async move {
        send(
            http_client.post(&cmd_url).bearer_auth(&lease).json(&json!({
                "command": "dom",
                "tab_id": 2,
                "selector": "#app",
                "max_chars": 2000
            })),
            200,
        )
        .await
    });

    let req = ws.recv_json().await.unwrap();
    assert_eq!(req["type"], "request");
    assert_eq!(req["data"]["command"], "dom");
    assert_eq!(req["data"]["tab_id"], 2);
    assert_eq!(req["data"]["selector"], "#app");
    assert_eq!(req["data"]["max_chars"], 2000);
    let req_id = req["data"]["id"].as_str().unwrap().to_string();

    ws.send_json(&json!({
        "type": "response",
        "id": req_id,
        "ok": true,
        "data": {"url": "http://localhost:5173/", "text": "hello"}
    }))
    .await;
    let cmd_res = cmd_task.await.unwrap();
    assert_eq!(cmd_res["ok"], true);
    assert_eq!(cmd_res["data"]["text"], "hello");

    let err_client = client.clone();
    let err_url = format!("{api}/browser/command");
    let err_task = tokio::spawn(async move {
        send(
            err_client
                .post(&err_url)
                .json(&json!({"command": "console", "tab_id": 99})),
            502,
        )
        .await
    });
    let err_req = ws.recv_json().await.unwrap();
    let err_id = err_req["data"]["id"].as_str().unwrap().to_string();
    ws.send_json(&json!({
        "type": "response",
        "data": {"id": err_id, "ok": false, "error": "tab not found"}
    }))
    .await;
    let err_res = err_task.await.unwrap();
    assert_eq!(err_res["error"], "tab not found");

    send(
        client
            .post(format!("{api}/browser/command"))
            .json(&json!({"command": "network", "timeout_ms": 80})),
        504,
    )
    .await;
    let _timed_out = ws.recv_json().await.unwrap();

    let mut ws2 = ws_connect_raw(&origin, &ca, "/api/v1/browser/stream", &[])
        .await
        .unwrap();
    ws2.send_json(&json!({
        "type": "hello",
        "data": {"extension_id": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "version": "0.2.0", "tabs": []}
    }))
    .await;
    tokio::time::sleep(Duration::from_millis(40)).await;
    assert!(ws.recv_json().await.is_none());

    let after_replace = send(client.get(format!("{api}/browser/status")), 200).await;
    assert_eq!(after_replace["connected"], true);
    assert_eq!(after_replace["extension_version"], "0.2.0");

    let mid_client = client.clone();
    let mid_url = format!("{api}/browser/command");
    let mid_task = tokio::spawn(async move {
        send(
            mid_client
                .post(&mid_url)
                .json(&json!({"command": "reload"})),
            503,
        )
        .await
    });
    let _mid_req = ws2.recv_json().await.unwrap();
    ws2.close().await;
    let mid_res = mid_task.await.unwrap();
    assert_eq!(
        mid_res["error"],
        "chrome extension not connected; load ~/.local/state/workshop/embeds/chrome"
    );

    tokio::time::sleep(Duration::from_millis(40)).await;
    let disconnected = send(client.get(format!("{api}/browser/status")), 200).await;
    assert_eq!(disconnected["connected"], false);
}
mod gui;
