use base64::{Engine, engine::general_purpose::STANDARD as B64};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tempfile::tempdir;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Mutex,
};
use workshop_channel::{
    BotSecret, ChannelError, ChannelVault, MemoryKeyProvider, TenantTokenCache, build_http_client,
    delivery::{FeishuCredentials, MAX_DRIVE_BYTES, OfficeClient},
};
use workshop_core::{ActorKind, CapabilityScope, ChannelId, DriveDocRef, OfficeAction};

#[derive(Clone, Debug)]
struct Captured {
    method: String,
    target: String,
    auth: Option<String>,
    body: String,
}

async fn read_request(sock: &mut TcpStream) -> Option<Captured> {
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
    let (auth, content_len) = parse_headers(lines);
    while buf.len() < header_end + content_len {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let end = buf.len().min(header_end + content_len);
    let body = String::from_utf8_lossy(&buf[header_end..end]).to_string();
    Some(Captured {
        method,
        target,
        auth,
        body,
    })
}

fn parse_headers<'a>(lines: impl Iterator<Item = &'a str>) -> (Option<String>, usize) {
    let mut auth = None;
    let mut len = 0usize;
    for line in lines {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        if k.eq_ignore_ascii_case("authorization") {
            auth = Some(v.trim().to_string());
        } else if k.eq_ignore_ascii_case("content-length") {
            len = v.trim().parse().unwrap_or(0);
        }
    }
    (auth, len)
}

async fn send_json(sock: &mut TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = sock.write_all(resp.as_bytes()).await;
}

async fn handle_office_conn(
    mut sock: TcpStream,
    token_hits: &AtomicUsize,
    captured: &Mutex<Vec<Captured>>,
) {
    let Some(req) = read_request(&mut sock).await else {
        return;
    };
    if req.target.contains("/tenant_access_token/internal") {
        token_hits.fetch_add(1, Ordering::SeqCst);
        let tok = r#"{"code":0,"tenant_access_token":"t-office-cached-999","expire":7200}"#;
        send_json(&mut sock, "200 OK", tok).await;
        return;
    }
    captured.lock().await.push(req.clone());
    if req.target == "/open-apis/drive/v1/files/file_ok/download" {
        let payload = b"hello-drive-bytes";
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        let _ = sock.write_all(head.as_bytes()).await;
        let _ = sock.write_all(payload).await;
    } else if req.target == "/open-apis/docx/v1/documents/doc_err" {
        let err =
            r#"{"code":99991663,"msg":"denied for t-office-cached-999 sec_office_super_secret"}"#;
        send_json(&mut sock, "200 OK", err).await;
    } else {
        let body = serde_json::json!({
            "code": 0,
            "msg": "success",
            "data": { "method": req.method, "target": req.target }
        })
        .to_string();
        send_json(&mut sock, "200 OK", &body).await;
    }
}

async fn handle_cap_conn(mut sock: TcpStream) {
    let Some(req) = read_request(&mut sock).await else {
        return;
    };
    if req.target.contains("/tenant_access_token/internal") {
        let tok = r#"{"code":0,"tenant_access_token":"t-cap-token","expire":7200}"#;
        send_json(&mut sock, "200 OK", tok).await;
    } else if req.target.contains("too_big_header") {
        let over = MAX_DRIVE_BYTES + 1;
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {over}\r\nConnection: close\r\n\r\n"
        );
        let _ = sock.write_all(head.as_bytes()).await;
    } else if req.target.contains("too_big_stream") {
        stream_oversized(&mut sock).await;
    }
}

async fn stream_oversized(sock: &mut TcpStream) {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
    let _ = sock.write_all(head.as_bytes()).await;
    let chunk = vec![b'a'; 1024 * 1024];
    let hdr = format!("{:x}\r\n", chunk.len());
    for _ in 0..21 {
        let ok = sock.write_all(hdr.as_bytes()).await.is_ok()
            && sock.write_all(&chunk).await.is_ok()
            && sock.write_all(b"\r\n").await.is_ok();
        if !ok {
            break;
        }
    }
    let _ = sock.write_all(b"0\r\n\r\n").await;
}

fn setup_office(api_base: String) -> (tempfile::TempDir, OfficeClient, FeishuCredentials) {
    let dir = tempdir().unwrap();
    let keys = Arc::new(MemoryKeyProvider::random().unwrap());
    let vault = ChannelVault::with_provider(dir.path().join("vault"), keys);
    let channel_id = ChannelId::new();
    let bot = BotSecret {
        app_id: "cli_office".into(),
        app_secret: "sec_office_super_secret".into(),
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
    let client = OfficeClient::new(vault, TenantTokenCache::new(build_http_client().unwrap()));
    (
        dir,
        client,
        FeishuCredentials::with_api_base(handle, api_base),
    )
}

fn sample_actions() -> Vec<OfficeAction> {
    vec![
        OfficeAction::DocGet {
            document_id: "dox1".into(),
        },
        OfficeAction::DocRawContent {
            document_id: "dox1".into(),
        },
        OfficeAction::DocListBlocks {
            document_id: "dox1".into(),
            page_size: Some(20),
            page_token: Some("pt1".into()),
        },
        OfficeAction::DocCreate {
            title: "Spec".into(),
            folder_token: Some("fld1".into()),
        },
        OfficeAction::DocAppendBlocks {
            document_id: "dox1".into(),
            block_id: "blk1".into(),
            children: serde_json::json!([{"block_type": 2}]),
            index: Some(0),
        },
        OfficeAction::DocUpdateBlock {
            document_id: "dox1".into(),
            block_id: "blk1".into(),
            payload: serde_json::json!({"update_text_elements": {}}),
        },
        OfficeAction::WikiListSpaces {
            page_size: Some(10),
            page_token: None,
        },
        OfficeAction::WikiGetNode {
            token: "wik1".into(),
            obj_type: Some("wiki".into()),
        },
        OfficeAction::WikiListNodes {
            space_id: "sp1".into(),
            parent_node_token: Some("nd0".into()),
            page_size: Some(15),
            page_token: None,
        },
        OfficeAction::WikiCreateNode {
            space_id: "sp1".into(),
            obj_type: "docx".into(),
            node_type: "origin".into(),
            parent_node_token: Some("nd0".into()),
            title: Some("New".into()),
        },
        OfficeAction::DriveListFiles {
            folder_token: Some("fld1".into()),
            page_size: Some(25),
            page_token: None,
        },
        OfficeAction::DriveFileMeta {
            request_docs: vec![DriveDocRef {
                doc_token: "dox1".into(),
                doc_type: "docx".into(),
            }],
        },
        OfficeAction::DriveCreateFolder {
            name: "Reports".into(),
            folder_token: "fld1".into(),
        },
        OfficeAction::DriveUpload {
            file_name: "note.txt".into(),
            parent_type: "explorer".into(),
            parent_node: "fld1".into(),
            data_base64: B64.encode(b"payload-a"),
        },
        OfficeAction::DriveUpload {
            file_name: "img.png".into(),
            parent_type: "docx_image".into(),
            parent_node: "dox1".into(),
            data_base64: B64.encode(b"payload-b"),
        },
    ]
}

#[tokio::test]
async fn office_client_executes_docs_wiki_drive_and_reuses_token() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let token_hits = Arc::new(AtomicUsize::new(0));
    let seen = Arc::new(Mutex::new(Vec::<Captured>::new()));
    let th = token_hits.clone();
    let captured = seen.clone();

    let server = tokio::spawn(async move {
        for _ in 0..18 {
            if let Ok((sock, _)) = listener.accept().await {
                handle_office_conn(sock, &th, &captured).await;
            }
        }
    });

    let (_dir, client, creds) = setup_office(format!("http://{addr}"));
    for action in &sample_actions() {
        let out = client.execute(&creds, action).await.unwrap();
        assert!(out.get("target").is_some());
    }

    let dl = client
        .execute(
            &creds,
            &OfficeAction::DriveDownload {
                file_token: "file_ok".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(dl["byte_len"], 17);
    assert_eq!(dl["content_type"], "text/plain");
    assert_eq!(
        B64.decode(dl["data_base64"].as_str().unwrap()).unwrap(),
        b"hello-drive-bytes"
    );

    let api_err = client
        .execute(
            &creds,
            &OfficeAction::DocGet {
                document_id: "doc_err".into(),
            },
        )
        .await
        .unwrap_err();
    let msg = api_err.to_string();
    assert!(msg.contains("99991663"));
    assert!(!msg.contains("t-office-cached-999"));
    assert!(!msg.contains("sec_office_super_secret"));

    assert_eq!(token_hits.load(Ordering::SeqCst), 1);
    let log = seen.lock().await;
    assert!(
        log.iter()
            .all(|c| c.auth.as_deref() == Some("Bearer t-office-cached-999"))
    );
    for (method, target) in [
        ("GET", "/open-apis/docx/v1/documents/dox1"),
        ("GET", "/open-apis/docx/v1/documents/dox1/raw_content"),
        (
            "GET",
            "/open-apis/docx/v1/documents/dox1/blocks?page_size=20&page_token=pt1",
        ),
        ("POST", "/open-apis/docx/v1/documents"),
        (
            "POST",
            "/open-apis/docx/v1/documents/dox1/blocks/blk1/children",
        ),
        ("PATCH", "/open-apis/docx/v1/documents/dox1/blocks/blk1"),
        ("GET", "/open-apis/wiki/v2/spaces?page_size=10"),
        (
            "GET",
            "/open-apis/wiki/v2/spaces/get_node?token=wik1&obj_type=wiki",
        ),
        (
            "GET",
            "/open-apis/wiki/v2/spaces/sp1/nodes?page_size=15&parent_node_token=nd0",
        ),
        ("POST", "/open-apis/wiki/v2/spaces/sp1/nodes"),
        (
            "GET",
            "/open-apis/drive/v1/files?page_size=25&folder_token=fld1",
        ),
        ("POST", "/open-apis/drive/v1/metas/batch_query"),
        ("POST", "/open-apis/drive/v1/files/create_folder"),
        ("POST", "/open-apis/drive/v1/files/upload_all"),
        ("POST", "/open-apis/drive/v1/medias/upload_all"),
    ] {
        assert!(log.iter().any(|c| c.method == method && c.target == target));
    }
    assert!(
        log.iter()
            .any(|c| c.target.ends_with("files/upload_all") && c.body.contains("payload-a"))
    );
    assert!(
        log.iter()
            .any(|c| c.target.ends_with("medias/upload_all") && c.body.contains("payload-b"))
    );
    let _ = server.await;
}

#[tokio::test]
async fn office_client_rejects_traversal_and_enforces_drive_size_caps() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        for _ in 0..3 {
            if let Ok((sock, _)) = listener.accept().await {
                handle_cap_conn(sock).await;
            }
        }
    });

    let (_dir, client, creds) = setup_office(format!("http://{addr}"));
    for bad in ["../etc", "a/b", "doc?x=1", "doc#frag", "doc space", ""] {
        let act = OfficeAction::DocGet {
            document_id: bad.into(),
        };
        assert!(matches!(
            client.execute(&creds, &act).await,
            Err(ChannelError::Protocol(_))
        ));
    }

    let hdr_act = OfficeAction::DriveDownload {
        file_token: "too_big_header".into(),
    };
    assert!(matches!(
        client.execute(&creds, &hdr_act).await,
        Err(ChannelError::Protocol(_))
    ));

    let stream_act = OfficeAction::DriveDownload {
        file_token: "too_big_stream".into(),
    };
    assert!(matches!(
        client.execute(&creds, &stream_act).await,
        Err(ChannelError::Protocol(_))
    ));

    let up_act = OfficeAction::DriveUpload {
        file_name: "big.bin".into(),
        parent_type: "explorer".into(),
        parent_node: "fld1".into(),
        data_base64: B64.encode(vec![0u8; MAX_DRIVE_BYTES + 1]),
    };
    assert!(matches!(
        client.execute(&creds, &up_act).await,
        Err(ChannelError::Protocol(_))
    ));

    let dbg = format!("{creds:?} {client:?}");
    assert!(!dbg.contains(&creds.credential.cap_token));
    assert!(!dbg.contains(&creds.credential.nonce));
    assert!(!dbg.contains("sec_office_super_secret"));
    let _ = server.await;
}

#[test]
fn office_action_scopes_writes_and_serde_tags() {
    let get = OfficeAction::DocGet {
        document_id: "d1".into(),
    };
    let create = OfficeAction::DocCreate {
        title: "T".into(),
        folder_token: None,
    };
    let wiki_r = OfficeAction::WikiListSpaces {
        page_size: None,
        page_token: None,
    };
    let wiki_w = OfficeAction::WikiCreateNode {
        space_id: "s1".into(),
        obj_type: "docx".into(),
        node_type: "origin".into(),
        parent_node_token: None,
        title: None,
    };
    let drive_r = OfficeAction::DriveDownload {
        file_token: "f1".into(),
    };
    let drive_w = OfficeAction::DriveCreateFolder {
        name: "dir".into(),
        folder_token: "".into(),
    };

    assert!(!get.is_write() && get.scope() == "docx:document:readonly");
    assert!(create.is_write() && create.scope() == "docx:document");
    assert!(!wiki_r.is_write() && wiki_r.scope() == "wiki:wiki:readonly");
    assert!(wiki_w.is_write() && wiki_w.scope() == "wiki:wiki");
    assert!(!drive_r.is_write() && drive_r.scope() == "drive:drive:readonly");
    assert!(drive_w.is_write() && drive_w.scope() == "drive:drive");
    assert_eq!(serde_json::to_value(&get).unwrap()["action"], "doc_get");
    assert_eq!(
        serde_json::to_value(&wiki_w).unwrap()["action"],
        "wiki_create_node"
    );
}
