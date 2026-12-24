use super::*;
use reqwest::Client;
use std::net::SocketAddrV4;

struct Harness {
    base: String,
    http: Client,
}

impl Harness {
    async fn post(&self, path: &str, tok: Option<&str>, body: Value) -> (StatusCode, Value) {
        let url = format!("{}{path}", self.base);
        let req = match tok {
            Some(t) => self.http.post(url).bearer_auth(t),
            None => self.http.post(url),
        };
        let res = req.json(&body).send().await.unwrap();
        let status = res.status();
        (status, res.json().await.unwrap_or(Value::Null))
    }
}

fn seed_agent(db: &mut Store, gid: GroupId, name: &str, tag: &str) -> (Agent, String) {
    let now = "2026-01-01T00:00:00Z";
    let a: Agent = serde_json::from_value(json!({
        "id": AgentId::new(), "group_id": gid, "name": name, "tags": [tag],
        "harness": "codex", "tier": "standard", "model": "mock", "effort": "medium",
        "turn_state": "queued", "created_at": now
    }))
    .unwrap();
    let lid = LeaseId::new();
    let token = format!("{lid}.{name}");
    let lease: Lease = serde_json::from_value(json!({
            "id": lid, "agent_id": a.id, "group_id": gid, "generation": 1, "harness": "codex",
            "model": "mock", "token_hash": crate::auth::hash(&token), "thread_ref": null, "active": true, "started_at": now, "ended_at": null
        }))
        .unwrap();
    db.create_agent(&a).unwrap();
    db.issue_lease(lease).unwrap();
    (a, token)
}

#[tokio::test]
async fn task_create_progress_transition_and_steer_routes() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = config::Config {
        runtime: None,
        dir: dir.path().to_path_buf(),
        bind: "127.0.0.1:0".parse::<SocketAddrV4>().unwrap(),
        host: "localhost".into(),
        web: None,
        inbox_timeout: std::time::Duration::from_secs(60),
    };
    let (bridge, upgrade) = (bridge::Runtime::new(&mut cfg), upgrade::Upgrade::new(&cfg));
    let app = Arc::new(Context {
        config: cfg,
        db: Mutex::new(Store::open(dir.path().join("state")).unwrap()),
        prompts: Default::default(),
        operations: Default::default(),
        inbox: Default::default(),
        bus: tokio::sync::broadcast::channel(64).0,
        bridge,
        browser: Default::default(),
        gui: Default::default(),
        upgrade,
        quota: Default::default(),
        read_limit: Default::default(),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = crate::routes::router(app.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    let h = Harness {
        base: format!("http://{addr}/api/v1"),
        http: Client::new(),
    };

    let now = "2026-01-01T00:00:00Z";
    let (gid, iid) = (GroupId::new(), ItemId::new());
    let ((leader, ltok), (worker, wtok), (_, ptok)) = {
        let mut db = app.db.lock().await;
        db.create_group(&serde_json::from_value(json!({"id": gid, "title": "G3", "status": "active", "created_at": now, "updated_at": now})).unwrap()).unwrap();
        let pid = db.ensure_project(gid).unwrap().id;
        db.create_item(serde_json::from_value(json!({"id": iid, "project_id": pid, "group_id": gid, "key": "P-20", "title": "Fine", "summary": "", "lane": "ready", "priority": "p1", "task_ids": [], "verifications": [], "created_at": now, "updated_at": now})).unwrap()).unwrap();
        (
            seed_agent(&mut db, gid, "Leader", SYSTEM_LEADER),
            seed_agent(&mut db, gid, "w1", SYSTEM_WORKER),
            seed_agent(&mut db, gid, "w2", SYSTEM_WORKER),
        )
    };

    let (st, _) = h.post(&format!("/groups/{gid}/tasks"), None, json!({"kind": "implement", "assignee_agent_id": worker.id, "title": "Bad", "summary": "Bad", "item_id": ItemId::new()})).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (_, created) = h
        .post(
            &format!("/groups/{gid}/tasks"),
            Some(&ltok),
            json!({
                "kind": "implement", "assignee_agent_id": worker.id, "issuer_agent_id": leader.id,
                "title": "Implement P-20", "summary": "Steps", "item_id": iid,
                "steps": ["Core", {"label": "Routes", "status": "pending"}]
            }),
        )
        .await;
    let tid = created["task"]["id"].as_str().unwrap();
    assert_eq!(
        (
            &created["task"]["item_id"],
            &created["task"]["phase"],
            &created["task"]["progress"],
            &created["task"]["steps"][0]["id"],
            &created["task"]["steps"][1]["id"]
        ),
        (
            &json!(iid),
            &json!("queued"),
            &json!(0),
            &json!("s1"),
            &json!("s2")
        )
    );
    let linked = app.db.lock().await.get_item(iid).unwrap().unwrap();
    assert_eq!(linked.task_ids.len(), 1);

    let (st, _) = h
        .post(
            &format!("/groups/{gid}/tasks/{tid}/progress"),
            Some(&ptok),
            json!({"phase": "working"}),
        )
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    let (_, p1) = h.post(&format!("/groups/{gid}/tasks/{tid}/progress"), Some(&wtok), json!({
            "phase": "working", "status_note": "Editing\ncore", "step_updates": [{"id": "s1", "status": "done"}]
        })).await;
    assert_eq!(p1["task"]["phase"], "working");
    assert_eq!(p1["task"]["progress"], 50);
    assert_eq!(p1["task"]["status_note"], "Editing core");
    assert!(p1["task"]["started_at"].is_string());

    let (_, p2) = h
        .post(
            &format!("/groups/{gid}/tasks/{tid}/progress"),
            Some(&ltok),
            json!({"status_note": null, "step_updates": [{"id": "s2", "status": "done"}]}),
        )
        .await;
    assert!(p2["task"]["status_note"].is_null());
    assert_eq!(p2["task"]["progress"], 100);

    let (_, sub) = h
        .post(
            &format!("/groups/{gid}/tasks/{tid}/transition"),
            Some(&wtok),
            json!({"action": "submit"}),
        )
        .await;
    assert_eq!(sub["task"]["phase"], "review");
    assert!(sub["task"]["submitted_at"].is_string());

    let (_, ver) = h
        .post(
            &format!("/groups/{gid}/tasks/{tid}/transition"),
            Some(&ltok),
            json!({"action": "verify"}),
        )
        .await;
    assert_eq!(ver["task"]["phase"], "done");
    assert_eq!(ver["task"]["progress"], 100);
    assert!(ver["task"]["settled_at"].is_string());

    h.post(
        &format!("/groups/{gid}/agents/{}/prompt", worker.id),
        None,
        json!({"text": "Initial instruction", "steer": false}),
    )
    .await;
    h.post(
        &format!("/groups/{gid}/agents/{}/prompt", worker.id),
        None,
        json!({"text": "Keep changes tight", "steer": true}),
    )
    .await;
    let turns: Value = h
        .http
        .get(format!("{}/groups/{gid}/turns", h.base))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let turn = &turns["turns"][0];
    assert_eq!(turn["prompt"], "Initial instruction");
    assert_eq!(turn["steers"].as_array().unwrap().len(), 1);
    assert_eq!(turn["steers"][0]["text"], "Keep changes tight");
    let expected = turn["output"].as_str().unwrap().encode_utf16().count();
    assert_eq!(turn["steers"][0]["output_offset"], expected);
}
