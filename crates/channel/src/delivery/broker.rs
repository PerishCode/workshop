use super::{FeishuCredentials, FeishuDelivery, TenantTokenCache, office::read_bounded};
use crate::{ChannelError, Result, vault::ChannelVault};
use std::{
    collections::{HashMap, VecDeque},
    fmt,
    sync::Arc,
    time::{Duration, Instant},
};
use time::OffsetDateTime;
use tokio::sync::Mutex;
use uuid::Uuid;
use workshop_core::{
    BrokerAudit, BrokerDecision, BrokerMethod, BrokerRequest, BrokerResponse, BrokerRule,
    CapabilityScope, ChannelId, HostRole, evaluate_broker_request, normalize_broker_path,
    redact_channel_text as redact_text, validate_broker_idempotency, validate_broker_query,
};
pub use workshop_core::{BrokerPolicy, default_broker_rules};
use zeroize::Zeroizing;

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
struct CachedReceipt {
    method: BrokerMethod,
    path: String,
    response: BrokerResponse,
    stored_at: Instant,
}

#[derive(Default)]
struct BrokerState {
    windows: HashMap<ChannelId, VecDeque<Instant>>,
    receipts: HashMap<(ChannelId, String), CachedReceipt>,
    audits: VecDeque<BrokerAudit>,
}

struct Approved {
    domain: String,
    scope: String,
    is_write: bool,
    path: String,
}

#[derive(Clone)]
pub struct CapabilityBroker {
    vault: ChannelVault,
    tokens: TenantTokenCache,
    rules: Arc<Vec<BrokerRule>>,
    config: BrokerConfig,
    state: Arc<Mutex<BrokerState>>,
}
impl fmt::Debug for CapabilityBroker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CapabilityBroker")
            .field("rule_count", &self.rules.len())
            .field("rate_limit", &self.config.rate_limit)
            .finish_non_exhaustive()
    }
}

impl CapabilityBroker {
    pub fn new(vault: ChannelVault, tokens: TenantTokenCache) -> Self {
        Self::with_config(vault, tokens, BrokerConfig::default())
    }
    pub fn with_config(
        vault: ChannelVault,
        tokens: TenantTokenCache,
        config: BrokerConfig,
    ) -> Self {
        Self {
            vault,
            tokens,
            rules: Arc::new(default_broker_rules()),
            config,
            state: Arc::new(Mutex::new(BrokerState::default())),
        }
    }
    pub fn from_delivery(delivery: &FeishuDelivery, config: BrokerConfig) -> Self {
        Self::with_config(delivery.vault().clone(), delivery.tokens().clone(), config)
    }
    pub fn rules(&self) -> &[BrokerRule] {
        &self.rules
    }
    pub fn evaluate(&self, req: &BrokerRequest, policy: &BrokerPolicy) -> BrokerDecision {
        evaluate_broker_request(&self.rules, req, policy)
    }

    pub async fn execute(
        &self,
        creds: &FeishuCredentials,
        req: &BrokerRequest,
        policy: &BrokerPolicy,
    ) -> Result<BrokerResponse> {
        let cid = creds.credential.channel_id;
        let call = self.check_request(cid, req, policy).await?;
        let idem = self.check_idem(cid, req, &call).await?;
        if let Some(ref key) = idem {
            if let Some(hit) = self
                .lookup_receipt(cid, key, req.method, &call.path)
                .await?
            {
                return Ok(hit);
            }
        }
        if !self.acquire_rate_slot(cid).await {
            let reason = "broker rate limit exceeded";
            self.record_denied(cid, req, &call.domain, &call.scope, reason)
                .await;
            return Err(ChannelError::CapabilityDenied(reason.into()));
        }
        self.dispatch(creds, req, call, idem).await
    }

    pub async fn audits(&self) -> Vec<BrokerAudit> {
        self.state.lock().await.audits.iter().cloned().collect()
    }
    pub async fn audits_for(&self, channel_id: ChannelId) -> Vec<BrokerAudit> {
        self.state
            .lock()
            .await
            .audits
            .iter()
            .filter(|a| a.channel_id == channel_id)
            .cloned()
            .collect()
    }

    async fn check_request(
        &self,
        cid: ChannelId,
        req: &BrokerRequest,
        policy: &BrokerPolicy,
    ) -> Result<Approved> {
        let syntax =
            normalize_broker_path(&req.path).and_then(|_| validate_broker_query(&req.query));
        if let Err(reason) = syntax {
            self.record_denied(cid, req, "invalid", "", &reason).await;
            return Err(ChannelError::Protocol(reason));
        }
        match self.evaluate(req, policy) {
            BrokerDecision::Allow {
                domain,
                scope,
                is_write,
                normalized_path,
            } => Ok(Approved {
                domain,
                scope,
                is_write,
                path: normalized_path,
            }),
            BrokerDecision::Deny { reason } => {
                self.record_denied(cid, req, "denied", "", &reason).await;
                Err(ChannelError::CapabilityDenied(reason))
            }
        }
    }

    async fn check_idem(
        &self,
        cid: ChannelId,
        req: &BrokerRequest,
        call: &Approved,
    ) -> Result<Option<String>> {
        if !call.is_write {
            return Ok(None);
        }
        let res = validate_broker_idempotency(req.idempotency_key.as_deref());
        let Err(reason) = res else {
            return Ok(res.ok());
        };
        self.record_denied(cid, req, &call.domain, &call.scope, &reason)
            .await;
        Err(ChannelError::Protocol(reason))
    }

    async fn dispatch(
        &self,
        creds: &FeishuCredentials,
        req: &BrokerRequest,
        call: Approved,
        idem: Option<String>,
    ) -> Result<BrokerResponse> {
        let cid = creds.credential.channel_id;
        let scope = CapabilityScope::Delivery;
        let secret = self
            .vault
            .resolve_bot(HostRole::Delivery, &creds.credential, scope)?;
        let base = creds.base_url();
        let app_secret = Zeroizing::new(secret.app_secret.clone());
        let ver = creds.credential.generation;
        let token = self.tokens.get_or_refresh(cid, ver, base, &secret).await?;
        drop(secret);
        let secrets = [token.as_str(), app_secret.as_str()];
        let receipt_id = format!("brk_{}", Uuid::now_v7());
        let out = self
            .send_upstream(base, &call.path, token.as_str(), req, &secrets)
            .await;
        let Ok((status, body)) = out else {
            let (status, reason) = out.unwrap_err();
            let clean = redact_text(&reason, &secrets);
            let audit = make_audit(
                receipt_id,
                cid,
                req.method,
                &call,
                status,
                Some(clean.clone()),
            );
            self.record_audit(audit).await;
            return Err(ChannelError::Protocol(clean));
        };
        self.finish_ok(cid, req, call, idem, receipt_id, status, body, &secrets)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn finish_ok(
        &self,
        cid: ChannelId,
        req: &BrokerRequest,
        call: Approved,
        idem: Option<String>,
        receipt_id: String,
        status: u16,
        body: serde_json::Value,
        secrets: &[&str],
    ) -> Result<BrokerResponse> {
        let raw = format!(
            "{} {} -> http {} (domain={}, scope={})",
            req.method.as_str(),
            call.path,
            status,
            call.domain,
            call.scope
        );
        let resp = BrokerResponse {
            status,
            body,
            receipt_id: receipt_id.clone(),
            domain: call.domain.clone(),
            scope: call.scope.clone(),
            is_write: call.is_write,
            redacted_summary: redact_text(&raw, secrets),
        };
        let audit = make_audit(receipt_id, cid, req.method, &call, Some(status), None);
        self.record_audit(audit).await;
        if let Some(key) = idem {
            self.store_receipt(cid, key, req.method, call.path, resp.clone())
                .await;
        }
        Ok(resp)
    }

    async fn send_upstream(
        &self,
        base: &str,
        path: &str,
        token: &str,
        req: &BrokerRequest,
        secrets: &[&str],
    ) -> std::result::Result<(u16, serde_json::Value), (Option<u16>, String)> {
        let url = format!("{base}{path}");
        let mut b = self
            .tokens
            .http()
            .request(to_reqwest(req.method), url)
            .bearer_auth(token);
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

    async fn lookup_receipt(
        &self,
        cid: ChannelId,
        key: &str,
        method: BrokerMethod,
        path: &str,
    ) -> Result<Option<BrokerResponse>> {
        let mut g = self.state.lock().await;
        let now = Instant::now();
        g.receipts
            .retain(|_, v| now.duration_since(v.stored_at) < IDEMPOTENCY_TTL);
        let Some(entry) = g.receipts.get(&(cid, key.to_string())) else {
            return Ok(None);
        };
        if entry.method != method || entry.path != path {
            let msg = "idempotency_key already used for a different request";
            return Err(ChannelError::Protocol(msg.into()));
        }
        Ok(Some(entry.response.clone()))
    }

    async fn store_receipt(
        &self,
        cid: ChannelId,
        key: String,
        method: BrokerMethod,
        path: String,
        response: BrokerResponse,
    ) {
        let mut g = self.state.lock().await;
        if g.receipts.len() >= self.config.max_idempotency {
            let now = Instant::now();
            g.receipts
                .retain(|_, v| now.duration_since(v.stored_at) < IDEMPOTENCY_TTL);
            if g.receipts.len() >= self.config.max_idempotency {
                g.receipts.clear();
            }
        }
        let rec = CachedReceipt {
            method,
            path,
            response,
            stored_at: Instant::now(),
        };
        g.receipts.insert((cid, key), rec);
    }

    async fn acquire_rate_slot(&self, cid: ChannelId) -> bool {
        let mut g = self.state.lock().await;
        let now = Instant::now();
        let slots = g.windows.entry(cid).or_default();
        while slots
            .front()
            .is_some_and(|t| now.duration_since(*t) >= self.config.rate_window)
        {
            slots.pop_front();
        }
        if slots.len() >= self.config.rate_limit {
            return false;
        }
        slots.push_back(now);
        true
    }

    async fn record_denied(
        &self,
        cid: ChannelId,
        req: &BrokerRequest,
        domain: &str,
        scope: &str,
        reason: &str,
    ) {
        let audit = BrokerAudit {
            receipt_id: format!("brk_{}", Uuid::now_v7()),
            channel_id: cid,
            method: req.method,
            path: redact_text(&req.path, &[]),
            domain: domain.into(),
            scope: scope.into(),
            is_write: req.method.is_write(),
            status: None,
            error: Some(redact_text(reason, &[])),
            at: OffsetDateTime::now_utc(),
        };
        self.record_audit(audit).await;
    }

    async fn record_audit(&self, entry: BrokerAudit) {
        let mut g = self.state.lock().await;
        while g.audits.len() >= self.config.max_audits {
            g.audits.pop_front();
        }
        g.audits.push_back(entry);
    }
}

fn make_audit(
    receipt_id: String,
    channel_id: ChannelId,
    method: BrokerMethod,
    call: &Approved,
    status: Option<u16>,
    error: Option<String>,
) -> BrokerAudit {
    BrokerAudit {
        receipt_id,
        channel_id,
        method,
        path: call.path.clone(),
        domain: call.domain.clone(),
        scope: call.scope.clone(),
        is_write: call.is_write,
        status,
        error,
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
