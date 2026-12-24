use super::{WireRequest, stream_once};
use crate::engine::Cancel;
use crate::types::{HarnessError, StreamEvent, TurnReply};
use rand::Rng;
use reqwest::{Client, header::HeaderMap};
use std::time::{Duration, SystemTime};

pub fn classify_http(status: u16, message: String, retry_after: Option<Duration>) -> HarnessError {
    match status {
        401 | 403 => HarnessError::Auth { status, message },
        429 => HarnessError::RateLimited {
            status,
            message,
            retry_after,
        },
        400 | 404 | 413 | 422 => HarnessError::BadRequest { status, message },
        500 | 502 | 503 | 504 | 529 => HarnessError::Transient {
            status: Some(status),
            message,
        },
        _ if status >= 500 => HarnessError::Transient {
            status: Some(status),
            message,
        },
        _ => HarnessError::BadRequest { status, message },
    }
}

pub fn parse_retry_after(headers: &HeaderMap) -> Option<Duration> {
    let raw = headers.get("retry-after")?.to_str().ok()?.trim();
    parse_retry_value(raw, SystemTime::now())
}

pub fn parse_retry_value(raw: &str, now: SystemTime) -> Option<Duration> {
    if let Ok(secs) = raw.parse::<f64>()
        && secs.is_finite()
        && secs >= 0.0
    {
        return Some(Duration::from_secs_f64(secs.min(300.0)));
    }
    let target = httpdate::parse_http_date(raw).ok()?;
    let delta = target.duration_since(now).unwrap_or(Duration::ZERO);
    Some(delta.min(Duration::from_secs(300)))
}

pub fn backoff_delay(attempt: u32, retry_after: Option<Duration>) -> Duration {
    if let Some(delay) = retry_after {
        return delay;
    }
    let exp = 2u64.saturating_pow(attempt.saturating_sub(1).min(6));
    let base_ms = 250u64.saturating_mul(exp).min(15_000);
    let jitter_ms = rand::rng().random_range(0..=(base_ms / 4).max(1));
    Duration::from_millis(base_ms.saturating_add(jitter_ms))
}

pub async fn stream_with_retry(
    client: &Client,
    req: &WireRequest<'_>,
    max_retries: u32,
    stall_timeout: Duration,
    cancel: &Cancel,
    mut on_event: impl FnMut(StreamEvent),
    mut on_retry: impl FnMut(u32, String),
) -> Result<TurnReply, HarnessError> {
    let mut attempt = 0u32;
    loop {
        if cancel.is_cancelled() {
            return Err(HarnessError::Cancelled);
        }
        let outcome = stream_once(client, req, stall_timeout, cancel, &mut on_event).await;
        let err = match outcome {
            Ok(reply) => return Ok(reply),
            Err(err) => err,
        };
        if !err.is_retryable() || attempt >= max_retries {
            return Err(err);
        }
        attempt += 1;
        let retry_after = match &err {
            HarnessError::RateLimited { retry_after, .. } => *retry_after,
            _ => None,
        };
        on_retry(attempt, err.to_string());
        on_event(StreamEvent::Heartbeat);
        let delay = backoff_delay(attempt, retry_after);
        if !cancel.sleep(delay).await {
            return Err(HarnessError::Cancelled);
        }
    }
}
