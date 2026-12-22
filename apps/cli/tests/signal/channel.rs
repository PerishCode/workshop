use super::*;
use serde_json::json;
use std::sync::{Arc, Mutex};

const GA: &str = "11111111-1111-4111-8111-111111111111";
const GB: &str = "22222222-2222-4222-8222-222222222222";
const CHA: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const CHB: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const CHC: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
const CHD: &str = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
const CHE: &str = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
const RID: &str = "66666666-6666-4666-8666-666666666666";
const RUL: &str = "99999999-9999-4999-8999-999999999999";
const ING: &str = "77777777-7777-4777-8777-777777777777";
const INT: &str = "88888888-8888-4888-8888-888888888888";

type Log = Arc<Mutex<Vec<(String, String)>>>;

fn fixture(line: &str) -> String {
    let v = match line {
        "GET /api/v1/channels" => json!({"channels":[
            {"id":CHA,"name":"ops-feishu","kind":"feishu","mode":"ingress_only","status":"connected","delivery_policy":"disabled","retired_at":null},
            {"id":CHB,"name":"alerts","kind":"feishu","mode":"paused","status":"paused","delivery_policy":"disabled","retired_at":null},
            {"id":CHC,"name":"legacy-feishu","kind":"feishu","mode":"paused","status":"retired","delivery_policy":"disabled","retired_at":"2026-12-20T00:00:00Z"},
            {"id":CHD,"name":"dup","kind":"feishu","mode":"ingress_only","status":"connected","delivery_policy":"disabled","retired_at":null},
            {"id":CHE,"name":"dup","kind":"feishu","mode":"ingress_only","status":"connected","delivery_policy":"disabled","retired_at":null}
        ]}),
        l if l == "POST /api/v1/channels"
            || l.ends_with("/pause")
            || l.ends_with("/resume")
            || l.ends_with("/retire") =>
        {
            json!({"channel":{"id":CHA,"name":"ops-feishu"}})
        }
        l if l.ends_with("/onboard") => json!({"interaction":{"id":INT}}),
        l if l.ends_with("/office") => {
            json!({"channel_id":CHA,"action":"drive_download","data":{"data_base64":"aGVsbG8="}})
        }
        l if l.ends_with("/broker/rules") => {
            json!({"channel_id":CHA,"rules":[],"hard_blocked":["/open-apis/auth"]})
        }
        l if l.ends_with("/broker") => {
            json!({"response":{"status":200,"receipt_id":"brk_1"},"audit":{"receipt_id":"brk_1"}})
        }
        l if l.contains("/circuit") => {
            json!({"config":{"channel_id":CHA,"mode":"auto"},"status":{"state":"closed"}})
        }
        l if l.starts_with("DELETE ") && l.contains("/rules/") => {
            json!({"deleted":true,"rule_id":RUL})
        }
        l if l.contains("/rules") && l.starts_with("GET ") => json!({"rules":[]}),
        l if l.contains("/rules") => json!({"rule":{"id":RUL}}),
        l if l.starts_with("GET /api/v1/channels/ingress/") => json!({"event":{"id":ING}}),
        l if l.starts_with("GET /api/v1/channels/ingress") => json!({"events":[]}),
        l if l.starts_with("DELETE ") && l.contains("/routes/") => {
            json!({"deleted":true,"route_id":RID})
        }
        l if l.contains("/routes") && l.starts_with("GET ") => json!({"routes":[]}),
        l if l.contains("/routes") => json!({"route":{"id":RID}}),
        _ => json!({"channel":{"id":CHA},"routes":[]}),
    };
    v.to_string()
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

fn spawn_server(port: u16, server: Arc<tokio_rustls::rustls::ServerConfig>, seen: Log) {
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
}

struct Wire {
    dir: tempfile::TempDir,
    origin: String,
    log: Log,
}

impl Wire {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let paths = workshop_tls::CertPaths::new(dir.path());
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
        spawn_server(port, server, log.clone());
        Self {
            dir,
            origin: format!("https://127.0.0.1:{port}"),
            log,
        }
    }

    fn run(&self, line: &str) -> Vec<(String, String)> {
        self.run_env(&[], line)
    }

    fn run_env(&self, envs: &[(&str, &str)], line: &str) -> Vec<(String, String)> {
        let parts: Vec<&str> = line.split_whitespace().collect();
        cli::run_ok(self.dir.path(), &self.origin, envs, &parts);
        std::mem::take(&mut *self.log.lock().unwrap())
    }

    fn run_pipe(&self, line: &str) -> Vec<(String, String)> {
        let parts: Vec<&str> = line.split('|').collect();
        cli::run_ok(self.dir.path(), &self.origin, &[], &parts);
        std::mem::take(&mut *self.log.lock().unwrap())
    }

    fn fail(&self, line: &str) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        assert!(
            !cli::run_cmd(self.dir.path(), &self.origin, &[], &parts)
                .status
                .success(),
            "{line}"
        );
        self.log.lock().unwrap().clear();
    }
}

fn body(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap()
}

#[test]
fn channel_crud_onboard_and_lifecycle_wire() {
    let w = Wire::new();
    assert_eq!(
        w.run("channel list"),
        vec![("GET /api/v1/channels".into(), "".into())]
    );

    let r = w.run("channel create --name ops-feishu");
    assert_eq!(r[0].0, "POST /api/v1/channels");
    assert_eq!(
        body(&r[0].1),
        json!({"name":"ops-feishu","kind":"feishu","mode":"ingress_only","delivery_policy":"disabled"})
    );

    let r = w.run(
        "channel create --name ops-feishu --kind feishu --mode ingress_and_delivery --delivery-policy secretary_only --app-id cli_a --bot-open-id ou_bot --admin-open-id ou_admin",
    );
    assert_eq!(
        body(&r[0].1),
        json!({"name":"ops-feishu","kind":"feishu","mode":"ingress_and_delivery","delivery_policy":"secretary_only","app_id":"cli_a","bot_open_id":"ou_bot","admin_open_id":"ou_admin"})
    );

    for line in [
        format!("channel show {CHA}"),
        format!("channel show --channel {CHA}"),
    ] {
        let r = w.run(&line);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].0, format!("GET /api/v1/channels/{CHA}"));
    }
    for line in [
        "channel show ops-feishu",
        "channel show --channel ops-feishu",
    ] {
        let r = w.run(line);
        assert_eq!(r[0].0, "GET /api/v1/channels");
        assert_eq!(r[1].0, format!("GET /api/v1/channels/{CHA}"));
    }
    assert_eq!(
        w.run("channel show legacy-feishu")[1].0,
        format!("GET /api/v1/channels/{CHC}")
    );

    for bad in [
        "channel show".to_string(),
        format!("channel show {CHA} --channel {CHB}"),
        "channel show missing".to_string(),
        "channel show dup".to_string(),
    ] {
        w.fail(&bad);
    }

    let r = w.run_pipe("channel|onboard|ops-feishu|--ttl|600|--title|- Connect Feishu Bot");
    assert_eq!(r[1].0, format!("POST /api/v1/channels/{CHA}/onboard"));
    assert_eq!(
        body(&r[1].1),
        json!({"ttl_secs": 600, "title": "- Connect Feishu Bot"})
    );

    assert_eq!(
        w.run(&format!("channel onboard --channel {CHB}"))[0].0,
        format!("POST /api/v1/channels/{CHB}/onboard")
    );
    assert_eq!(
        w.run("channel pause ops-feishu")[1].0,
        format!("POST /api/v1/channels/{CHA}/pause")
    );
    assert_eq!(
        w.run(&format!("channel resume --channel {CHA}"))[0].0,
        format!("POST /api/v1/channels/{CHA}/resume")
    );
    assert_eq!(
        w.run(&format!("channel retire {CHB}"))[0].0,
        format!("POST /api/v1/channels/{CHB}/retire")
    );
}

#[test]
fn channel_route_add_list_omission_safe_update_remove_wire() {
    let w = Wire::new();
    assert_eq!(
        w.run("channel route list ops-feishu")[1].0,
        format!("GET /api/v1/channels/{CHA}/routes")
    );

    let r = w.run(&format!("channel route add {CHA} --group {GA}"));
    assert_eq!(r[0].0, format!("POST /api/v1/channels/{CHA}/routes"));
    assert_eq!(body(&r[0].1), json!({"target_group_id": GA}));

    let r = w.run(&format!(
        "channel route add --channel ops-feishu --group {GA} --chat-filter group --chat-id oc_1 --chat-id oc_2 --sender-id ou_1 --require-mention --feed-mode post_only --ack-onit --allow-wake --disabled"
    ));
    assert_eq!(
        body(&r[1].1),
        json!({"target_group_id":GA,"chat_filter":"group","chat_ids":["oc_1","oc_2"],"sender_ids":["ou_1"],"require_mention":true,"feed_mode":"post_only","ack_onit":true,"allow_wake":true,"enabled":false})
    );

    let r = w.run_env(
        &[("WORKSHOP_GROUP_ID", GA)],
        &format!("channel route update {CHA} --route {RID} --enabled false"),
    );
    assert_eq!(r[0].0, format!("PATCH /api/v1/channels/{CHA}/routes/{RID}"));
    assert_eq!(body(&r[0].1), json!({"enabled": false}));

    let r = w.run(&format!(
        "channel route update ops-feishu --route {RID} --clear-chat-ids --clear-sender-ids"
    ));
    assert_eq!(body(&r[1].1), json!({"chat_ids": [], "sender_ids": []}));

    let r = w.run(&format!(
        "channel route update --channel {CHA} --route {RID} --group {GB} --chat-filter p2p --chat-id oc_9 --sender-id ou_9 --require-mention true --feed-mode post_and_wake --ack-onit false --allow-wake true --enabled true"
    ));
    assert_eq!(
        body(&r[0].1),
        json!({"target_group_id":GB,"chat_filter":"p2p","chat_ids":["oc_9"],"sender_ids":["ou_9"],"require_mention":true,"feed_mode":"post_and_wake","ack_onit":false,"allow_wake":true,"enabled":true})
    );

    w.fail(&format!(
        "channel route update {CHA} --route {RID} --chat-id oc_1 --clear-chat-ids"
    ));
    w.fail(&format!(
        "channel route update {CHA} --route {RID} --sender-id ou_1 --clear-sender-ids"
    ));
    assert_eq!(
        w.run(&format!("channel route remove ops-feishu --route {RID}"))[1].0,
        format!("DELETE /api/v1/channels/{CHA}/routes/{RID}")
    );
}

#[test]
fn channel_ingress_list_and_show_wire() {
    let w = Wire::new();
    assert_eq!(
        w.run_env(&[("WORKSHOP_GROUP_ID", GA)], "channel ingress list")[0].0,
        "GET /api/v1/channels/ingress"
    );
    assert_eq!(
        w.run(&format!(
            "channel ingress list --channel ops-feishu --group {GA} --limit 25"
        ))[1]
            .0,
        format!("GET /api/v1/channels/ingress?channel_id={CHA}&group_id={GA}&limit=25")
    );
    assert_eq!(
        w.run(&format!("channel ingress list --channel {CHB}"))[0].0,
        format!("GET /api/v1/channels/ingress?channel_id={CHB}")
    );
    assert_eq!(
        w.run(&format!("channel ingress list --group {GB} --limit 10"))[0].0,
        format!("GET /api/v1/channels/ingress?group_id={GB}&limit=10")
    );
    for line in [
        format!("channel ingress show {ING}"),
        format!("channel ingress show --ingress {ING}"),
    ] {
        assert_eq!(
            w.run(&line)[0].0,
            format!("GET /api/v1/channels/ingress/{ING}")
        );
    }
    w.fail("channel ingress show");
    w.fail(&format!("channel ingress show {ING} --ingress {ING}"));
}

#[test]
fn channel_circuit_and_rule_wire() {
    let w = Wire::new();
    let r = w.run("channel circuit show ops-feishu");
    assert_eq!(r[1].0, format!("GET /api/v1/channels/{CHA}/circuit"));

    for (cmd, expected) in [
        (format!("channel circuit open {CHA}"), "open"),
        (format!("channel circuit auto {CHA}"), "auto"),
        (format!("channel circuit close {CHA}"), "closed"),
    ] {
        let r = w.run(&cmd);
        assert_eq!(r[0].0, format!("PATCH /api/v1/channels/{CHA}/circuit"));
        assert_eq!(body(&r[0].1), json!({"mode": expected}));
    }

    let r = w.run_pipe(&format!("channel|circuit|set|{CHA}|--mode|close|--per-sender-limit|3|--per-chat-limit|8|--per-channel-limit|20|--global-limit|50|--cooldown|120|--quota-floor|25|--degrade-reply|Busy now|--quarantine-reply|Pending allowlist|--reply-cooldown|60"));
    assert_eq!(
        body(&r[0].1),
        json!({"mode":"closed","per_sender_limit":3,"per_chat_limit":8,"per_channel_limit":20,"global_limit":50,"cooldown_secs":120,"quota_floor_pct":25.0,"degrade_reply":"Busy now","quarantine_reply":"Pending allowlist","reply_cooldown_secs":60})
    );

    let r = w.run(&format!(
        "channel circuit set {CHA} --clear-degrade-reply --clear-quarantine-reply"
    ));
    assert_eq!(
        body(&r[0].1),
        json!({"clear_degrade_reply": true, "clear_quarantine_reply": true})
    );
    w.fail(&format!(
        "channel circuit set {CHA} --degrade-reply hi --clear-degrade-reply"
    ));

    assert_eq!(
        w.run("channel rule list ops-feishu")[1].0,
        format!("GET /api/v1/channels/{CHA}/rules")
    );
    let r = w.run_pipe("channel|rule|add|ops-feishu|--action|static_reply|--priority|10|--prefix|/help|--reply-text|Available commands|--cooldown|30|--chat-type|group");
    assert_eq!(r[1].0, format!("POST /api/v1/channels/{CHA}/rules"));
    assert_eq!(
        body(&r[1].1),
        json!({"action":{"type":"static_reply","text":"Available commands"},"priority":10,"chat_type":"group","prefix":"/help","cooldown_secs":30})
    );

    let r = w.run(&format!(
        "channel rule add {CHA} --action drop_silent --keyword spam --disabled"
    ));
    assert_eq!(
        body(&r[0].1),
        json!({"action":{"type":"drop_silent"},"enabled":false,"keyword":"spam"})
    );

    let r = w.run(&format!("channel rule update ops-feishu --rule {RUL} --priority 5 --clear-keyword --enabled true --action pass_to_breaker"));
    assert_eq!(r[1].0, format!("PATCH /api/v1/channels/{CHA}/rules/{RUL}"));
    assert_eq!(
        body(&r[1].1),
        json!({"priority":5,"enabled":true,"clear_keyword":true,"action":{"type":"pass_to_breaker"}})
    );
    assert_eq!(
        w.run(&format!("channel rule remove ops-feishu --rule {RUL}"))[1].0,
        format!("DELETE /api/v1/channels/{CHA}/rules/{RUL}")
    );
}

#[test]
fn channel_office_and_broker_wire() {
    let w = Wire::new();
    let r = w.run(&format!(
        "channel office doc-get --channel {CHA} --document-id dox1"
    ));
    assert_eq!(r[0].0, format!("POST /api/v1/channels/{CHA}/office"));
    assert_eq!(
        body(&r[0].1),
        json!({"action":"doc_get","document_id":"dox1"})
    );

    let r = w.run(r#"channel office doc-append --channel ops-feishu --document-id dox1 --block-id blk1 --children-json [{"block_type":2}]"#);
    assert_eq!(r[1].0, format!("POST /api/v1/channels/{CHA}/office"));
    assert_eq!(body(&r[1].1)["action"], "doc_append_blocks");

    let r = w.run(&format!(
        "channel office wiki-create --channel {CHA} --space-id sp1 --title Spec"
    ));
    assert_eq!(
        body(&r[0].1),
        json!({"action":"wiki_create_node","space_id":"sp1","obj_type":"docx","node_type":"origin","parent_node_token":null,"title":"Spec"})
    );

    let up = w.dir.path().join("note.txt");
    std::fs::write(&up, b"abc").unwrap();
    let r = w.run(&format!(
        "channel office drive-upload --channel {CHA} --file {} --parent-node fld1 --media",
        up.display()
    ));
    assert_eq!(
        body(&r[0].1),
        json!({"action":"drive_upload","file_name":"note.txt","parent_type":"docx_image","parent_node":"fld1","data_base64":"YWJj"})
    );

    let out = w.dir.path().join("dl.bin");
    let r = w.run(&format!(
        "channel office drive-download --channel {CHA} --file-token ft1 --out {}",
        out.display()
    ));
    assert_eq!(
        body(&r[0].1),
        json!({"action":"drive_download","file_token":"ft1"})
    );
    assert_eq!(std::fs::read(&out).unwrap(), b"hello");

    let r = w.run(&format!(
        r#"channel office raw --channel {CHA} --payload {{"action":"wiki_list_spaces"}}"#
    ));
    assert_eq!(body(&r[0].1), json!({"action":"wiki_list_spaces"}));

    let r = w.run(&format!("channel broker rules --channel {CHA}"));
    assert_eq!(r[0].0, format!("GET /api/v1/channels/{CHA}/broker/rules"));

    let r = w.run(&format!(r#"channel broker call --channel {CHA} --method POST --path task/v2/tasks --query page_size=10 --body {{"summary":"ok"}} --idempotency-key k1 --scope task:task:write"#));
    assert_eq!(r[0].0, format!("POST /api/v1/channels/{CHA}/broker"));
    assert_eq!(
        body(&r[0].1),
        json!({"method":"POST","path":"task/v2/tasks","query":[["page_size","10"]],"body":{"summary":"ok"},"idempotency_key":"k1","granted_scopes":["task:task:write"]})
    );
}
