use super::seed::{seed_retired, seed_unified};
use super::{Process, send};
use reqwest::{Certificate, Client};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    time::Duration,
};
use workshop_store::Store;

async fn walk_desc(client: &Client, base: &str, key: &str, expected: usize) {
    let mut seen = HashSet::new();
    let sep = if base.contains('?') { '&' } else { '?' };
    let first = send(client.get(format!("{base}{sep}limit=2")), 200).await;
    assert_eq!(first[key].as_array().unwrap().len(), 2, "{key}: {first}");
    assert_eq!(first["has_more"], true, "{key}");
    let mut cursor = first["next_cursor"].as_str().unwrap().to_string();
    for item in first[key].as_array().unwrap() {
        assert!(seen.insert(item["id"].as_str().unwrap().to_string()));
    }
    let second = send(
        client.get(format!("{base}{sep}limit=2&before={cursor}")),
        200,
    )
    .await;
    assert_eq!(second[key].as_array().unwrap().len(), 2, "{key}: {second}");
    assert_eq!(second["has_more"], true, "{key}");
    for item in second[key].as_array().unwrap() {
        assert!(seen.insert(item["id"].as_str().unwrap().to_string()));
    }
    let prev = second["prev_cursor"].as_str().unwrap().to_string();
    let back = send(client.get(format!("{base}{sep}limit=2&after={prev}")), 200).await;
    assert_eq!(back[key].as_array().unwrap().len(), 2, "{key}: {back}");
    assert_eq!(back[key][0]["id"], first[key][0]["id"], "{key} after");
    cursor = second["next_cursor"].as_str().unwrap().to_string();
    let third = send(
        client.get(format!("{base}{sep}limit=2&before={cursor}")),
        200,
    )
    .await;
    assert_eq!(third[key].as_array().unwrap().len(), 1, "{key}: {third}");
    assert_eq!(third["has_more"], false, "{key}");
    for item in third[key].as_array().unwrap() {
        assert!(seen.insert(item["id"].as_str().unwrap().to_string()));
    }
    assert_eq!(seen.len(), expected, "{key} total unique");
    send(client.get(format!("{base}{sep}before=not-a-uuid")), 400).await;
    send(
        client.get(format!("{base}{sep}before={cursor}&after={prev}")),
        400,
    )
    .await;
}

async fn check_compact_and_q(
    client: &Client,
    url: &str,
    key: &str,
    needle: &str,
    blob_field: &str,
    bytes_field: Option<&str>,
) {
    let sep = if url.contains('?') { '&' } else { '?' };
    let compact = send(client.get(url), 200).await;
    let raw_compact = serde_json::to_string(&compact).unwrap();
    assert!(
        raw_compact.len() < 4096,
        "{key} compact len={}",
        raw_compact.len()
    );
    let first = &compact[key][0];
    if let Some(bf) = bytes_field {
        assert!(
            first[bf].as_u64().unwrap() > 8000,
            "{key} missing {bf}: {first}"
        );
    }
    let full = send(client.get(format!("{url}{sep}full=true")), 200).await;
    let full_len = serde_json::to_string(&full).unwrap().len();
    assert!(full_len > 8000, "{key} full len={full_len}");
    if !blob_field.is_empty() {
        assert!(
            full[key][0][blob_field].as_str().unwrap_or("").len() > 8000
                || full[key][0][blob_field].is_array(),
            "{key} full missing {blob_field}"
        );
    }
    let filtered = send(client.get(format!("{url}{sep}q={needle}")), 200).await;
    let items: &Vec<Value> = filtered[key].as_array().unwrap();
    assert_eq!(items.len(), 1, "{key} q={needle}: {filtered}");
}

fn spawn_daemon(path: &std::path::Path) -> (Process, Client, String) {
    let web = path.join("web");
    fs::create_dir(&web).unwrap();
    fs::write(web.join("index.html"), "Workshop").unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_RUNTIME_MODE", "stub")
        .env_remove("WORKSHOP_WEB_DIR")
        .arg("--state-dir")
        .arg(path)
        .args(["--bind", "127.0.0.1:0", "--host", "workshop.perish"])
        .stdout(Stdio::piped());
    let mut daemon = Process(cmd.spawn().unwrap(), path.to_path_buf());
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
        .build()
        .unwrap();
    (daemon, client, format!("{origin}/api/v1"))
}

#[tokio::test]
async fn unified_cursor_pagination_and_compact_summaries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let (gid, _) = {
        let mut db = Store::open(path.join("workshop.db")).unwrap();
        seed_unified(&mut db)
    };
    let (_daemon, client, api) = spawn_daemon(path);
    let g = format!("{api}/groups/{gid}");

    for (url, key) in [
        (format!("{api}/groups"), "groups"),
        (format!("{g}/agents"), "agents"),
        (format!("{g}/tasks"), "tasks"),
        (format!("{g}/items"), "items"),
        (format!("{api}/channels"), "channels"),
        (format!("{api}/interactions"), "interactions"),
    ] {
        walk_desc(&client, &url, key, 5).await;
    }

    let m1 = send(client.get(format!("{g}/materials?limit=2")), 200).await;
    assert_eq!(m1["materials"].as_array().unwrap().len(), 2);
    assert_eq!(m1["has_more"], true);
    let m_next = m1["next_cursor"].as_str().unwrap();
    let m2 = send(
        client.get(format!("{g}/materials?limit=2&after={m_next}")),
        200,
    )
    .await;
    assert_eq!(m2["materials"].as_array().unwrap().len(), 2);
    assert_eq!(m2["has_more"], true);
    let m_prev = m2["prev_cursor"].as_str().unwrap();
    let m_back = send(
        client.get(format!("{g}/materials?limit=2&before={m_prev}")),
        200,
    )
    .await;
    assert_eq!(m_back["materials"][0]["id"], m1["materials"][0]["id"]);
    assert_eq!(m_back["has_more"], false);
    send(client.get(format!("{g}/materials?before=bad")), 400).await;

    let p1 = send(client.get(format!("{g}/posts?limit=2")), 200).await;
    assert_eq!(p1["posts"].as_array().unwrap().len(), 2);
    assert_eq!(p1["has_more"], true);
    let p_next = p1["next_cursor"].as_str().unwrap();
    let p2 = send(
        client.get(format!("{g}/posts?limit=2&before={p_next}")),
        200,
    )
    .await;
    assert_eq!(p2["posts"].as_array().unwrap().len(), 2);
    let p_prev = p2["prev_cursor"].as_str().unwrap();
    let p_back = send(client.get(format!("{g}/posts?limit=2&after={p_prev}")), 200).await;
    assert_eq!(p_back["posts"][0]["id"], p1["posts"][0]["id"]);
    send(client.get(format!("{g}/posts?before=not-a-uuid")), 400).await;

    let checks = [
        (
            format!("{api}/groups"),
            "groups",
            "needlegroup",
            "goal",
            None,
        ),
        (
            format!("{g}/agents"),
            "agents",
            "needleagent",
            "context",
            Some("context_bytes"),
        ),
        (
            format!("{g}/tasks"),
            "tasks",
            "needletask",
            "summary",
            Some("summary_bytes"),
        ),
        (
            format!("{g}/materials"),
            "materials",
            "needlemat",
            "content",
            Some("content_bytes"),
        ),
        (
            format!("{g}/items"),
            "items",
            "needleitem",
            "summary",
            Some("summary_bytes"),
        ),
        (
            format!("{api}/channels"),
            "channels",
            "needlechan",
            "last_error",
            None,
        ),
    ];
    for (url, key, needle, blob, bytes) in checks {
        check_compact_and_q(&client, &url, key, needle, blob, bytes).await;
    }

    let posts_default = send(client.get(format!("{g}/posts")), 200).await;
    assert!(
        posts_default["posts"][0]["body"].as_str().unwrap().len() > 8000,
        "posts default must preserve full body"
    );
    let posts_compact = send(client.get(format!("{g}/posts?full=false")), 200).await;
    let raw_compact = serde_json::to_string(&posts_compact).unwrap();
    assert!(
        raw_compact.len() < 4096,
        "posts compact len={}",
        raw_compact.len()
    );
    assert!(posts_compact["posts"][0]["body_bytes"].as_u64().unwrap() > 8000);
    let posts_full = send(client.get(format!("{g}/posts?full=true")), 200).await;
    assert!(posts_full["posts"][0]["body"].as_str().unwrap().len() > 8000);
    let posts_q = send(client.get(format!("{g}/posts?q=needlepost")), 200).await;
    assert_eq!(posts_q["posts"].as_array().unwrap().len(), 1);

    let ints_default = send(client.get(format!("{api}/interactions")), 200).await;
    let first_int = &ints_default["interactions"][0];
    assert_eq!(first_int["schema"]["fields"], serde_json::json!([]));
    assert!(first_int["facts"].as_array().unwrap().len() == 1);
    assert_eq!(first_int["fact_count"], 1);
    assert!(first_int["note"].as_str().unwrap().chars().count() <= 120);
    let ints_full = send(client.get(format!("{api}/interactions?full=true")), 200).await;
    assert!(ints_full["interactions"][0]["note"].as_str().unwrap().len() > 8000);
    let ints_q = send(client.get(format!("{api}/interactions?q=needleint")), 200).await;
    assert_eq!(ints_q["interactions"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn groups_keep_active_before_retired() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let retired_id = {
        let mut db = Store::open(path.join("workshop.db")).unwrap();
        seed_unified(&mut db);
        seed_retired(&mut db, "Newer-Retired").to_string()
    };
    let (_daemon, client, api) = spawn_daemon(path);
    let page1 = send(client.get(format!("{api}/groups?limit=5")), 200).await;
    let first = page1["groups"].as_array().unwrap();
    assert_eq!(first.len(), 5);
    assert_eq!(page1["has_more"], true);
    for group in first {
        assert!(group["retired_at"].is_null(), "retired leaked: {group}");
    }
    let next = page1["next_cursor"].as_str().unwrap();
    let page2 = send(
        client.get(format!("{api}/groups?limit=5&before={next}")),
        200,
    )
    .await;
    let second = page2["groups"].as_array().unwrap();
    assert_eq!(second.len(), 1);
    assert_eq!(second[0]["id"], retired_id);
    assert_eq!(page2["has_more"], false);
    let back = send(
        client.get(format!("{api}/groups?limit=5&after={retired_id}")),
        200,
    )
    .await;
    let back_items = back["groups"].as_array().unwrap();
    assert_eq!(back_items.len(), 5);
    assert_eq!(back_items[0]["id"], first[0]["id"]);
    assert_eq!(back["has_more"], false);
}
