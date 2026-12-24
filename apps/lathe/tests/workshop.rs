use axum::extract::State;
use axum::http::{HeaderMap, Uri};
use axum::routing::{get, post};
use axum::{Json, Router};
use lathe::tools::workshop::ControlClient;
use lathe::{Config, ProviderConfig, WireApi};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;

type Log = Arc<Mutex<Vec<(String, String, String, Value)>>>;

fn record_call(log: &Log, method: &str, headers: &HeaderMap, uri: &Uri, body: Value) {
    let auth = headers
        .get("authorization")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    log.lock()
        .unwrap()
        .push((method.into(), uri.to_string(), auth, body));
}

async fn get_posts(State(log): State<Log>, headers: HeaderMap, uri: Uri) -> Json<Value> {
    record_call(&log, "GET", &headers, &uri, json!(null));
    Json(json!({ "posts": [] }))
}

async fn post_ok(
    State(log): State<Log>,
    headers: HeaderMap,
    uri: Uri,
    Json(body): Json<Value>,
) -> Json<Value> {
    record_call(&log, "POST", &headers, &uri, body);
    Json(json!({ "ok": true }))
}

async fn get_material(State(log): State<Log>, headers: HeaderMap, uri: Uri) -> Json<Value> {
    record_call(&log, "GET", &headers, &uri, json!(null));
    Json(json!({ "id": "m1" }))
}

async fn post_material(
    State(log): State<Log>,
    headers: HeaderMap,
    uri: Uri,
    Json(body): Json<Value>,
) -> Json<Value> {
    record_call(&log, "POST", &headers, &uri, body);
    Json(json!({ "id": "m-new" }))
}

async fn post_transition(
    State(log): State<Log>,
    headers: HeaderMap,
    uri: Uri,
    Json(body): Json<Value>,
) -> Json<Value> {
    record_call(&log, "POST", &headers, &uri, body);
    Json(json!({ "state": "submitted" }))
}

async fn post_interaction(
    State(log): State<Log>,
    headers: HeaderMap,
    uri: Uri,
    Json(body): Json<Value>,
) -> Json<Value> {
    record_call(&log, "POST", &headers, &uri, body);
    Json(json!({ "id": "i-new" }))
}

#[tokio::test]
async fn workshop_tools_hit_control_plane_with_bearer_auth() {
    let calls: Log = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route("/api/v1/groups/{gid}/posts", get(get_posts).post(post_ok))
        .route("/api/v1/materials/{mid}", get(get_material))
        .route("/api/v1/groups/{gid}/materials", post(post_material))
        .route(
            "/api/v1/groups/{gid}/tasks/{tid}/transition",
            post(post_transition),
        )
        .route("/api/v1/interactions", post(post_interaction))
        .with_state(calls.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let cfg = Config {
        agent_id: "agent-1".into(),
        lease_id: "lease-1".into(),
        group_id: "group-1".into(),
        agent_name: "Ctrl".into(),
        tags: vec![],
        template_hint: None,
        model: "m".into(),
        effort: None,
        provider: ProviderConfig {
            base_url: "http://127.0.0.1:1".into(),
            wire_api: WireApi::Chat,
            api_key: "k".into(),
        },
        system_prompt: "".into(),
        cwd: dir.path().to_path_buf(),
        repo_root: None,
        worktree_root: None,
        worktree_branch: None,
        base_dir: dir.path().join("state"),
        thread_ref: None,
        fork_from_thread: None,
        api_url: format!("http://{addr}"),
        lease_token: "lease-secret".into(),
        ca_cert: dir.path().join("none.pem"),
        context_limit: 128_000,
        max_output_tokens: 1024,
        compact_threshold: 0,
        safety_ratio: 0.8,
        max_retries: 1,
        stall_timeout: Duration::from_secs(5),
        cancel_grace: Duration::from_secs(1),
        tool_timeout: Duration::from_secs(5),
        spill_bytes: 16 * 1024,
        spill_lines: 300,
    };
    let client = ControlClient::from_config(&cfg);
    for (tool, args) in [
        (
            "workshop_board_read",
            json!({ "unread": true, "ack": true }),
        ),
        (
            "workshop_board_post",
            json!({ "body": "hi", "wake": false }),
        ),
        ("workshop_material_get", json!({ "id": "m1" })),
        (
            "workshop_material_create",
            json!({ "name": "rep", "content": "ok" }),
        ),
        (
            "workshop_task_submit",
            json!({ "task_id": "t1", "verdict": "done", "wake": true }),
        ),
        (
            "workshop_interact_create",
            json!({ "title": "need input", "route": "hierarchical" }),
        ),
    ] {
        let (_, err) = client.execute(tool, &args).await;
        assert!(!err, "{tool} failed");
    }
    let log = calls.lock().unwrap();
    assert_eq!(log.len(), 6);
    assert!(
        log.iter()
            .all(|(_, _, auth, _)| auth == "Bearer lease-secret")
    );
    assert!(log[0].1.contains("unread=true&ack=true"));
    assert_eq!(log[4].3["action"], "submit");
    assert_eq!(log[4].3["wake"], true);
}
