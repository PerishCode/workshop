use super::Approved;
use crate::{ChannelError, Result, delivery::office::read_bounded};
use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};
use time::OffsetDateTime;
pub(super) use workshop_core::redact_channel_text as redact_text;
use workshop_core::{
    ActorKind, BrokerAudit, BrokerMethod, BrokerRequest, BrokerResponse, ChannelId,
    CredentialHandle,
};

pub const DEFAULT_RATE_LIMIT: usize = 60;
pub const DEFAULT_RATE_WINDOW: Duration = Duration::from_secs(60);
pub const MAX_BROKER_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
const IDEMPOTENCY_TTL: Duration = Duration::from_secs(900);

const SENSITIVE_KEYS: &[&str] = &[
    "authorization",
    "tenant_access_token",
    "app_secret",
    "user_access_token",
    "refresh_token",
    "access_token",
];

#[derive(Clone, Debug)]
pub struct BrokerActorCtx {
    pub actor: ActorKind,
    pub user_handle: Option<CredentialHandle>,
    pub delegated_by: Option<String>,
}

impl Default for BrokerActorCtx {
    fn default() -> Self {
        Self {
            actor: ActorKind::Bot,
            user_handle: None,
            delegated_by: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BrokerConfig {
    pub rate_limit: usize,
    pub rate_window: Duration,
    pub max_audits: usize,
    pub max_idempotency: usize,
}

impl Default for BrokerConfig {
    fn default() -> Self {
        Self {
            rate_limit: DEFAULT_RATE_LIMIT,
            rate_window: DEFAULT_RATE_WINDOW,
            max_audits: 1000,
            max_idempotency: 1024,
        }
    }
}

#[derive(Clone)]
pub(super) struct CachedReceipt {
    method: BrokerMethod,
    path: String,
    response: BrokerResponse,
    stored_at: Instant,
}

#[derive(Default)]
pub(super) struct BrokerState {
    pub windows: HashMap<ChannelId, VecDeque<Instant>>,
    pub receipts: HashMap<(ChannelId, String), CachedReceipt>,
    pub audits: VecDeque<BrokerAudit>,
}

impl BrokerState {
    pub fn lookup(
        &mut self,
        cid: ChannelId,
        key: &str,
        method: BrokerMethod,
        path: &str,
    ) -> Result<Option<BrokerResponse>> {
        let now = Instant::now();
        self.receipts
            .retain(|_, v| now.duration_since(v.stored_at) < IDEMPOTENCY_TTL);
        let Some(entry) = self.receipts.get(&(cid, key.to_string())) else {
            return Ok(None);
        };
        if entry.method != method || entry.path != path {
            let msg = "idempotency_key already used for a different request";
            return Err(ChannelError::Protocol(msg.into()));
        }
        Ok(Some(entry.response.clone()))
    }

    pub fn store(
        &mut self,
        cid: ChannelId,
        key: String,
        method: BrokerMethod,
        path: String,
        response: BrokerResponse,
        max_idempotency: usize,
    ) {
        if self.receipts.len() >= max_idempotency {
            let now = Instant::now();
            self.receipts
                .retain(|_, v| now.duration_since(v.stored_at) < IDEMPOTENCY_TTL);
            if self.receipts.len() >= max_idempotency {
                self.receipts.clear();
            }
        }
        self.receipts.insert(
            (cid, key),
            CachedReceipt {
                method,
                path,
                response,
                stored_at: Instant::now(),
            },
        );
    }

    pub fn acquire_slot(&mut self, cid: ChannelId, limit: usize, window: Duration) -> bool {
        let now = Instant::now();
        let slots = self.windows.entry(cid).or_default();
        while slots
            .front()
            .is_some_and(|t| now.duration_since(*t) >= window)
        {
            slots.pop_front();
        }
        if slots.len() >= limit {
            return false;
        }
        slots.push_back(now);
        true
    }
}

pub(super) async fn send_upstream(
    http: &reqwest::Client,
    base: &str,
    path: &str,
    token: &str,
    req: &BrokerRequest,
    secrets: &[&str],
) -> std::result::Result<(u16, serde_json::Value), (Option<u16>, String)> {
    let url = format!("{base}{path}");
    let mut b = http.request(to_reqwest(req.method), url).bearer_auth(token);
    if !req.query.is_empty() {
        b = b.query(&req.query);
    }
    if let Some(body) = req.body.as_ref().filter(|_| req.method.is_write()) {
        b = b.json(body);
    }
    let resp = b
        .send()
        .await
        .map_err(|e| (None, redact_text(&e.to_string(), secrets)))?;
    let status = resp.status();
    let code_num = status.as_u16();
    let bytes = read_bounded(resp, MAX_BROKER_RESPONSE_BYTES)
        .await
        .map_err(|e| (Some(code_num), e.to_string()))?;
    let mut parsed = match serde_json::from_slice::<serde_json::Value>(&bytes) {
        Ok(v) => v,
        Err(_) if status.is_success() => {
            serde_json::json!({ "non_json": true, "byte_len": bytes.len() })
        }
        Err(_) => return Err((Some(code_num), format!("upstream http {code_num}"))),
    };
    scrub_json(&mut parsed, secrets);
    let api_code = parsed.get("code").and_then(|v| v.as_i64());
    if !status.is_success() || api_code.is_some_and(|c| c != 0) {
        let msg = parsed
            .get("msg")
            .and_then(|v| v.as_str())
            .unwrap_or("feishu broker error");
        let label = api_code.map_or_else(
            || format!("upstream http {code_num}"),
            |c| format!("feishu api {c}"),
        );
        return Err((Some(code_num), format!("{label}: {msg}")));
    }
    Ok((code_num, parsed))
}

pub(super) fn elapsed_ms(start: Instant) -> u64 {
    start.elapsed().as_millis().min(u64::MAX as u128) as u64
}

#[allow(clippy::too_many_arguments)]
pub(super) fn make_audit(
    receipt_id: String,
    channel_id: ChannelId,
    ctx: &BrokerActorCtx,
    method: BrokerMethod,
    call: &Approved,
    allowed: bool,
    status: Option<u16>,
    error: Option<String>,
    error_code: Option<String>,
    duration_ms: u64,
) -> BrokerAudit {
    BrokerAudit {
        receipt_id,
        channel_id,
        actor_kind: ctx.actor,
        delegated_by: ctx.delegated_by.clone(),
        method,
        path: call.path.clone(),
        domain: call.domain.clone(),
        scope: call.scope.clone(),
        is_write: call.is_write,
        allowed,
        status,
        error,
        error_code,
        duration_ms,
        at: OffsetDateTime::now_utc(),
    }
}

fn to_reqwest(method: BrokerMethod) -> reqwest::Method {
    match method {
        BrokerMethod::Get => reqwest::Method::GET,
        BrokerMethod::Post => reqwest::Method::POST,
        BrokerMethod::Put => reqwest::Method::PUT,
        BrokerMethod::Patch => reqwest::Method::PATCH,
        BrokerMethod::Delete => reqwest::Method::DELETE,
    }
}

fn scrub_json(value: &mut serde_json::Value, secrets: &[&str]) {
    match value {
        serde_json::Value::String(text) => {
            for s in secrets.iter().filter(|s| !s.is_empty()) {
                *text = text.replace(s, "[redacted]");
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(|v| scrub_json(v, secrets)),
        serde_json::Value::Object(map) => scrub_object(map, secrets),
        _ => {}
    }
}

fn scrub_object(map: &mut serde_json::Map<String, serde_json::Value>, secrets: &[&str]) {
    for (k, v) in map.iter_mut() {
        if SENSITIVE_KEYS.iter().any(|s| k.eq_ignore_ascii_case(s)) {
            *v = serde_json::Value::String("[redacted]".into());
        } else {
            scrub_json(v, secrets);
        }
    }
}
