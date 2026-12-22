use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tempfile::tempdir;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use workshop_channel::{
    BotSecret, ChannelError, ChannelVault, MemoryKeyProvider, TenantTokenCache, build_http_client,
    delivery::{
        BrokerConfig, BrokerPolicy, CapabilityBroker, FeishuCredentials, MAX_BROKER_RESPONSE_BYTES,
    },
};
use workshop_core::{ActorKind, BrokerMethod, BrokerRequest, CapabilityScope, ChannelId};

struct ReqLine {
    method: String,
    target: String,
}

async fn read_http(sock: &mut TcpStream) -> Option<ReqLine> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut parts = lines.next()?.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut content_len = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    while buf.len() < header_end + content_len {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    Some(ReqLine { method, target })
}

async fn write_http(sock: &mut TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = sock.write_all(resp.as_bytes()).await;
}

async fn handle_basic_conn(mut sock: TcpStream, hits: &AtomicUsize) {
    let Some(line) = read_http(&mut sock).await else {
        return;
    };
    if line.target.contains("/tenant_access_token/internal") {
        let tok = r#"{"code":0,"tenant_access_token":"t-broker-tok-42","expire":7200}"#;
        write_http(&mut sock, "200 OK", tok).await;
        return;
    }
    hits.fetch_add(1, Ordering::SeqCst);
    let body = serde_json::json!({
        "code": 0,
        "data": { "method": line.method, "path": line.target }
    })
    .to_string();
    write_http(&mut sock, "200 OK", &body).await;
}

async fn handle_audit_conn(mut sock: TcpStream) {
    let Some(line) = read_http(&mut sock).await else {
        return;
    };
    if line.target.contains("/tenant_access_token/internal") {
        let tok = r#"{"code":0,"tenant_access_token":"t-secret-bearer-777","expire":7200}"#;
        write_http(&mut sock, "200 OK", tok).await;
    } else if line.target.contains("echo_secret") {
        let body = r#"{"code":0,"data":{"tenant_access_token":"t-secret-bearer-777","note":"leaked sec_broker_secret_xyz"}}"#;
        write_http(&mut sock, "200 OK", body).await;
    } else if line.target.contains("fail_secret") {
        let body = r#"{"code":500,"msg":"Authorization Bearer t-secret-bearer-777 sec_broker_secret_xyz"}"#;
        write_http(&mut sock, "500 Internal Server Error", body).await;
    } else if line.target.contains("oversized") {
        let over = MAX_BROKER_RESPONSE_BYTES + 1;
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {over}\r\nConnection: close\r\n\r\n"
        );
        let _ = sock.write_all(head.as_bytes()).await;
    } else {
        write_http(&mut sock, "200 OK", r#"{"code":0,"data":{"ok":true}}"#).await;
    }
}

fn setup_broker(
    api_base: String,
    config: BrokerConfig,
) -> (tempfile::TempDir, CapabilityBroker, FeishuCredentials) {
    let dir = tempdir().unwrap();
    let keys = Arc::new(MemoryKeyProvider::random().unwrap());
    let vault = ChannelVault::with_provider(dir.path().join("vault"), keys);
    let channel_id = ChannelId::new();
    let bot = BotSecret {
        app_id: "cli_broker".into(),
        app_secret: "sec_broker_secret_xyz".into(),
        encrypt_key: None,
        verification_token: None,
    };
    vault.put_bot(channel_id, "bot", &bot).unwrap();
    let handle = vault
        .issue_handle(
            channel_id,
            ActorKind::Bot,
            "bot",
            CapabilityScope::Delivery,
            300,
        )
        .unwrap();
    let broker = CapabilityBroker::with_config(
        vault,
        TenantTokenCache::new(build_http_client().unwrap()),
        config,
    );
    (
        dir,
        broker,
        FeishuCredentials::with_api_base(handle, api_base),
    )
}

fn req(method: BrokerMethod, path: &str) -> BrokerRequest {
    BrokerRequest {
        method,
        path: path.into(),
        query: vec![],
        body: None,
        idempotency_key: None,
        reason: None,
    }
}

#[tokio::test]
async fn broker_executes_allowed_reads_and_idempotent_writes() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let upstream_hits = Arc::new(AtomicUsize::new(0));
    let hits = upstream_hits.clone();

    let server = tokio::spawn(async move {
        for _ in 0..6 {
            if let Ok((sock, _)) = listener.accept().await {
                handle_basic_conn(sock, &hits).await;
            }
        }
    });

    let (_dir, broker, creds) = setup_broker(format!("http://{addr}"), BrokerConfig::default());
    let ro = BrokerPolicy::read_only();

    let r1 = broker
        .execute(
            &creds,
            &req(BrokerMethod::Get, "calendar/v4/calendars"),
            &ro,
        )
        .await
        .unwrap();
    assert_eq!(r1.status, 200);
    assert_eq!(r1.domain, "calendar");
    assert_eq!(r1.scope, "calendar:calendar:readonly");
    assert!(!r1.is_write);

    let r2 = broker
        .execute(
            &creds,
            &req(BrokerMethod::Get, "/open-apis/bitable/v1/apps/a1/tables"),
            &ro,
        )
        .await
        .unwrap();
    assert_eq!(r2.domain, "bitable");
    assert_eq!(r2.scope, "bitable:app:readonly");

    let r3 = broker
        .execute(
            &creds,
            &req(BrokerMethod::Get, "/open-apis/task/v2/tasks"),
            &ro,
        )
        .await
        .unwrap();
    assert_eq!(r3.domain, "task");
    assert_eq!(r3.scope, "task:task:read");

    let rw = BrokerPolicy::with_writes(Some(vec!["task:task:write".into()]));
    let write_req = BrokerRequest {
        method: BrokerMethod::Post,
        path: "task/v2/tasks".into(),
        query: vec![],
        body: Some(serde_json::json!({"summary": "Ship P-47A"})),
        idempotency_key: Some("idem-task-1".into()),
        reason: Some("create task".into()),
    };
    let w1 = broker.execute(&creds, &write_req, &rw).await.unwrap();
    let w2 = broker.execute(&creds, &write_req, &rw).await.unwrap();
    assert_eq!(w1.receipt_id, w2.receipt_id);
    assert!(w1.is_write);
    assert_eq!(w1.scope, "task:task:write");
    assert_eq!(upstream_hits.load(Ordering::SeqCst), 4);

    let mut conflict = req(BrokerMethod::Post, "task/v2/tasks/other");
    conflict.idempotency_key = Some("idem-task-1".into());
    assert!(matches!(
        broker.execute(&creds, &conflict, &rw).await,
        Err(ChannelError::Protocol(_))
    ));
    drop(server);
}

#[tokio::test]
async fn broker_denies_hard_blocked_ssrf_unknown_and_unauthorized_writes() {
    let (_dir, broker, creds) = setup_broker("http://127.0.0.1:9".into(), BrokerConfig::default());
    let allow_all = BrokerPolicy::with_writes(None);
    let read_only = BrokerPolicy::read_only();

    for blocked in [
        "/open-apis/auth/v3/tenant_access_token/internal",
        "auth/v3/app_access_token/internal",
        "/open-apis/authen/v1/user_info",
        "/open-apis/security_and_compliance/v1/events",
        "/open-apis/application/v6/applications/cli_1",
    ] {
        let r = req(BrokerMethod::Get, blocked);
        assert!(matches!(
            broker.execute(&creds, &r, &allow_all).await,
            Err(ChannelError::CapabilityDenied(_))
        ));
    }

    for ssrf in [
        "https://evil.com/open-apis/task/v2/tasks",
        "//evil.com/open-apis/task/v2/tasks",
        "/open-apis/calendar/v4/../../auth/v3/token",
        "calendar/v4/%2e%2e/auth/v3/token",
        "user@evil.com/calendar/v4/calendars",
        "/open-apis/calendar/v4/calendars?inject=1",
        "/admin/secret",
    ] {
        let r = req(BrokerMethod::Get, ssrf);
        assert!(matches!(
            broker.execute(&creds, &r, &allow_all).await,
            Err(ChannelError::Protocol(_))
        ));
    }

    for unknown in ["/open-apis/im/v1/messages", "/open-apis/unknown/v1/items"] {
        let r = req(BrokerMethod::Get, unknown);
        assert!(matches!(
            broker.execute(&creds, &r, &allow_all).await,
            Err(ChannelError::CapabilityDenied(_))
        ));
    }

    let missing_idem = req(BrokerMethod::Post, "/open-apis/task/v2/tasks");
    assert!(matches!(
        broker.execute(&creds, &missing_idem, &allow_all).await,
        Err(ChannelError::Protocol(_))
    ));

    let mut write_idem = req(BrokerMethod::Post, "/open-apis/task/v2/tasks");
    write_idem.idempotency_key = Some("idem-2".into());
    assert!(matches!(
        broker.execute(&creds, &write_idem, &read_only).await,
        Err(ChannelError::CapabilityDenied(_))
    ));

    let wrong_scope = BrokerPolicy::with_writes(Some(vec!["calendar:calendar".into()]));
    assert!(matches!(
        broker.execute(&creds, &write_idem, &wrong_scope).await,
        Err(ChannelError::CapabilityDenied(_))
    ));

    for (method, path) in [
        (BrokerMethod::Post, "/open-apis/contact/v3/users"),
        (BrokerMethod::Post, "/open-apis/okr/v1/periods"),
        (BrokerMethod::Delete, "/open-apis/minutes/v1/minutes/m1"),
    ] {
        let mut r = req(method, path);
        r.idempotency_key = Some("idem-ro-write".into());
        assert!(matches!(
            broker.execute(&creds, &r, &allow_all).await,
            Err(ChannelError::CapabilityDenied(_))
        ));
    }
}

#[tokio::test]
async fn broker_rate_limits_and_redacts_secrets_and_caps_response_size() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        for _ in 0..6 {
            if let Ok((sock, _)) = listener.accept().await {
                handle_audit_conn(sock).await;
            }
        }
    });

    let cfg = BrokerConfig {
        rate_limit: 2,
        rate_window: Duration::from_millis(250),
        max_audits: 100,
        max_idempotency: 100,
    };
    let (_dir, broker, creds) = setup_broker(format!("http://{addr}"), cfg);
    let ro = BrokerPolicy::read_only();

    let ok = broker
        .execute(
            &creds,
            &req(BrokerMethod::Get, "/open-apis/calendar/v4/echo_secret"),
            &ro,
        )
        .await
        .unwrap();
    let ok_json = serde_json::to_string(&ok).unwrap();
    assert!(!ok_json.contains("t-secret-bearer-777"));
    assert!(!ok_json.contains("sec_broker_secret_xyz"));

    let err = broker
        .execute(
            &creds,
            &req(BrokerMethod::Get, "/open-apis/calendar/v4/fail_secret"),
            &ro,
        )
        .await
        .unwrap_err();
    let err_str = err.to_string();
    assert!(!err_str.contains("t-secret-bearer-777"));
    assert!(!err_str.contains("sec_broker_secret_xyz"));

    let limited = broker
        .execute(
            &creds,
            &req(BrokerMethod::Get, "/open-apis/calendar/v4/calendars"),
            &ro,
        )
        .await
        .unwrap_err();
    assert!(matches!(limited, ChannelError::CapabilityDenied(_)));

    tokio::time::sleep(Duration::from_millis(280)).await;
    let over_err = broker
        .execute(
            &creds,
            &req(BrokerMethod::Get, "/open-apis/calendar/v4/oversized"),
            &ro,
        )
        .await
        .unwrap_err();
    assert!(matches!(over_err, ChannelError::Protocol(_)));

    let audits = broker.audits_for(creds.credential.channel_id).await;
    assert_eq!(audits.len(), 4);
    let audits_json = serde_json::to_string(&audits).unwrap();
    assert!(!audits_json.contains("t-secret-bearer-777"));
    assert!(!audits_json.contains("sec_broker_secret_xyz"));

    let dbg = format!("{broker:?} {creds:?}");
    assert!(!dbg.contains("t-secret-bearer-777"));
    assert!(!dbg.contains("sec_broker_secret_xyz"));
    assert!(!dbg.contains(&creds.credential.cap_token));
    drop(server);
}
