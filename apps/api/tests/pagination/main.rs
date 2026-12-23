use reqwest::{Certificate, Client, RequestBuilder};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};
use time::OffsetDateTime;
use workshop_core::*;
use workshop_store::Store;

mod seed;
mod unified;

pub(crate) fn stop_runtime_host(state: &std::path::Path) {
    let Ok(raw) = fs::read_to_string(state.join("runtime.pid")) else {
        return;
    };
    let Ok(pid) = raw.trim().parse::<u32>() else {
        return;
    };
    if pid <= 1 {
        return;
    }
    let arg = pid.to_string();
    let Ok(out) = Command::new("ps")
        .args(["-p", &arg, "-o", "args="])
        .output()
    else {
        return;
    };
    if String::from_utf8_lossy(&out.stdout).contains("--runtime-host") {
        let _ = Command::new("kill").args(["-TERM", &arg]).status();
    }
}

pub(crate) struct Process(pub(crate) Child, pub(crate) PathBuf);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        stop_runtime_host(&self.1);
    }
}

pub(crate) async fn send(req: RequestBuilder, status: u16) -> Value {
    let reply = req.send().await.unwrap();
    let code = reply.status().as_u16();
    let data = reply.text().await.unwrap();
    assert_eq!(code, status, "{data}");
    serde_json::from_str(&data).unwrap()
}

fn seed(db: &mut Store) -> (GroupId, AgentId, AgentId, TurnId) {
    let now = OffsetDateTime::now_utc();
    let gid = GroupId::new();
    let a1 = AgentId::new();
    let a2 = AgentId::new();
    let g = Group {
        id: gid,
        title: "Scale".into(),
        parent_group_id: None,
        goal: Some("g".repeat(5000)),
        scope: Some("s".repeat(5000)),
        bylaws_rev: 0,
        labels: Vec::new(),
        leader_agent_id: Some(a1),
        status: GroupStatus::Active,
        sort_order: None,
        hint_muted: false,
        hint_snoozed_until: None,
        hint_until_human: false,
        hint_interval_mins: None,
        hint_consecutive: 0,
        last_hint_at: None,
        retired_at: None,
        retire_reason: None,
        created_at: now,
        updated_at: now,
    };
    db.create_group(&g).unwrap();
    for (id, name, tag) in [(a1, "Leader", SYSTEM_LEADER), (a2, "Worker", SYSTEM_WORKER)] {
        db.create_agent(&Agent {
            id,
            group_id: gid,
            template_id: None,
            provider_id: None,
            name: name.into(),
            tags: vec![tag.into()],
            harness: HarnessKind::Codex,
            tier: Tier::Standard,
            model: "gpt-6.3-astra".into(),
            effort: Effort::Medium,
            context: None,
            cwd: None,
            repo_root: None,
            base_branch: None,
            worktree_path: None,
            branch: None,
            active_lease: None,
            turn_state: TurnState::Completed,
            created_at: now,
            retired_at: None,
            retire_reason: None,
        })
        .unwrap();
    }
    let l1 = db
        .issue_lease(Lease {
            id: LeaseId::new(),
            agent_id: a1,
            group_id: gid,
            generation: 1,
            harness: HarnessKind::Codex,
            model: "gpt-6.3-astra".into(),
            token_hash: "h1".into(),
            thread_ref: None,
            charter_rev: 0,
            bylaws_rev: 0,
            active: false,
            started_at: now,
            ended_at: Some(now),
        })
        .unwrap();
    let l2 = db
        .issue_lease(Lease {
            id: LeaseId::new(),
            agent_id: a2,
            group_id: gid,
            generation: 1,
            harness: HarnessKind::Codex,
            model: "gpt-6.3-astra".into(),
            token_hash: "h2".into(),
            thread_ref: None,
            charter_rev: 0,
            bylaws_rev: 0,
            active: false,
            started_at: now,
            ended_at: Some(now),
        })
        .unwrap();
    let mut sample_turn_id = TurnId::new();
    for i in 0..220 {
        let (aid, lid) = if i % 2 == 0 { (a1, l1.id) } else { (a2, l2.id) };
        let tid = TurnId::new();
        if i == 0 {
            sample_turn_id = tid;
        }
        db.create_turn(&Turn {
            id: tid,
            group_id: gid,
            agent_id: aid,
            lease_id: lid,
            template_id: None,
            harness: HarnessKind::Codex,
            model: "gpt-6.3-astra".into(),
            state: TurnState::Completed,
            origin: TurnOrigin::Human,
            source_label: None,
            source_ref: None,
            trigger_task_id: None,
            prompt: format!("p-{i}"),
            steers: vec![],
            output: format!("o-{i}-{}", "x".repeat(512)),
            tools: vec![],
            tool_outputs: vec![],
            tool_count: 0,
            stdout_bytes: 0,
            usage: TokenUsage::default(),
            started_at: now,
            ended_at: Some(now),
            ops_summary: None,
            error: None,
        })
        .unwrap();
    }
    for i in 1..=60 {
        db.append_post(Post {
            id: PostId::new(),
            seq: 0,
            group_id: gid,
            author_agent_id: Some(a1),
            author_label: "Leader".into(),
            origin: PostOrigin::Agent,
            system_event: None,
            body: format!("post-{i}"),
            mentions: vec![],
            woke_agent_ids: vec![],
            material_ids: vec![],
            created_at: now,
        })
        .unwrap();
    }
    (gid, a1, a2, sample_turn_id)
}

#[tokio::test]
async fn group_show_slim_and_bidirectional_cursors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let web = path.join("web");
    fs::create_dir(&web).unwrap();
    fs::write(web.join("index.html"), "Workshop").unwrap();
    let (gid, a1, a2, sample_turn_id) = {
        let mut db = Store::open(path.join("workshop.db")).unwrap();
        seed(&mut db)
    };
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
    let root = format!("{origin}/api/v1/groups/{gid}");

    let compact = send(client.get(format!("{root}?full=false")), 200).await;
    let compact_len = serde_json::to_vec(&compact).unwrap().len();
    assert!(
        compact_len < 4096,
        "compact group response is {compact_len} bytes"
    );
    assert_eq!(compact["counts"]["agents_active"], 2);
    assert_eq!(compact["counts"]["tasks_open"], 0);
    assert_eq!(compact["counts"]["materials_total"], 0);
    assert_eq!(compact["counts"]["posts_total"], 60);
    assert!(compact["group"]["bylaws_bytes"].as_u64().unwrap() >= 5000);
    assert!(compact["group"]["scope_bytes"].as_u64().unwrap() >= 5000);
    let brief = send(client.get(format!("{root}?brief=true")), 200).await;
    assert_eq!(brief["counts"]["posts_total"], 60);
    let bounded = send(client.get(&root), 200).await;
    assert_eq!(bounded["turns"].as_array().unwrap().len(), 20);
    assert_eq!(bounded["posts"].as_array().unwrap().len(), 50);
    assert_eq!(bounded["turns_has_older"], true);
    assert_eq!(bounded["posts_has_older"], true);

    let slim = send(
        client.get(format!("{root}?turns_limit=0&posts_limit=0")),
        200,
    )
    .await;
    assert_eq!(slim["turns"].as_array().unwrap().len(), 0);
    assert_eq!(slim["posts"].as_array().unwrap().len(), 0);
    assert_eq!(slim["turns_has_older"], true);
    assert_eq!(slim["posts_has_older"], true);

    let single = send(client.get(format!("{root}/turns/{sample_turn_id}")), 200).await;
    assert_eq!(single["turn"]["prompt"], "p-0");

    let mut seen_turns = HashSet::new();
    let page1 = send(
        client.get(format!("{root}/turns?agent_id={a1}&limit=40")),
        200,
    )
    .await;
    assert_eq!(page1["turns"].as_array().unwrap().len(), 40);
    assert_eq!(page1["has_older"], true);
    assert_eq!(page1["has_newer"], false);
    for t in page1["turns"].as_array().unwrap() {
        assert_eq!(t["agent_id"], a1.to_string());
        assert!(seen_turns.insert(t["id"].as_str().unwrap().to_string()));
    }
    let c1 = page1["oldest_cursor"].as_i64().unwrap();
    let page2 = send(
        client.get(format!("{root}/turns?agent_id={a1}&before={c1}&limit=40")),
        200,
    )
    .await;
    assert_eq!(page2["turns"].as_array().unwrap().len(), 40);
    assert_eq!(page2["has_older"], true);
    assert_eq!(page2["has_newer"], true);
    for t in page2["turns"].as_array().unwrap() {
        assert!(seen_turns.insert(t["id"].as_str().unwrap().to_string()));
    }
    let c2 = page2["oldest_cursor"].as_i64().unwrap();
    let page3 = send(
        client.get(format!("{root}/turns?agent_id={a1}&before={c2}&limit=40")),
        200,
    )
    .await;
    assert_eq!(page3["turns"].as_array().unwrap().len(), 30);
    assert_eq!(page3["has_older"], false);
    assert_eq!(page3["has_newer"], true);
    for t in page3["turns"].as_array().unwrap() {
        assert!(seen_turns.insert(t["id"].as_str().unwrap().to_string()));
    }
    assert_eq!(seen_turns.len(), 110);

    let after_cursor = page3["newest_cursor"].as_i64().unwrap();
    let forward = send(
        client.get(format!(
            "{root}/turns?agent_id={a1}&after={after_cursor}&limit=40"
        )),
        200,
    )
    .await;
    assert_eq!(forward["turns"].as_array().unwrap().len(), 40);
    assert_eq!(forward["has_older"], true);
    assert_eq!(forward["has_newer"], true);
    assert_eq!(
        forward["turns"].as_array().unwrap()[0]["id"],
        page2["turns"].as_array().unwrap()[0]["id"]
    );

    let a2_page = send(client.get(format!("{root}/turns?agent_id={a2}")), 200).await;
    assert_eq!(a2_page["turns"].as_array().unwrap().len(), 30);

    let p1 = send(client.get(format!("{root}/posts?limit=25")), 200).await;
    assert_eq!(p1["posts"].as_array().unwrap().len(), 25);
    assert_eq!(p1["posts"][0]["seq"], 36);
    assert_eq!(p1["posts"][24]["seq"], 60);
    assert_eq!(p1["has_older"], true);
    assert_eq!(p1["has_newer"], false);

    let p2 = send(client.get(format!("{root}/posts?before=36&limit=25")), 200).await;
    assert_eq!(p2["posts"].as_array().unwrap().len(), 25);
    assert_eq!(p2["posts"][0]["seq"], 11);
    assert_eq!(p2["posts"][24]["seq"], 35);
    assert_eq!(p2["has_older"], true);
    assert_eq!(p2["has_newer"], true);

    let p_fwd = send(client.get(format!("{root}/posts?after=35&limit=25")), 200).await;
    assert_eq!(p_fwd["posts"].as_array().unwrap().len(), 25);
    assert_eq!(p_fwd["posts"][0]["seq"], 36);
    assert_eq!(p_fwd["has_older"], true);
    assert_eq!(p_fwd["has_newer"], false);

    let compat = send(client.get(format!("{root}/posts?since_seq=55")), 200).await;
    assert_eq!(compat["posts"].as_array().unwrap().len(), 5);

    send(client.get(format!("{root}/turns?before=10&after=5")), 400).await;
    send(client.get(format!("{root}/posts?before=10&after=5")), 400).await;
}

async fn poll_hint(c: &Client, api: &str, gid: &str, target: u64) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let d = send(c.get(format!("{api}/groups/{gid}")), 200).await;
        if d["group"]["hint_consecutive"].as_u64() == Some(target) {
            return d;
        }
        assert!(tokio::time::Instant::now() < deadline, "hint timeout: {d}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

const MOCK_CODEX: &str = r#"#!/usr/bin/env python3
import json, sys
def read():
    line = sys.stdin.readline()
    if not line: sys.exit(0)
    return json.loads(line)
def send(**data):
    print(json.dumps(dict(jsonrpc="2.0", **data)), flush=True)
send(id=read()["id"], result={})
read()
send(id=read()["id"], result=dict(thread=dict(id="codex-thread-h")))
while True:
    req = read()
    if req.get("method") != "turn/start":
        continue
    send(id=req["id"], result=dict(turn=dict(id="t1")))
    send(method="turn/started", params=dict(turn=dict(id="t1")))
    send(method="turn/completed", params=dict(turn=dict(id="t1", status="completed")))
"#;

#[tokio::test]
async fn idle_hint_detector_fires_caps_silences_and_resets_on_human() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let state = root.join("state");
    fs::create_dir_all(&state).unwrap();
    let mock = root.join("codex");
    fs::write(&mock, MOCK_CODEX).unwrap();
    fs::set_permissions(&mock, fs::Permissions::from_mode(0o700)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let mut child = Command::new(env!("CARGO_BIN_EXE_workshopd"))
        .env("WORKSHOP_CODEX_BIN", &mock)
        .env("WORKSHOP_HINT_TICK_MS", "40")
        .env("WORKSHOP_HINT_INTERVAL_MS", "180")
        .env_remove("WORKSHOP_WEB_DIR")
        .arg("--state-dir")
        .arg(&state)
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::piped())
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
    let _daemon = Process(child, state.clone());
    let api = format!("{}/api/v1", origin.trim());
    let cert = Certificate::from_pem(&fs::read(state.join("ca.pem")).unwrap()).unwrap();
    let c = Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .add_root_certificate(cert)
        .build()
        .unwrap();

    let cfg = json!({"max_consecutive": 2, "condition": "open_work", "interval_mins": 45});
    let saved = send(c.patch(format!("{api}/settings/hint")).json(&cfg), 200).await;
    assert_eq!(saved["hint"]["interval_mins"], 30);
    let snap = send(
        c.patch(format!("{api}/settings/hint"))
            .json(&json!({"interval_mins": 50})),
        200,
    )
    .await;
    assert_eq!(snap["hint"]["interval_mins"], 60);
    send(
        c.patch(format!("{api}/settings/hint"))
            .json(&json!({"interval_mins": 30})),
        200,
    )
    .await;
    let g = send(
        c.post(format!("{api}/groups"))
            .json(&json!({"title": "Idle", "harness": "codex", "model": "mock"})),
        201,
    )
    .await;
    let gid = g["group"]["id"].as_str().unwrap();
    let aid = g["group"]["leader_agent_id"].as_str().unwrap();

    tokio::time::sleep(Duration::from_millis(280)).await;
    let no_work = send(c.get(format!("{api}/groups/{gid}")), 200).await;
    assert_eq!(no_work["group"]["hint_consecutive"], 0);

    let it = json!({"title": "Open Item", "lane": "ready"});
    send(c.post(format!("{api}/groups/{gid}/items")).json(&it), 201).await;
    poll_hint(&c, &api, gid, 2).await;
    tokio::time::sleep(Duration::from_millis(280)).await;
    let capped = send(c.get(format!("{api}/groups/{gid}")), 200).await;
    assert_eq!(capped["group"]["hint_consecutive"], 2);
    let hints: Vec<_> = capped["turns"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["source_label"] == "idle_hint")
        .collect();
    assert_eq!(hints.len(), 2);
    let prompt = hints[0]["prompt"].as_str().unwrap();
    assert!(prompt.contains("[cadence: 30m; adjust with `workshop group hint cadence <15m|30m|1h|2h|6h|24h|off|until-human>`]"));

    let post = json!({"body": "Human check-in"});
    send(c.post(format!("{api}/groups/{gid}/posts")).json(&post), 201).await;
    let after_post = send(c.get(format!("{api}/groups/{gid}")), 200).await;
    assert_eq!(after_post["group"]["hint_consecutive"], 0);

    let gp = format!("{api}/groups/{gid}/hint");
    let muted = send(c.post(&gp).json(&json!({"action": "mute"})), 200).await;
    assert_eq!(muted["group"]["hint_muted"], true);
    tokio::time::sleep(Duration::from_millis(280)).await;
    assert_eq!(
        send(c.get(format!("{api}/groups/{gid}")), 200).await["group"]["hint_consecutive"],
        0
    );

    let snz = json!({"action": "snooze", "until_human": true});
    send(c.post(&gp).json(&snz), 200).await;
    tokio::time::sleep(Duration::from_millis(280)).await;
    let snoozed = send(c.get(format!("{api}/groups/{gid}")), 200).await;
    assert_eq!(snoozed["group"]["hint_until_human"], true);
    assert_eq!(snoozed["group"]["hint_consecutive"], 0);

    let pr = format!("{api}/groups/{gid}/agents/{aid}/prompt");
    send(c.post(&pr).json(&json!({"text": "Wake up"})), 200).await;
    let after_prompt = send(c.get(format!("{api}/groups/{gid}")), 200).await;
    assert_eq!(after_prompt["group"]["hint_until_human"], false);
    assert_eq!(after_prompt["group"]["hint_consecutive"], 0);
}
