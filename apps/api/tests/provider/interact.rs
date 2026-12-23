use super::*;
use reqwest::Method;

const BOOL: &str =
    r#"{"type":"object","properties":{"ok":{"type":"boolean","default":true}},"required":["ok"]}"#;
const KEY: &str = "sk-live-never-on-disk-777";

fn schema(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn secret_schema() -> Value {
    schema(
        r#"{"type":"object","properties":{"name":{"type":"string"},"base_url":{"type":"string"},"model":{"type":"string"},"api_key":{"type":"string","writeOnly":true}},"required":["name","api_key"]}"#,
    )
}

fn spawn(extra: &[(&str, &str)]) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let state = root.join("state");
    let bin = root.join("bin");
    fs::create_dir_all(&state).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let mock = bin.join("codex");
    fs::write(&mock, SCRIPT).unwrap();
    fs::set_permissions(&mock, fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_CODEX_BIN", &mock)
        .env_remove("WORKSHOP_WEB_DIR")
        .env_remove("WORKSHOP_AGENT_NAME")
        .env("MOCK_ROOT", &root)
        .arg("--state-dir")
        .arg(&state)
        .args(["--bind", &format!("127.0.0.1:{}", free_port())])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    for (k, v) in extra {
        cmd.env(k, v);
    }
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

impl Env {
    fn as_(&self, method: Method, path: &str, token: &str) -> RequestBuilder {
        self.client
            .request(method, format!("{}/{path}", self.api))
            .bearer_auth(token)
    }

    async fn call(&self, token: &str, path: &str, body: Value, status: u16) -> Value {
        self.send(self.as_(Method::POST, path, token).json(&body), status)
            .await
    }

    async fn look(&self, path: &str) -> Value {
        self.send(self.client.get(format!("{}/{path}", self.api)), 200)
            .await
    }

    async fn interaction(&self, id: &str) -> Value {
        self.look(&format!("interactions/{id}")).await["interaction"].clone()
    }

    async fn until(&self, id: &str, field: &str, want: impl Into<Value>) -> Value {
        let want = want.into();
        for _ in 0..120 {
            let item = self.interaction(id).await;
            if item[field] == want {
                return item;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{id} never reached {field}={want}");
    }
}

struct Rig {
    gid: String,
    leader_tok: String,
    worker_tok: String,
    worker_id: String,
}

async fn rig(env: &Env, title: &str) -> Rig {
    let group = env
        .post(
            "groups",
            json!({"title": title, "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let gid = group["group"]["id"].as_str().unwrap().to_string();
    let worker = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "Aide", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    Rig {
        gid,
        leader_tok: group["lease_token"].as_str().unwrap().to_string(),
        worker_tok: worker["lease_token"].as_str().unwrap().to_string(),
        worker_id: worker["agent"]["id"].as_str().unwrap().to_string(),
    }
}

fn spec(extra: Value) -> Value {
    let mut body = json!({"title": "Need a call", "schema": schema(BOOL)});
    for (k, v) in extra.as_object().unwrap() {
        body[k] = v.clone();
    }
    body
}

#[tokio::test]
async fn schema_and_input_rejections() {
    let env = spawn(&[]);
    let r = rig(&env, "Delivery").await;
    let bad = [
        json!({"schema": {"type":"object","properties":{"a":{"type":"object","properties":{"b":{"type":"object","properties":{"c":{"type":"string"}}}}}}}}),
        json!({"schema": {"type":"object","properties":{"a":{"type":"string"},"b":{"type":"string"},"c":{"type":"string"},"d":{"type":"string"},"e":{"type":"string"},"f":{"type":"string"},"g":{"type":"string"}}}}),
        json!({"schema": {"type":"object","properties":{"a":{"type":"string","enum":["1","2","3","4","5","6","7"]}}}}),
        json!({"schema": {"type":"object","properties":{"a":{"type":"string","x-when":"data.b === 1"}}}}),
        json!({"schema": {"type":"object","properties":{"ok":{"type":"boolean"}},"required":["ok"]}, "on_timeout": "adopt_default"}),
        json!({"title": "x".repeat(81)}),
        json!({"facts": ["a", "b", "c", "d"]}),
    ];
    for extra in bad {
        let req = env.as_(Method::POST, "interactions", &r.worker_tok);
        let (code, text) = env.send_raw(req.json(&spec(extra))).await;
        assert_eq!(code, 400, "{text}");
    }
    let ok = env
        .call(
            &r.worker_tok,
            "interactions",
            spec(json!({"on_timeout": "adopt_default", "facts": ["a"]})),
            201,
        )
        .await;
    assert_eq!(ok["interaction"]["target"], "leader");
    assert_eq!(ok["interaction"]["holder_group_id"], r.gid);
}

#[tokio::test]
async fn multi_hop_escalation_direct_lane_and_radar() {
    let env = spawn(&[]);
    let sec = env
        .post(
            "groups",
            json!({"title":"Desk","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let sec_tok = sec["lease_token"].as_str().unwrap().to_string();
    env.patch(
        "settings/secretary",
        json!({"group_id": sec["group"]["id"]}),
        200,
    )
    .await;
    let l1 = rig(&env, "Platform").await;
    let l2 = env
        .send(
            env.as_(Method::POST, "groups", &l1.leader_tok)
                .json(&json!({"title":"Child","harness":"codex","model":"gpt-5"})),
            201,
        )
        .await;
    let l2_id = l2["group"]["id"].as_str().unwrap().to_string();
    let l2_tok = l2["lease_token"].as_str().unwrap().to_string();
    let w = env
        .post(
            &format!("groups/{l2_id}/agents"),
            json!({"name":"Aide","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let wtok = w["lease_token"].as_str().unwrap();

    let made = env.call(wtok, "interactions", spec(json!({})), 201).await;
    let id = made["interaction"]["id"].as_str().unwrap().to_string();
    assert_eq!(made["interaction"]["holder_group_id"], l2_id);
    let path = format!("interactions/{id}/escalate");
    let (code, _) = env
        .send_raw(
            env.as_(Method::POST, &path, &l1.worker_tok)
                .json(&json!({})),
        )
        .await;
    assert_eq!(code, 403);

    let up = env
        .call(&l2_tok, &path, json!({"note": "unsure"}), 200)
        .await;
    assert_eq!(up["interaction"]["target"], "leader");
    assert_eq!(up["interaction"]["holder_group_id"], l1.gid);
    let up = env.call(&l1.leader_tok, &path, json!({}), 200).await;
    assert_eq!(up["interaction"]["target"], "secretary");
    let radar = env
        .send(env.as_(Method::GET, "secretary/radar", &sec_tok), 200)
        .await;
    assert!(
        radar["interactions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == id.as_str())
    );
    let up = env.call(&sec_tok, &path, json!({}), 200).await;
    assert_eq!(up["interaction"]["target"], "hanyuanxi#human");
    let (code, _) = env.post_raw(&path, json!({})).await;
    assert_eq!(code, 409);

    let direct = env
        .call(wtok, "interactions", spec(json!({"route": "direct"})), 201)
        .await;
    assert_eq!(direct["interaction"]["target"], "hanyuanxi#human");
    assert!(direct["interaction"]["holder_group_id"].is_null());
    let radar = env.look("secretary/radar").await;
    assert_eq!(radar["interactions"].as_array().unwrap().len(), 2);
    let did = direct["interaction"]["id"].as_str().unwrap();
    let done = env
        .post(
            &format!("interactions/{did}/resolve"),
            json!({"payload": {"ok": false}, "note": "no"}),
            200,
        )
        .await;
    assert_eq!(done["interaction"]["status"], "resolved");
    let (code, _) = env
        .post_raw(
            &format!("interactions/{did}/resolve"),
            json!({"payload": {"ok": true}}),
        )
        .await;
    assert_eq!(code, 409);
}

#[tokio::test]
async fn timeout_policies_settle_escalate_hold_and_expire() {
    let env = spawn(&[("WORKSHOP_INTERACT_TICK_MS", "50")]);
    let r = rig(&env, "Delivery").await;
    let task = env
        .call(
            &r.leader_tok,
            &format!("groups/{}/tasks", r.gid),
            json!({"kind":"decide","assignee_agent_id":r.worker_id,"title":"Pick","summary":"s"}),
            201,
        )
        .await;
    let tid = task["task"]["id"].as_str().unwrap();
    let ttl = json!({"ttl_secs": 1});
    let adopt = env
        .call(
            &r.worker_tok,
            "interactions",
            spec(json!({
                "ttl_secs": 1, "on_timeout": "adopt_default", "target": "operator",
                "action": {"type": "settle_task", "task_id": tid, "verdict": "auto"}
            })),
            201,
        )
        .await;
    let aid = adopt["interaction"]["id"].as_str().unwrap();
    let item = env.until(aid, "status", "adopted_default").await;
    assert_eq!(item["resolved_by"], "timeout:adopt_default");
    assert_eq!(item["redacted_payload"], json!({"ok": true}));
    let tasks = env.look(&format!("groups/{}/tasks", r.gid)).await;
    assert_eq!(tasks["tasks"][0]["status"], "settled", "{tasks}");
    assert_eq!(tasks["tasks"][0]["verdict"], "auto");

    let climb = env
        .call(
            &r.worker_tok,
            "interactions",
            spec(json!({"ttl_secs": 1, "on_timeout": "escalate"})),
            201,
        )
        .await;
    let cid = climb["interaction"]["id"].as_str().unwrap();
    let item = env.until(cid, "target", "hanyuanxi#human").await;
    assert_eq!(item["status"], "pending");

    let hold = env
        .call(
            &r.worker_tok,
            "interactions",
            spec(json!({"ttl_secs": 1, "on_timeout": "hold", "target": "operator"})),
            201,
        )
        .await;
    let hid = hold["interaction"]["id"].as_str().unwrap();
    env.until(hid, "status", "held").await;
    let group = env.look(&format!("groups/{}", r.gid)).await;
    assert_eq!(group["group"]["hint_until_human"], true);
    env.post(
        &format!("interactions/{hid}/resolve"),
        json!({"payload": {"ok": true}}),
        200,
    )
    .await;

    let lapse = env
        .call(
            &r.worker_tok,
            "interactions",
            spec(
                json!({"on_timeout": "expire", "target": "operator", "ttl_secs": ttl["ttl_secs"]}),
            ),
            201,
        )
        .await;
    let eid = lapse["interaction"]["id"].as_str().unwrap();
    env.until(eid, "status", "expired").await;
}

fn contains(bytes: &[u8], needle: &str) -> bool {
    bytes
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

fn leaked(dir: &std::path::Path, needle: &str) -> bool {
    fs::read_dir(dir).unwrap().flatten().any(|entry| {
        let path = entry.path();
        if path.is_dir() {
            return leaked(&path, needle);
        }
        fs::read(&path).is_ok_and(|bytes| contains(&bytes, needle))
    })
}

async fn secret_interaction(env: &Env, r: &Rig, extra: Value) -> String {
    let mut body = json!({"title": "Need key", "schema": secret_schema(), "target": "operator"});
    for (k, v) in extra.as_object().unwrap() {
        body[k] = v.clone();
    }
    let made = env.call(&r.worker_tok, "interactions", body, 201).await;
    made["interaction"]["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn write_only_vault_encrypts_redacts_and_burns_once() {
    let env = spawn(&[]);
    let r = rig(&env, "Delivery").await;
    let id = secret_interaction(&env, &r, json!({})).await;
    let payload = json!({"name": "acme", "api_key": KEY});
    env.post(
        &format!("interactions/{id}/resolve"),
        json!({"payload": payload}),
        200,
    )
    .await;
    let item = env.interaction(&id).await;
    assert_eq!(item["redacted_payload"]["api_key"], "[REDACTED]");
    assert_eq!(item["redacted_payload"]["name"], "acme");
    let digest = item["secret_digests"]["$.api_key"].as_str().unwrap();
    assert!(digest.starts_with("sha256:") && digest.len() == 71);
    assert_eq!(item["secret_burned"], false);
    assert!(!item.to_string().contains(KEY));
    assert!(!leaked(&env.state, KEY));
    let list = env.look("interactions").await;
    assert!(!list.to_string().contains(KEY));

    let path = format!("interactions/{id}/consume-secrets");
    let (code, _) = env
        .send_raw(
            env.as_(Method::POST, &path, "bogus")
                .json(&json!({"paths": ["$.api_key"]})),
        )
        .await;
    assert_eq!(code, 401);
    let got = env
        .call(&r.worker_tok, &path, json!({"paths": ["$.api_key"]}), 200)
        .await;
    assert_eq!(got["values"]["$.api_key"], KEY);
    let (code, _) = env
        .send_raw(
            env.as_(Method::POST, &path, &r.worker_tok)
                .json(&json!({"paths": ["$.api_key"]})),
        )
        .await;
    assert_eq!(code, 410);
    assert_eq!(env.interaction(&id).await["secret_burned"], true);
}

#[tokio::test]
async fn secret_ttl_expiry_auto_burns() {
    let env = spawn(&[
        ("WORKSHOP_INTERACT_TICK_MS", "50"),
        ("WORKSHOP_INTERACT_SECRET_TTL_SECS", "1"),
    ]);
    let r = rig(&env, "Delivery").await;
    let id = secret_interaction(&env, &r, json!({})).await;
    env.post(
        &format!("interactions/{id}/resolve"),
        json!({"payload": {"name": "acme", "api_key": KEY}}),
        200,
    )
    .await;
    env.until(&id, "secret_burned", true).await;
    let (code, _) = env
        .send_raw(
            env.as_(
                Method::POST,
                &format!("interactions/{id}/consume-secrets"),
                &r.worker_tok,
            )
            .json(&json!({"paths": ["$.api_key"]})),
        )
        .await;
    assert_eq!(code, 410);
}

#[tokio::test]
async fn onboard_provider_runs_only_for_operator_and_burns() {
    let env = spawn(&[]);
    let r = rig(&env, "Delivery").await;
    let action = json!({"action": {"type": "onboard_provider", "create_template": true, "template_name": "acme-tpl"}, "target": "leader"});
    let payload = json!({"name": "acme-prov", "base_url": "https://api.acme.test/v1", "model": "acme-1", "api_key": KEY});

    let first = secret_interaction(&env, &r, action.clone()).await;
    env.call(
        &r.leader_tok,
        &format!("interactions/{first}/resolve"),
        json!({"payload": payload}),
        200,
    )
    .await;
    assert!(
        !env.look("providers")
            .await
            .to_string()
            .contains("acme-prov")
    );
    assert_eq!(env.interaction(&first).await["secret_burned"], false);

    let second = secret_interaction(&env, &r, action).await;
    env.post(
        &format!("interactions/{second}/resolve"),
        json!({"payload": payload}),
        200,
    )
    .await;
    let providers = env.look("providers").await;
    assert!(providers.to_string().contains("acme-prov"));
    assert!(!providers.to_string().contains(KEY));
    assert!(env.look("templates").await.to_string().contains("acme-tpl"));
    let key_file = fs::read(env.state.join("secrets/providers.json")).unwrap();
    assert!(contains(&key_file, KEY));
    let item = env.interaction(&second).await;
    assert_eq!(item["secret_burned"], true);
    assert_eq!(item["status"], "resolved");
    let (code, _) = env
        .send_raw(
            env.as_(
                Method::POST,
                &format!("interactions/{second}/consume-secrets"),
                &r.worker_tok,
            )
            .json(&json!({"paths": ["$.api_key"]})),
        )
        .await;
    assert_eq!(code, 410);
}
