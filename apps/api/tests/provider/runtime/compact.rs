use super::*;

const AGY_MOCK: &str = r#"#!/usr/bin/env python3
import json, os, pathlib, sys
if sys.argv[1:2] == ["usage"]:
    sys.exit(0)
root = pathlib.Path(os.environ["MOCK_ROOT"])
name = os.environ.get("WORKSHOP_AGENT_NAME", "")
with open(root / "agy_spawns.jsonl", "a") as fh:
    fh.write(json.dumps({
        "name": name,
        "compact": os.environ.get("AGY_CLI_AUTO_COMPACT_OVERRIDE"),
    }) + "\n")
for line in sys.stdin:
    if not line.strip():
        continue
    msg = json.loads(line)
    method = msg.get("method")
    if method == "initialize":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"protocolVersion": 1}}), flush=True)
    elif method == "session/new":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"sessionId": "agy-" + name}}), flush=True)
    elif method == "session/set_model":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {}}), flush=True)
    elif method == "session/prompt":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": {"stopReason": "end_turn"}}), flush=True)
"#;

const CODEX_MOCK: &str = r#"#!/usr/bin/env python3
import json, os, pathlib, re, sys, time
root = pathlib.Path(os.environ["MOCK_ROOT"])
name = os.environ.get("WORKSHOP_AGENT_NAME", "")
turn_no = 0
def send(**data):
    print(json.dumps(dict(jsonrpc="2.0", **data)), flush=True)
def log_prompt(text):
    with open(root / "codex_prompts.jsonl", "a") as fh:
        fh.write(json.dumps({"name": name, "text": text}) + "\n")
for line in sys.stdin:
    if not line.strip():
        continue
    msg = json.loads(line)
    method = msg.get("method")
    if method == "initialize":
        send(id=msg["id"], result={})
    elif method == "thread/start":
        send(id=msg["id"], result={"thread": {"id": "thr-" + name}})
    elif method == "turn/start":
        turn_no += 1
        tid = f"t-{name}-{turn_no}"
        thread = msg["params"]["threadId"]
        text = msg["params"]["input"][0]["text"]
        log_prompt(text)
        send(id=msg["id"], result={})
        send(method="turn/started", params={"threadId": thread, "turn": {"id": tid}})
        delay = re.search(r"DELAY_MS:(\d+)", text)
        if delay:
            time.sleep(int(delay.group(1)) / 1000.0)
        match = re.search(r"CTX:(\d+)", text)
        if match:
            ctx = int(match.group(1))
        elif text.lstrip().startswith("/compact"):
            ctx = 30000
        else:
            ctx = 120000
        send(method="thread/tokenUsage/updated", params={
            "threadId": thread,
            "turnId": tid,
            "tokenUsage": {"last": {"totalTokens": ctx}, "modelContextWindow": 200000},
        })
        send(method="turn/completed", params={"threadId": thread, "turn": {"id": tid, "status": "completed"}})
"#;

fn start_daemon(profile_body: Option<&str>) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let state = root.join("state");
    let web = root.join("web");
    let bin = root.join("bin");
    for path in [&state, &web, &bin] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(web.join("index.html"), "<html>v1</html>").unwrap();
    let codex = bin.join("codex");
    fs::write(&codex, CODEX_MOCK).unwrap();
    fs::set_permissions(&codex, fs::Permissions::from_mode(0o700)).unwrap();
    let agy = bin.join("agy");
    fs::write(&agy, AGY_MOCK).unwrap();
    fs::set_permissions(&agy, fs::Permissions::from_mode(0o700)).unwrap();
    let pi = bin.join("pi");
    fs::write(&pi, crate::runtime::pi::SCRIPT).unwrap();
    fs::set_permissions(&pi, fs::Permissions::from_mode(0o700)).unwrap();
    let profile = root.join("profile");
    fs::write(&profile, profile_body.unwrap_or("")).unwrap();
    let port = free_port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_CODEX_BIN", &codex)
        .env("WORKSHOP_AGY_BIN", &agy)
        .env("WORKSHOP_PI_BIN", &pi)
        .env("WORKSHOP_PROFILE", &profile)
        .env("WORKSHOP_WAKE_COALESCE_MS", "0")
        .env_remove("WORKSHOP_WEB_DIR")
        .env_remove("WORKSHOP_AGENT_NAME")
        .env("MOCK_ROOT", &root)
        .arg("--state-dir")
        .arg(&state)
        .arg("--web-dir")
        .arg(&web)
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

async fn wait_turns(env: &Env, gid: &str, aid: &str, expected: usize) -> Vec<Value> {
    let url = format!("{}/groups/{gid}/turns?agent_id={aid}&limit=20", env.api);
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let body = env.send(env.client.get(&url), 200).await;
            let items = body["turns"].as_array().cloned().unwrap_or_default();
            let done = items.iter().all(|t| t["ended_at"].is_string());
            if items.len() >= expected && done {
                return items;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn agy_three_tier_default_compact_with_profile_override() {
    let env = start_daemon(None);
    let created = env
        .post(
            "groups",
            json!({
                "title": "AgyCompact",
                "harness": "antigravity",
                "model": "gemini-4-neon-high",
                "leader_name": "Chief"
            }),
            201,
        )
        .await;
    let gid = created["group"]["id"].as_str().unwrap();
    let chief_id = created["leader"]["id"].as_str().unwrap();
    env.patch("settings/secretary", json!({"group_id": gid}), 200)
        .await;
    wait_spawns(&env.root.join("agy_spawns.jsonl"), 1).await;
    env.post(
        &format!("groups/{gid}/agents/{chief_id}/rebind"),
        json!({}),
        200,
    )
    .await;
    env.post(
        &format!("groups/{gid}/agents"),
        json!({
            "name": "Dep",
            "harness": "antigravity",
            "model": "gemini-4-neon-high",
            "tags": ["secretary:deputy"]
        }),
        201,
    )
    .await;
    env.post(
        &format!("groups/{gid}/agents"),
        json!({
            "name": "Env",
            "harness": "antigravity",
            "model": "gemini-4-neon-high",
            "tags": ["secretary:envoy"]
        }),
        201,
    )
    .await;
    env.post(
        &format!("groups/{gid}/agents"),
        json!({
            "name": "Leaf",
            "harness": "antigravity",
            "model": "gemini-helium-medium"
        }),
        201,
    )
    .await;
    env.post(
        "groups",
        json!({
            "title": "AgyNormal",
            "harness": "antigravity",
            "model": "gemini-4-neon-high",
            "leader_name": "Lead"
        }),
        201,
    )
    .await;
    let spawns = wait_spawns(&env.root.join("agy_spawns.jsonl"), 6).await;
    let last_for = |name: &str| {
        spawns
            .iter()
            .rev()
            .find(|s| s["name"].as_str() == Some(name))
            .and_then(|s| s["compact"].as_str())
    };
    assert_eq!(last_for("Chief"), Some("320K"));
    assert_eq!(last_for("Lead"), Some("240K"));
    assert_eq!(last_for("Dep"), Some("240K"));
    assert_eq!(last_for("Env"), Some("240K"));
    assert_eq!(last_for("Leaf"), Some("180K"));

    let overridden = start_daemon(Some("export AGY_CLI_AUTO_COMPACT_OVERRIDE=360K\n"));
    overridden
        .post(
            "groups",
            json!({
                "title": "AgyOverride",
                "harness": "antigravity",
                "model": "gemini-4-neon-high",
                "leader_name": "Chief"
            }),
            201,
        )
        .await;
    let items = wait_spawns(&overridden.root.join("agy_spawns.jsonl"), 1).await;
    assert_eq!(items[0]["compact"].as_str(), Some("360K"), "{items:?}");
}

async fn wait_started(env: &Env, gid: &str, aid: &str) {
    let url = format!("{}/groups/{gid}/turns?agent_id={aid}&limit=5", env.api);
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let body = env.send(env.client.get(&url), 200).await;
            let items = body["turns"].as_array().cloned().unwrap_or_default();
            if items.iter().any(|t| t["state"] == "started") {
                return;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn wave_idle_soft_compact_fires_with_peer_open_task_and_respects_gates() {
    let env = start_daemon(None);
    let idle = env
        .post(
            "groups",
            json!({
                "title": "WaveIdle",
                "harness": "codex",
                "model": "gpt-6.3-astra",
                "leader_name": "IdleLead"
            }),
            201,
        )
        .await;
    let ig = idle["group"]["id"].as_str().unwrap();
    let il = idle["leader"]["id"].as_str().unwrap();
    let peer = env
        .post(
            &format!("groups/{ig}/agents"),
            json!({"name": "Peer", "harness": "codex", "model": "gpt-6.2-sol"}),
            201,
        )
        .await;
    let pid = peer["agent"]["id"].as_str().unwrap();
    env.post(
        &format!("groups/{ig}/tasks"),
        json!({"kind": "implement", "title": "peer task", "summary": "running", "assignee_agent_id": pid}),
        201,
    )
    .await;
    env.post(
        &format!("groups/{ig}/agents/{il}/prompt"),
        json!({"text": "finish wave CTX:220000"}),
        200,
    )
    .await;
    let turns = wait_turns(&env, ig, il, 2).await;
    assert_eq!(turns.len(), 2);
    let compact = turns.last().unwrap();
    assert_eq!(compact["source_label"], "auto_compact");
    assert_eq!(compact["source_ref"], "soft_wave_idle");
    assert!(compact["prompt"].as_str().unwrap().starts_with("/compact "));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(wait_turns(&env, ig, il, 2).await.len(), 2);
    let telemetry = env
        .send(
            env.client.get(format!(
                "{}/telemetry/summary?window=24h&group_id={ig}",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(telemetry["actions"]["auto_compact"], 1);
    assert!(
        telemetry["top_controls"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["action"] == "auto_compact" && c["label"] == "soft_wave_idle")
    );

    let low = env
        .post(
            "groups",
            json!({"title": "WaveLow", "harness": "codex", "model": "gpt-6.3-astra", "leader_name": "LowLead"}),
            201,
        )
        .await;
    let lg = low["group"]["id"].as_str().unwrap();
    let ll = low["leader"]["id"].as_str().unwrap();
    env.post(
        &format!("groups/{lg}/agents/{ll}/prompt"),
        json!({"text": "below soft CTX:219999"}),
        200,
    )
    .await;
    wait_turns(&env, lg, ll, 1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(wait_turns(&env, lg, ll, 1).await.len(), 1);

    let busy = env
        .post(
            "groups",
            json!({"title": "WaveBusy", "harness": "codex", "model": "gpt-6.3-astra", "leader_name": "BusyLead"}),
            201,
        )
        .await;
    let bg = busy["group"]["id"].as_str().unwrap();
    let bl = busy["leader"]["id"].as_str().unwrap();
    env.post(
        &format!("groups/{bg}/tasks"),
        json!({"kind": "implement", "title": "own task", "summary": "active", "assignee_agent_id": bl}),
        201,
    )
    .await;
    env.post(
        &format!("groups/{bg}/agents/{bl}/prompt"),
        json!({"text": "own open CTX:230000"}),
        200,
    )
    .await;
    wait_turns(&env, bg, bl, 1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(wait_turns(&env, bg, bl, 1).await.len(), 1);
}

#[tokio::test]
async fn hard_ceiling_compact_runs_before_pending_inbox_and_respects_cooldown() {
    let env = start_daemon(None);
    let created = env
        .post(
            "groups",
            json!({"title": "HardCompact", "harness": "codex", "model": "gpt-6.3-astra", "leader_name": "HardLead"}),
            201,
        )
        .await;
    let gid = created["group"]["id"].as_str().unwrap();
    let lid = created["leader"]["id"].as_str().unwrap();
    env.post(
        &format!("groups/{gid}/tasks"),
        json!({"kind": "implement", "title": "open leader task", "summary": "busy", "assignee_agent_id": lid}),
        201,
    )
    .await;
    env.post(
        &format!("groups/{gid}/agents/{lid}/prompt"),
        json!({"text": "work CTX:240000 DELAY_MS:300"}),
        200,
    )
    .await;
    wait_started(&env, gid, lid).await;
    env.post(
        &format!("groups/{gid}/posts"),
        json!({"author_label": "Operator", "body": "queued followup CTX:250000", "mentions": ["HardLead"], "wake": true}),
        201,
    )
    .await;
    let turns = wait_turns(&env, gid, lid, 3).await;
    assert_eq!(turns.len(), 3);
    assert_eq!(turns[1]["source_label"], "auto_compact");
    assert_eq!(turns[1]["source_ref"], "hard_ceiling");
    assert!(
        turns[2]["prompt"]
            .as_str()
            .unwrap()
            .contains("queued followup")
    );
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert_eq!(wait_turns(&env, gid, lid, 3).await.len(), 3);

    let leaf = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "HardLeaf", "harness": "codex", "model": "gpt-6.2-sol"}),
            201,
        )
        .await;
    let wid = leaf["agent"]["id"].as_str().unwrap();
    env.post(
        &format!("groups/{gid}/agents/{wid}/prompt"),
        json!({"text": "leaf work CTX:180000 DELAY_MS:300"}),
        200,
    )
    .await;
    wait_started(&env, gid, wid).await;
    env.post(
        &format!("groups/{gid}/posts"),
        json!({"author_label": "Operator", "body": "leaf followup CTX:190000", "mentions": ["HardLeaf"], "wake": true}),
        201,
    )
    .await;
    let wturns = wait_turns(&env, gid, wid, 3).await;
    assert_eq!(wturns.len(), 3);
    assert_eq!(wturns[1]["source_ref"], "hard_ceiling");
    assert!(
        wturns[2]["prompt"]
            .as_str()
            .unwrap()
            .contains("leaf followup")
    );
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert_eq!(wait_turns(&env, gid, wid, 3).await.len(), 3);
}
