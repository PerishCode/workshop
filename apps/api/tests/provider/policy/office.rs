use super::*;
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

const SECRET: &str = "sec_p47b_secret_xyz";
const TOKEN: &str = "t-p47b-mock-tok";

struct MockReq {
    method: String,
    target: String,
    auth: Option<String>,
}

async fn read_mock_req(sock: &mut TcpStream) -> Option<MockReq> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let n = sock.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_string();
    let target = first.next()?.to_string();
    let (mut auth, mut len) = (None, 0usize);
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("authorization") {
                auth = Some(v.trim().to_string());
            } else if k.eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    while buf.len() < head_end + len {
        let n = sock.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Some(MockReq {
        method,
        target,
        auth,
    })
}

async fn write_reply(sock: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = sock.write_all(head.as_bytes()).await;
    let _ = sock.write_all(body).await;
}

async fn handle_mock(mut sock: TcpStream, hits: Arc<AtomicUsize>) {
    let Some(req) = read_mock_req(&mut sock).await else {
        return;
    };
    if req.target.contains("/tenant_access_token/internal") {
        let body = json!({"code": 0, "tenant_access_token": TOKEN, "expire": 7200}).to_string();
        write_reply(&mut sock, "200 OK", "application/json", body.as_bytes()).await;
        return;
    }
    hits.fetch_add(1, Ordering::SeqCst);
    if req.target == "/open-apis/drive/v1/files/file_ok/download" {
        write_reply(&mut sock, "200 OK", "text/plain", b"drive-payload-ok").await;
        return;
    }
    if req.target == "/open-apis/docx/v1/documents/doc_leak" {
        let msg = format!("denied {TOKEN} {SECRET}");
        let body = json!({"code": 99991663, "msg": msg}).to_string();
        write_reply(&mut sock, "200 OK", "application/json", body.as_bytes()).await;
        return;
    }
    if req.target == "/open-apis/calendar/v4/echo_secret" {
        let body = json!({
            "code": 0,
            "data": {"tenant_access_token": TOKEN, "note": format!("raw {SECRET}")}
        })
        .to_string();
        write_reply(&mut sock, "200 OK", "application/json", body.as_bytes()).await;
        return;
    }
    let auth_ok = req.auth.as_deref() == Some(&format!("Bearer {TOKEN}"));
    let body = json!({
        "code": 0,
        "msg": "ok",
        "data": {"method": req.method, "target": req.target, "auth_ok": auth_ok}
    })
    .to_string();
    write_reply(&mut sock, "200 OK", "application/json", body.as_bytes()).await;
}

async fn spawn_mock_feishu() -> (String, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let count = hits.clone();
    let task = tokio::spawn(async move {
        while let Ok((sock, _)) = listener.accept().await {
            tokio::spawn(handle_mock(sock, count.clone()));
        }
    });
    (format!("http://{addr}"), hits, task)
}

fn setup_office_env(feishu_base: &str) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (state, web, bin) = (root.join("state"), root.join("web"), root.join("bin"));
    for path in [&state, &web, &bin] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(web.join("index.html"), "<html>v1</html>").unwrap();
    for (name, body) in [("codex", SCRIPT), ("pi", pi::SCRIPT)] {
        let path = bin.join(name);
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let port = free_port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_CODEX_BIN", bin.join("codex"))
        .env("WORKSHOP_PI_BIN", bin.join("pi"))
        .env("WORKSHOP_QUOTA_DISABLE", "1")
        .env("WORKSHOP_CHANNEL_HOST", "disabled")
        .env("WORKSHOP_FEISHU_API_BASE", feishu_base)
        .env_remove("WORKSHOP_WEB_DIR")
        .env_remove("WORKSHOP_AGENT_NAME")
        .env("MOCK_ROOT", &root)
        .args(["--state-dir", state.to_str().unwrap()])
        .args(["--web-dir", web.to_str().unwrap()])
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let mut child = cmd.spawn().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut origin = String::new();
    reader.read_line(&mut origin).unwrap();
    let origin = origin.trim().to_string();
    std::thread::spawn(move || {
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            line.clear();
        }
    });
    let ca = fs::read(state.join("ca.pem")).unwrap();
    let client = Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .add_root_certificate(Certificate::from_pem(&ca).unwrap())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    Env {
        _dir: dir,
        root,
        state: state.clone(),
        client,
        api: format!("{origin}/api/v1"),
        _daemon: Process(child, state),
    }
}

async fn onboard_channel(env: &Env) -> String {
    let ch = env
        .post("channels", json!({"name": "office-feishu"}), 201)
        .await;
    let cid = text(&ch, "/channel/id");
    let ob = env
        .post(&format!("channels/{cid}/onboard"), json!({}), 201)
        .await;
    let iid = text(&ob, "/interaction/id");
    env.post(
        &format!("interactions/{iid}/resolve"),
        json!({"payload": {"app_id": "cli_p47b", "app_secret": SECRET}}),
        200,
    )
    .await;
    cid
}

fn assert_no_secret(raw: &str) {
    assert!(!raw.contains(SECRET), "secret leaked: {raw}");
    assert!(!raw.contains(TOKEN), "token leaked: {raw}");
}

async fn jpost(e: &Env, t: &str, p: &str, b: Value) -> Value {
    e.send(authed(e, Method::POST, p, t).json(&b), 200).await
}

async fn verify_office(env: &Env, cid: &str, leader_tok: &str, member_tok: &str, other_tok: &str) {
    let path = format!("channels/{cid}/office");
    let doc_get = json!({"action": "doc_get", "document_id": "dox1"});
    assert_eq!(as_post(env, other_tok, &path, doc_get.clone()).await, 403);
    let r = jpost(env, member_tok, &path, doc_get).await;
    assert_eq!(r["channel_id"], cid);
    assert_eq!(r["action"], "doc_get");
    assert_eq!(r["data"]["auth_ok"], true);
    assert_eq!(r["data"]["target"], "/open-apis/docx/v1/documents/dox1");

    let doc_create = json!({"action": "doc_create", "title": "Weekly Spec"});
    assert_eq!(
        as_post(env, member_tok, &path, doc_create.clone()).await,
        403
    );
    let created = jpost(env, leader_tok, &path, doc_create).await;
    assert_eq!(created["action"], "doc_create");
    assert_eq!(created["data"]["method"], "POST");

    let wiki_q = json!({"action": "wiki_list_spaces", "page_size": 10});
    let wiki = jpost(env, member_tok, &path, wiki_q).await;
    assert_eq!(wiki["action"], "wiki_list_spaces");
    assert_eq!(
        wiki["data"]["target"],
        "/open-apis/wiki/v2/spaces?page_size=10"
    );

    let wiki_b = json!({"action": "wiki_create_node", "space_id": "sp1", "obj_type": "docx", "node_type": "origin", "title": "Runbook"});
    assert_eq!(
        jpost(env, leader_tok, &path, wiki_b).await["action"],
        "wiki_create_node"
    );

    let dl_b = json!({"action": "drive_download", "file_token": "file_ok"});
    let dl = jpost(env, member_tok, &path, dl_b).await;
    let decoded = B64
        .decode(dl["data"]["data_base64"].as_str().unwrap())
        .unwrap();
    assert_eq!(decoded, b"drive-payload-ok");

    let up_b = json!({"action": "drive_upload", "file_name": "note.txt", "parent_type": "explorer", "parent_node": "fld1", "data_base64": B64.encode(b"hello")});
    let up = jpost(env, leader_tok, &path, up_b).await;
    assert_eq!(up["action"], "drive_upload");
    assert_eq!(up["data"]["target"], "/open-apis/drive/v1/files/upload_all");

    let bad = json!({"action": "doc_get", "document_id": "../etc"});
    assert_eq!(env.post_raw(&path, bad).await.0, 400);
    let leak = json!({"action": "doc_get", "document_id": "doc_leak"});
    let (leak_code, leak_body) = env.post_raw(&path, leak).await;
    assert_eq!(leak_code, 502);
    assert_no_secret(&leak_body);
}

async fn verify_broker(
    env: &Env,
    cid: &str,
    hits: &AtomicUsize,
    leader_tok: &str,
    member_tok: &str,
    other_tok: &str,
) {
    let rpath = format!("channels/{cid}/broker/rules");
    let bpath = format!("channels/{cid}/broker");
    assert_eq!(
        env.send_raw(authed(env, Method::GET, &rpath, other_tok))
            .await
            .0,
        403
    );
    let rules = env
        .send(authed(env, Method::GET, &rpath, member_tok), 200)
        .await;
    assert!(
        rules["hard_blocked"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "/open-apis/auth")
    );
    assert!(
        rules["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["domain"] == "calendar")
    );

    let get_req = json!({"method": "GET", "path": "/open-apis/calendar/v4/calendars"});
    let got = env
        .send(
            authed(env, Method::POST, &bpath, member_tok).json(&get_req),
            200,
        )
        .await;
    assert_eq!(got["response"]["domain"], "calendar");
    assert_eq!(got["response"]["is_write"], false);
    assert_eq!(got["response"]["receipt_id"], got["audit"]["receipt_id"]);
    assert_no_secret(&got.to_string());

    let scrubbed = env
        .post(
            &bpath,
            json!({"method": "GET", "path": "/open-apis/calendar/v4/echo_secret"}),
            200,
        )
        .await;
    assert_no_secret(&scrubbed.to_string());

    let (blk_code, _) = env
        .post_raw(
            &bpath,
            json!({"method": "GET", "path": "/open-apis/auth/v3/tenant_access_token/internal"}),
        )
        .await;
    assert_eq!(blk_code, 403);

    let no_idem = json!({"method": "POST", "path": "task/v2/tasks", "body": {"summary": "a"}});
    assert_eq!(as_post(env, member_tok, &bpath, no_idem.clone()).await, 403);
    assert_eq!(as_post(env, leader_tok, &bpath, no_idem).await, 400);

    let wrong_scope = json!({
        "method": "POST",
        "path": "task/v2/tasks",
        "body": {"summary": "a"},
        "idempotency_key": "idem-scope-1",
        "granted_scopes": ["calendar:calendar"]
    });
    assert_eq!(as_post(env, leader_tok, &bpath, wrong_scope).await, 403);

    let write_req = json!({
        "method": "POST",
        "path": "task/v2/tasks",
        "body": {"summary": "Ship P-47B"},
        "idempotency_key": "idem-p47b-1",
        "granted_scopes": ["task:task:write"]
    });
    let w1 = env
        .send(
            authed(env, Method::POST, &bpath, leader_tok).json(&write_req),
            200,
        )
        .await;
    let hits_after_first = hits.load(Ordering::SeqCst);
    let w2 = env
        .send(
            authed(env, Method::POST, &bpath, leader_tok).json(&write_req),
            200,
        )
        .await;
    assert_eq!(w1["response"]["receipt_id"], w2["response"]["receipt_id"]);
    assert_eq!(w1["audit"]["receipt_id"], w2["audit"]["receipt_id"]);
    assert_eq!(hits.load(Ordering::SeqCst), hits_after_first);

    let conflict = json!({
        "method": "POST",
        "path": "task/v2/tasks/other",
        "idempotency_key": "idem-p47b-1"
    });
    assert_eq!(as_post(env, leader_tok, &bpath, conflict).await, 400);
}

async fn rc(e: &Env, m: Method, t: &str, p: &str, b: Option<Value>) -> u16 {
    let r = authed(e, m, p, t);
    e.send_raw(match b {
        Some(v) => r.json(&v),
        None => r,
    })
    .await
    .0
}

async fn seat(e: &Env, gid: &str, name: &str, tags: &[&str]) -> String {
    let b = json!({"name": name, "tags": tags, "harness": "codex", "model": "gpt-5"});
    text(
        &e.post(&format!("groups/{gid}/agents"), b, 201).await,
        "/lease_token",
    )
}

async fn verify_channel(e: &Env, cid: &str, sid: &str, oid: &str, t: [&str; 5]) {
    let [lead, dep, mem, oth, wrk] = t;
    let mut ids = Vec::new();
    for (tok, name) in [(lead, "lead-ch"), (dep, "dep-ch")] {
        let req = authed(e, Method::POST, "channels", tok).json(&json!({"name": name}));
        let id = text(&e.send(req, 201).await, "/channel/id");
        let ch = format!("channels/{id}");
        let up = Some(json!({"app_id": name}));
        assert_eq!(rc(e, Method::PATCH, tok, &ch, up).await, 200);
        let rt = json!({"target_group_id": sid});
        assert_eq!(as_post(e, tok, &format!("{ch}/routes"), rt).await, 201);
        for (ep, want) in [("pause", 200), ("resume", 200), ("onboard", 201)] {
            assert_eq!(
                as_post(e, tok, &format!("{ch}/{ep}"), json!({})).await,
                want
            );
        }
        assert_eq!(rc(e, Method::GET, tok, "channels/ingress", None).await, 200);
        ids.push(id);
    }
    let (lid, did) = (&ids[0], &ids[1]);
    let miss = format!("channels/ingress/{}", IngressId::new());
    let filt = format!("channels/ingress?group_id={oid}");
    for (tok, path, want) in [
        (dep, miss.as_str(), 404),
        (dep, filt.as_str(), 200),
        (mem, "channels/ingress", 200),
    ] {
        assert_eq!(rc(e, Method::GET, tok, path, None).await, want);
    }
    assert_eq!(
        as_post(e, dep, &format!("channels/{did}/retire"), json!({})).await,
        403
    );
    assert_eq!(
        as_post(e, lead, &format!("channels/{lid}/retire"), json!({})).await,
        200
    );
    let dp = format!("channels/{cid}/drafts");
    let tg = json!({"type": "send_message", "receive_id_type": "chat_id", "receive_id": "oc_1"});
    let db = json!({"target": tg, "markdown": "hi"});
    let dr = e
        .send(authed(e, Method::POST, &dp, dep).json(&db), 201)
        .await;
    let pp = format!("{dp}/{}/publish", text(&dr, "/draft/id"));
    assert_eq!(as_post(e, dep, &pp, json!({})).await, 403);
    assert_eq!(as_post(e, lead, &pp, json!({})).await, 503);
    let im = json!({"idempotency_key": "k-dep", "action": {"action": "send_message", "receive_id_type": "chat_id", "receive_id": "oc_1", "msg_type": "text", "content": "{\"text\":\"hi\"}"}});
    assert_eq!(
        as_post(e, dep, &format!("channels/{cid}/deliver"), im).await,
        403
    );
    let dch = format!("channels/{did}");
    for tok in [mem, oth, wrk] {
        assert_eq!(
            as_post(e, tok, "channels", json!({"name": "no"})).await,
            403
        );
        assert_eq!(
            rc(e, Method::PATCH, tok, &dch, Some(json!({"app_id": "x"}))).await,
            403
        );
        assert_eq!(
            as_post(e, tok, &format!("{dch}/onboard"), json!({})).await,
            403
        );
    }
    for tok in [oth, wrk] {
        for (p, want) in [
            ("channels/ingress", 200),
            (filt.as_str(), 200),
            (miss.as_str(), 404),
        ] {
            assert_eq!(rc(e, Method::GET, tok, p, None).await, want);
        }
    }
}

#[tokio::test]
async fn p47b_office_and_broker_e2e_auth_redaction_and_idempotency() {
    let (base, hits, mock_task) = spawn_mock_feishu().await;
    let env = setup_office_env(&base);
    let sec = group(&env, "Desk").await;
    let (sec_id, leader_tok) = (text(&sec, "/group/id"), text(&sec, "/lease_token"));
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let member_tok = seat(&env, &sec_id, "Aide", &[]).await;
    let deputy_tok = seat(&env, &sec_id, "Dep", &["secretary:deputy"]).await;
    let other = group(&env, "Other").await;
    let (other_id, other_tok) = (text(&other, "/group/id"), text(&other, "/lease_token"));
    let worker_tok = seat(&env, &other_id, "Leaf", &[]).await;
    let cid = onboard_channel(&env).await;
    verify_office(&env, &cid, &leader_tok, &member_tok, &other_tok).await;
    verify_broker(&env, &cid, &hits, &leader_tok, &member_tok, &other_tok).await;
    let toks = [
        leader_tok.as_str(),
        &deputy_tok,
        &member_tok,
        &other_tok,
        &worker_tok,
    ];
    verify_channel(&env, &cid, &sec_id, &other_id, toks).await;
    mock_task.abort();
}
