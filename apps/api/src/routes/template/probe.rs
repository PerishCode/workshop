use super::super::*;
use super::{provider, secret};
use std::time::{Duration, Instant};

#[derive(Default, Deserialize)]
pub struct Input {
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    wire_api: Option<WireApi>,
    #[serde(default)]
    timeout_secs: Option<u64>,
}

fn sanitize(text: &str, key: &str) -> String {
    let cleaned = if key.is_empty() {
        text.to_string()
    } else {
        text.replace(key, "[REDACTED]")
    };
    let trimmed = cleaned.trim();
    if trimmed.chars().count() <= 300 {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(300).collect();
    format!("{prefix}…")
}

fn anthropic_endpoint(base: &str, path: &str) -> String {
    let trimmed = base.trim_end_matches('/');
    if trimmed.ends_with("/v1") {
        format!("{trimmed}/{path}")
    } else {
        format!("{trimmed}/v1/{path}")
    }
}

fn build_target(
    base_url: &str,
    wire_api: WireApi,
    model: Option<&str>,
) -> (reqwest::Method, String, Option<Value>) {
    let base = base_url.trim_end_matches('/');
    let Some(model) = model else {
        let url = match wire_api {
            WireApi::Anthropic => anthropic_endpoint(base, "models"),
            WireApi::Chat | WireApi::Responses => format!("{base}/models"),
        };
        return (reqwest::Method::GET, url, None);
    };
    match wire_api {
        WireApi::Responses => (
            reqwest::Method::POST,
            format!("{base}/responses"),
            Some(json!({
                "model": model,
                "input": "Reply with OK.",
                "max_output_tokens": 64,
                "stream": false,
            })),
        ),
        WireApi::Chat => (
            reqwest::Method::POST,
            format!("{base}/chat/completions"),
            Some(json!({
                "model": model,
                "messages": [{"role": "user", "content": "Reply with OK."}],
                "max_tokens": 64,
                "stream": false,
            })),
        ),
        WireApi::Anthropic => (
            reqwest::Method::POST,
            anthropic_endpoint(base, "messages"),
            Some(json!({
                "model": model,
                "max_tokens": 64,
                "messages": [{"role": "user", "content": "Reply with OK."}],
            })),
        ),
    }
}

fn preview_from_json(wire_api: WireApi, body: &Value) -> Option<String> {
    let text = |value: &Value| {
        value
            .as_str()
            .filter(|text| !text.trim().is_empty())
            .map(String::from)
    };
    match wire_api {
        WireApi::Responses => text(&body["output_text"])
            .or_else(|| response_content(body, &text))
            .or_else(|| response_summary(body, &text)),
        WireApi::Chat => text(&body["choices"][0]["message"]["content"])
            .or_else(|| text(&body["choices"][0]["message"]["reasoning_content"]))
            .or_else(|| text(&body["choices"][0]["message"]["reasoning"])),
        WireApi::Anthropic => body["content"]
            .as_array()?
            .iter()
            .find_map(|part| text(&part["text"])),
    }
}

fn response_content(body: &Value, text: &impl Fn(&Value) -> Option<String>) -> Option<String> {
    body["output"]
        .as_array()?
        .iter()
        .filter_map(|item| item["content"].as_array())
        .flatten()
        .find_map(text)
}

fn response_summary(body: &Value, text: &impl Fn(&Value) -> Option<String>) -> Option<String> {
    body["output"]
        .as_array()?
        .iter()
        .filter_map(|item| item["summary"].as_array())
        .flatten()
        .find_map(text)
}

fn error_from_body(raw: &str, key: &str) -> String {
    if let Ok(parsed) = serde_json::from_str::<Value>(raw) {
        let msg = parsed["error"]["message"]
            .as_str()
            .or_else(|| parsed["message"].as_str())
            .or_else(|| parsed["error"].as_str());
        if let Some(text) = msg.filter(|s| !s.trim().is_empty()) {
            return sanitize(text, key);
        }
    }
    sanitize(raw, key)
}

fn build_request(
    client: &reqwest::Client,
    method: reqwest::Method,
    endpoint: &str,
    wire_api: WireApi,
    api_key: &str,
    payload: Option<Value>,
) -> reqwest::RequestBuilder {
    let req = client.request(method, endpoint);
    let req = match wire_api {
        WireApi::Anthropic => req
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01"),
        WireApi::Chat | WireApi::Responses => req.bearer_auth(api_key),
    };
    match payload {
        Some(body) => req.json(&body),
        None => req,
    }
}

fn resolve_model(db: &Store, id: ProviderId, requested: Option<String>) -> Option<String> {
    let explicit = requested
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty());
    if explicit.is_some() {
        return explicit;
    }
    db.templates_using_provider(id)
        .ok()?
        .into_iter()
        .next()
        .map(|t| t.model)
}

pub async fn test(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ProviderId>,
    body: Option<Json<Input>>,
) -> Api {
    let input = body.map(|Json(v)| v).unwrap_or_default();
    let (item, wire_api, model, api_key) = {
        let db = app.db.lock().await;
        mode.secretary_leader(&db)?;
        let item = db.get_provider(id)?.ok_or(StatusCode::NOT_FOUND)?;
        let wire_api = input.wire_api.unwrap_or(item.wire_api);
        provider::validate_harness(item.harness, wire_api)?;
        let model = resolve_model(&db, id, input.model);
        let api_key = secret::get(&app.config.dir, id)?
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| Failure(StatusCode::BAD_REQUEST, "provider api_key missing".into()))?;
        (item, wire_api, model, api_key)
    };
    let timeout = Duration::from_secs(input.timeout_secs.unwrap_or(15).clamp(1, 30));
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|e| Failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let (method, endpoint, payload) = build_target(&item.base_url, wire_api, model.as_deref());
    let started = Instant::now();
    let req = build_request(&client, method, &endpoint, wire_api, &api_key, payload);
    let sent = req.send().await;
    let latency_ms = started.elapsed().as_millis() as u64;
    let resp = match sent {
        Ok(resp) => resp,
        Err(err) => {
            return Ok(Json(json!({
                "ok": false,
                "provider_id": item.id,
                "provider": item.name,
                "harness": item.harness,
                "wire_api": wire_api,
                "endpoint": endpoint,
                "model": model,
                "http_status": Value::Null,
                "latency_ms": latency_ms,
                "response_preview": Value::Null,
                "error": sanitize(&err.to_string(), &api_key),
            })));
        }
    };
    let status = resp.status();
    let raw = resp.text().await.unwrap_or_default();
    if status.is_success() {
        let preview = serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|parsed| preview_from_json(wire_api, &parsed))
            .map(|text| sanitize(&text, &api_key));
        return Ok(Json(json!({
            "ok": true,
            "provider_id": item.id,
            "provider": item.name,
            "harness": item.harness,
            "wire_api": wire_api,
            "endpoint": endpoint,
            "model": model,
            "http_status": status.as_u16(),
            "latency_ms": latency_ms,
            "response_preview": preview,
            "error": Value::Null,
        })));
    }
    let error = error_from_body(&raw, &api_key);
    Ok(Json(json!({
        "ok": false,
        "provider_id": item.id,
        "provider": item.name,
        "harness": item.harness,
        "wire_api": wire_api,
        "endpoint": endpoint,
        "model": model,
        "http_status": status.as_u16(),
        "latency_ms": latency_ms,
        "response_preview": Value::Null,
        "error": error,
    })))
}
