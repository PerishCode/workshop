use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use lathe::wire::{self, WireRequest, retry};
use lathe::{Cancel, HarnessError, Message, ProviderConfig, WireApi};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};
use tokio::net::TcpListener;

async fn start(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    format!("http://{addr}/v1")
}

#[test]
fn parses_retry_after_seconds_and_http_date() {
    let now = SystemTime::now();
    assert_eq!(
        retry::parse_retry_value("2", now),
        Some(Duration::from_secs(2))
    );
    let future = now + Duration::from_secs(5);
    let formatted = httpdate::fmt_http_date(future);
    let parsed = retry::parse_retry_value(&formatted, now).unwrap();
    assert!(parsed >= Duration::from_secs(3) && parsed <= Duration::from_secs(6));
}

async fn retry_handler(State(count): State<Arc<AtomicUsize>>) -> Response {
    let n = count.fetch_add(1, Ordering::SeqCst) + 1;
    if n == 1 {
        let mut headers = HeaderMap::new();
        headers.insert("retry-after", "0".parse().unwrap());
        return (
            StatusCode::TOO_MANY_REQUESTS,
            headers,
            "{\"error\":{\"message\":\"rate limited\"}}",
        )
            .into_response();
    }
    if n == 2 {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "{\"error\":{\"message\":\"upstream down\"}}",
        )
            .into_response();
    }
    (
        [(header::CONTENT_TYPE, "text/event-stream")],
        "data: {\"choices\":[{\"delta\":{\"content\":\"recovered\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
    )
        .into_response()
}

#[tokio::test]
async fn retries_429_and_503_then_succeeds() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let app = Router::new()
        .route("/v1/chat/completions", post(retry_handler))
        .with_state(attempts.clone());
    let base = start(app).await;
    let client = wire::build_client(Duration::from_secs(5)).unwrap();
    let provider = ProviderConfig {
        base_url: base,
        wire_api: WireApi::Chat,
        api_key: "sk-key".into(),
    };
    let messages = vec![Message::user("ping")];
    let req = WireRequest {
        provider: &provider,
        model: "m",
        system: "",
        tools: &[],
        messages: &messages,
        max_tokens: 128,
        effort: None,
        session_id: None,
    };
    let mut retries = Vec::new();
    let reply = retry::stream_with_retry(
        &client,
        &req,
        3,
        Duration::from_secs(5),
        &Cancel::new(),
        |_| {},
        |attempt, err| retries.push((attempt, err)),
    )
    .await
    .unwrap();
    assert_eq!(reply.text, "recovered");
    assert_eq!(retries.len(), 2);
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
}

async fn fast_fail_handler(State(count): State<Arc<AtomicUsize>>) -> Response {
    let n = count.fetch_add(1, Ordering::SeqCst) + 1;
    if n == 1 {
        return (
            StatusCode::UNAUTHORIZED,
            "{\"error\":{\"message\":\"invalid key\"}}",
        )
            .into_response();
    }
    (
        StatusCode::BAD_REQUEST,
        "{\"error\":{\"message\":\"bad payload\"}}",
    )
        .into_response()
}

#[tokio::test]
async fn fails_fast_on_401_and_400() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let app = Router::new()
        .route("/v1/chat/completions", post(fast_fail_handler))
        .with_state(attempts.clone());
    let base = start(app).await;
    let client = wire::build_client(Duration::from_secs(5)).unwrap();
    let provider = ProviderConfig {
        base_url: base,
        wire_api: WireApi::Chat,
        api_key: "bad".into(),
    };
    let messages = vec![Message::user("ping")];
    let req = WireRequest {
        provider: &provider,
        model: "m",
        system: "",
        tools: &[],
        messages: &messages,
        max_tokens: 128,
        effort: None,
        session_id: None,
    };
    let err1 = retry::stream_with_retry(
        &client,
        &req,
        3,
        Duration::from_secs(5),
        &Cancel::new(),
        |_| {},
        |_, _| panic!("must not retry 401"),
    )
    .await
    .unwrap_err();
    assert!(matches!(err1, HarnessError::Auth { status: 401, .. }));
    let err2 = retry::stream_with_retry(
        &client,
        &req,
        3,
        Duration::from_secs(5),
        &Cancel::new(),
        |_| {},
        |_, _| panic!("must not retry 400"),
    )
    .await
    .unwrap_err();
    assert!(matches!(err2, HarnessError::BadRequest { status: 400, .. }));
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn cancel_aborts_in_flight_stream_immediately() {
    let app = Router::new().route(
        "/v1/chat/completions",
        post(|| async move {
            tokio::time::sleep(Duration::from_secs(10)).await;
            Response::new(axum::body::Body::empty())
        }),
    );
    let base = start(app).await;
    let client = wire::build_client(Duration::from_secs(10)).unwrap();
    let provider = ProviderConfig {
        base_url: base,
        wire_api: WireApi::Chat,
        api_key: "k".into(),
    };
    let messages = vec![Message::user("wait")];
    let req = WireRequest {
        provider: &provider,
        model: "m",
        system: "",
        tools: &[],
        messages: &messages,
        max_tokens: 128,
        effort: None,
        session_id: None,
    };
    let cancel = Cancel::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(80)).await;
        trigger.trigger();
    });
    let start_at = std::time::Instant::now();
    let err = retry::stream_with_retry(
        &client,
        &req,
        3,
        Duration::from_secs(10),
        &cancel,
        |_| {},
        |_, _| {},
    )
    .await
    .unwrap_err();
    assert!(matches!(err, HarnessError::Cancelled));
    assert!(start_at.elapsed() < Duration::from_secs(2));
}
