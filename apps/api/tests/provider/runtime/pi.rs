use super::*;

pub const SCRIPT: &str = r#"#!/usr/bin/env python3
import json, os, pathlib, sys
root = pathlib.Path(os.environ["MOCK_ROOT"])
args = sys.argv[1:]
agent_dir = args[args.index("--agent-dir") + 1] if "--agent-dir" in args else None
models = None
if agent_dir:
    mf = pathlib.Path(agent_dir) / "models.json"
    if mf.exists():
        models = json.loads(mf.read_text())
record = {
    "name": os.environ["WORKSHOP_AGENT_NAME"],
    "args": args,
    "models": models,
    "pi_key": os.environ.get("WORKSHOP_PI_API_KEY"),
    "openai_key": os.environ.get("OPENAI_API_KEY"),
    "anthropic_key": os.environ.get("ANTHROPIC_API_KEY"),
}
with open(root / "pi_spawns.jsonl", "a") as fh:
    fh.write(json.dumps(record) + "\n")
line = sys.stdin.readline()
if line:
    req = json.loads(line)
    print(json.dumps({"id": req.get("id"), "type": "response", "command": "get_state", "success": True, "data": {"sessionId": "pi-session-1"}}), flush=True)
while sys.stdin.readline():
    pass
"#;

#[tokio::test]
async fn pi_provider_validation_and_runtime_isolation() {
    let env = setup_env();
    let (bad_harness, _) = env
        .post_raw(
            "providers",
            json!({
                "name": "bad-agy",
                "harness": "antigravity",
                "base_url": "https://api.example/v1",
                "wire_api": "chat",
                "api_key": "sk-bad-1234",
            }),
        )
        .await;
    assert_eq!(bad_harness, 400);

    let (bad_wire, _) = env
        .post_raw(
            "providers",
            json!({
                "name": "bad-codex",
                "harness": "codex",
                "base_url": "https://api.example/v1",
                "wire_api": "anthropic",
                "api_key": "sk-bad-1234",
            }),
        )
        .await;
    assert_eq!(bad_wire, 400);

    let created = env
        .post(
            "providers",
            json!({
                "name": "deepseek",
                "harness": "pi",
                "base_url": "https://api.deepseek.com/v1",
                "wire_api": "chat",
                "api_key": "sk-deepseek-secret-9999",
            }),
            201,
        )
        .await;
    let pid = created["provider"]["id"].as_str().unwrap().to_string();
    assert_eq!(created["provider"]["harness"], "pi");
    assert_eq!(created["provider"]["wire_api"], "chat");

    let anth = env
        .post(
            "providers",
            json!({
                "name": "minimax-anth",
                "harness": "pi",
                "base_url": "https://api.minimaxi.com/anthropic",
                "wire_api": "anthropic",
                "api_key": "sk-minimax-secret-8888",
            }),
            201,
        )
        .await;
    assert_eq!(anth["provider"]["wire_api"], "anthropic");

    let (mismatch, _) = env
        .post_raw(
            "templates",
            json!({
                "name": "bad-tpl",
                "harness": "codex",
                "model": "gpt-5",
                "provider_id": pid,
            }),
        )
        .await;
    assert_eq!(mismatch, 400);

    let tpl = env
        .post(
            "templates",
            json!({
                "name": "pi-deepseek",
                "harness": "pi",
                "model": "deepseek-chat",
                "provider_id": pid,
            }),
            201,
        )
        .await;
    let tid = tpl["template"]["id"].as_str().unwrap().to_string();
    assert_eq!(tpl["template"]["provider_id"], pid);

    let (in_use, _) = env
        .patch_raw(&format!("providers/{pid}"), json!({"harness": "codex"}))
        .await;
    assert_eq!(in_use, 409);

    let group = env
        .post(
            "groups",
            json!({"title": "Pi test", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let gid = group["group"]["id"].as_str().unwrap().to_string();
    env.post(
        &format!("groups/{gid}/agents"),
        json!({"name": "PiWorker", "template_id": tid, "task_kind": "implement"}),
        201,
    )
    .await;

    let raw = fs::read_to_string(env.root.join("pi_spawns.jsonl")).unwrap();
    let record: Value = serde_json::from_str(raw.lines().next().unwrap()).unwrap();
    assert_eq!(record["name"], "PiWorker");
    assert_eq!(record["pi_key"], "sk-deepseek-secret-9999");
    assert!(record["openai_key"].is_null());
    assert!(record["anthropic_key"].is_null());
    assert_eq!(
        record["models"]["providers"]["workshop"]["apiKey"],
        "$WORKSHOP_PI_API_KEY"
    );
    assert_eq!(
        record["models"]["providers"]["workshop"]["api"],
        "openai-completions"
    );
    assert_eq!(
        record["models"]["providers"]["workshop"]["baseUrl"],
        "https://api.deepseek.com/v1"
    );
    assert_eq!(
        record["models"]["providers"]["workshop"]["models"][0]["reasoning"],
        true
    );
    assert_eq!(
        record["models"]["providers"]["workshop"]["models"][0]["contextWindow"],
        128000
    );
    assert_eq!(
        record["models"]["providers"]["workshop"]["models"][0]["maxTokens"],
        16384
    );
}

fn header_str<'a>(headers: &'a axum::http::HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}

async fn mock_responses(
    headers: axum::http::HeaderMap,
    axum::Json(body): axum::Json<Value>,
    secret: &'static str,
) -> (axum::http::StatusCode, axum::Json<Value>) {
    use axum::{Json, http::StatusCode};
    if header_str(&headers, "authorization") != format!("Bearer {secret}") {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": {"message": format!("bad token: {secret}")}})),
        );
    }
    if body["model"] == "fail-secret" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": {"message": format!("leaked {secret} upstream")}})),
        );
    }
    (StatusCode::OK, Json(json!({"output_text": "OK-responses"})))
}

async fn mock_chat(
    headers: axum::http::HeaderMap,
    secret: &'static str,
) -> (axum::http::StatusCode, axum::Json<Value>) {
    use axum::{Json, http::StatusCode};
    if header_str(&headers, "authorization") != format!("Bearer {secret}") {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "bad"})));
    }
    (
        StatusCode::OK,
        Json(
            json!({"choices": [{"message": {"content": "  ", "reasoning_content": "OK-chat-reasoning"}}]}),
        ),
    )
}

async fn mock_anthropic(
    headers: axum::http::HeaderMap,
    secret: &'static str,
) -> (axum::http::StatusCode, axum::Json<Value>) {
    use axum::{Json, http::StatusCode};
    if header_str(&headers, "x-api-key") != secret {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "bad"})));
    }
    (
        StatusCode::OK,
        Json(json!({"content": [{"type": "text", "text": "OK-anthropic"}]})),
    )
}

async fn start_mock_upstream(secret: &'static str) -> String {
    use axum::{Router, routing::post};
    let app = Router::new()
        .route(
            "/v1/responses",
            post(move |h, b| mock_responses(h, b, secret)),
        )
        .route("/v1/chat/completions", post(move |h| mock_chat(h, secret)))
        .route(
            "/anthropic/v1/messages",
            post(move |h| mock_anthropic(h, secret)),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn pi_provider_blind_probe_tests_wire_apis_and_redacts_secret() {
    let secret = "sk-blind-probe-secret-4242";
    let base = start_mock_upstream(secret).await;
    let env = setup_env();
    let created = env
        .post(
            "providers",
            json!({
                "name": "probe-router",
                "harness": "pi",
                "base_url": format!("{base}/v1"),
                "wire_api": "responses",
                "api_key": secret,
            }),
            201,
        )
        .await;
    let pid = created["provider"]["id"].as_str().unwrap().to_string();
    env.post(
        "templates",
        json!({
            "name": "probe-tpl",
            "harness": "pi",
            "model": "deepseek-flash",
            "provider_id": pid,
        }),
        201,
    )
    .await;

    let res = env
        .post(&format!("providers/{pid}/test"), json!({}), 200)
        .await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["wire_api"], "responses");
    assert_eq!(res["model"], "deepseek-flash");
    assert_eq!(res["response_preview"], "OK-responses");

    let chat = env
        .post(
            &format!("providers/{pid}/test"),
            json!({"wire_api": "chat"}),
            200,
        )
        .await;
    assert_eq!(chat["ok"], true);
    assert_eq!(chat["wire_api"], "chat");
    assert_eq!(chat["response_preview"], "OK-chat-reasoning");

    let leaked = env
        .post(
            &format!("providers/{pid}/test"),
            json!({"model": "fail-secret"}),
            200,
        )
        .await;
    assert_eq!(leaked["ok"], false);
    assert_eq!(leaked["http_status"], 400);
    let err = leaked["error"].as_str().unwrap();
    assert!(!err.contains(secret));
    assert!(err.contains("[REDACTED]"));

    let anth = env
        .post(
            "providers",
            json!({
                "name": "probe-anth",
                "harness": "pi",
                "base_url": format!("{base}/anthropic"),
                "wire_api": "anthropic",
                "api_key": secret,
            }),
            201,
        )
        .await;
    let aid = anth["provider"]["id"].as_str().unwrap().to_string();
    let anth_res = env
        .post(
            &format!("providers/{aid}/test"),
            json!({"model": "MiniMax-M2.5"}),
            200,
        )
        .await;
    assert_eq!(anth_res["ok"], true);
    assert_eq!(anth_res["response_preview"], "OK-anthropic");
}

pub(crate) fn stop_runtime_host(state: &std::path::Path) {
    let pid = fs::read_to_string(state.join("runtime.pid"))
        .ok()
        .and_then(|raw| raw.trim().parse::<u32>().ok())
        .filter(|pid| *pid > 1);
    if let Some(arg) = pid.map(|p| p.to_string())
        && Command::new("ps")
            .args(["-p", &arg, "-o", "args="])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("--runtime-host"))
    {
        let _ = Command::new("kill").args(["-TERM", &arg]).status();
    }
}
