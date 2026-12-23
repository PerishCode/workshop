mod http;
#[cfg(test)]
mod tests;

use super::{FeishuCredentials, FeishuDelivery, TenantTokenCache, office::resolve_actor_token};
use crate::{ChannelError, Result, vault::ChannelVault};
pub use http::{
    BrokerActorCtx, BrokerConfig, DEFAULT_RATE_LIMIT, DEFAULT_RATE_WINDOW,
    MAX_BROKER_RESPONSE_BYTES,
};
use http::{BrokerState, elapsed_ms, make_audit, redact_text, send_upstream};
use std::{fmt, sync::Arc, time::Instant};
use time::OffsetDateTime;
use tokio::sync::Mutex;
use uuid::Uuid;
use workshop_core::{
    ActorKind, BrokerAudit, BrokerDecision, BrokerMethod, BrokerRequest, BrokerResponse,
    BrokerRule, CapabilityScope, ChannelId, evaluate_broker_request, is_broker_hard_blocked,
    normalize_broker_path, validate_broker_idempotency, validate_broker_query,
};
pub use workshop_core::{BrokerPolicy, default_broker_rules};

pub(super) struct Approved {
    pub domain: String,
    pub scope: String,
    pub is_write: bool,
    pub path: String,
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
        self.execute_with_actor(creds, req, policy, &BrokerActorCtx::default())
            .await
    }

    pub async fn execute_with_actor(
        &self,
        creds: &FeishuCredentials,
        req: &BrokerRequest,
        policy: &BrokerPolicy,
        ctx: &BrokerActorCtx,
    ) -> Result<BrokerResponse> {
        self.execute_audited(creds, req, policy, ctx).await.0
    }

    pub async fn execute_audited(
        &self,
        creds: &FeishuCredentials,
        req: &BrokerRequest,
        policy: &BrokerPolicy,
        ctx: &BrokerActorCtx,
    ) -> (Result<BrokerResponse>, Option<BrokerAudit>) {
        let start = Instant::now();
        let cid = creds.credential.channel_id;
        let call = match self.check_request(cid, req, policy, ctx, start).await {
            Ok(c) => c,
            Err((err, audit)) => return (Err(err), Some(audit)),
        };
        let idem = match self.check_idem(cid, req, &call, ctx, start).await {
            Ok(v) => v,
            Err((err, audit)) => return (Err(err), Some(audit)),
        };
        if let Some(ref key) = idem {
            match self.check_receipt(cid, key, req, &call, ctx, start).await {
                Ok(Some(resp)) => return (Ok(resp), None),
                Ok(None) => {}
                Err((err, audit)) => return (Err(err), Some(audit)),
            }
        }
        if !self.acquire_rate_slot(cid).await {
            let reason = "broker rate limit exceeded";
            let (d, s) = (call.domain.as_str(), call.scope.as_str());
            let audit = self
                .deny(cid, req, d, s, reason, "rate_limited", ctx, start)
                .await;
            return (
                Err(ChannelError::CapabilityDenied(reason.into())),
                Some(audit),
            );
        }
        self.dispatch(creds, req, call, idem, ctx, start).await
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
        ctx: &BrokerActorCtx,
        start: Instant,
    ) -> std::result::Result<Approved, (ChannelError, BrokerAudit)> {
        let syntax =
            normalize_broker_path(&req.path).and_then(|_| validate_broker_query(&req.query));
        if let Err(reason) = syntax {
            let err = ChannelError::Protocol(reason.clone());
            let code = "invalid_request";
            let audit = self
                .deny(cid, req, "invalid", "", &reason, code, ctx, start)
                .await;
            return Err((err, audit));
        }
        let decision = self.evaluate(req, policy);
        let BrokerDecision::Deny { reason } = decision else {
            let BrokerDecision::Allow {
                domain,
                scope,
                is_write,
                normalized_path: path,
            } = decision
            else {
                unreachable!()
            };
            return Ok(Approved {
                domain,
                scope,
                is_write,
                path,
            });
        };
        let blocked = normalize_broker_path(&req.path)
            .ok()
            .is_some_and(|p| is_broker_hard_blocked(&p));
        let code = if blocked {
            "hard_blocked"
        } else {
            "policy_denied"
        };
        let audit = self
            .deny(cid, req, "denied", "", &reason, code, ctx, start)
            .await;
        Err((ChannelError::CapabilityDenied(reason), audit))
    }

    async fn check_idem(
        &self,
        cid: ChannelId,
        req: &BrokerRequest,
        call: &Approved,
        ctx: &BrokerActorCtx,
        start: Instant,
    ) -> std::result::Result<Option<String>, (ChannelError, BrokerAudit)> {
        if !call.is_write {
            return Ok(None);
        }
        let res = validate_broker_idempotency(req.idempotency_key.as_deref());
        let Err(reason) = res else {
            return Ok(res.ok());
        };
        let audit = self
            .deny(
                cid,
                req,
                &call.domain,
                &call.scope,
                &reason,
                "invalid_idempotency",
                ctx,
                start,
            )
            .await;
        Err((ChannelError::Protocol(reason), audit))
    }

    async fn dispatch(
        &self,
        creds: &FeishuCredentials,
        req: &BrokerRequest,
        call: Approved,
        idem: Option<String>,
        ctx: &BrokerActorCtx,
        start: Instant,
    ) -> (Result<BrokerResponse>, Option<BrokerAudit>) {
        let cid = creds.credential.channel_id;
        let cap_scope = if ctx.actor == ActorKind::User {
            if call.is_write {
                CapabilityScope::UserWrite
            } else {
                CapabilityScope::UserRead
            }
        } else {
            CapabilityScope::Delivery
        };
        let user_handle = ctx.user_handle.as_ref().or(creds.user_handle.as_ref());
        let tok_res = resolve_actor_token(
            &self.vault,
            &self.tokens,
            creds,
            ctx.actor,
            cap_scope,
            user_handle,
            Some(&call.scope),
        )
        .await;
        let (token, app_secret) = match tok_res {
            Ok(pair) => pair,
            Err(err) => {
                let reason = redact_text(&err.to_string(), &[]);
                let (d, s) = (call.domain.as_str(), call.scope.as_str());
                let a = self.deny(cid, req, d, s, &reason, "auth_denied", ctx, start);
                return (Err(err), Some(a.await));
            }
        };
        let secrets = [token.as_str(), app_secret.as_str()];
        let receipt_id = format!("brk_{}", Uuid::now_v7());
        let out = send_upstream(
            self.tokens.http(),
            creds.base_url(),
            &call.path,
            token.as_str(),
            req,
            &secrets,
        )
        .await;
        let Ok((status, body)) = out else {
            let (status, reason) = out.unwrap_err();
            let clean = redact_text(&reason, &secrets);
            let audit = make_audit(
                receipt_id,
                cid,
                ctx,
                req.method,
                &call,
                true,
                status,
                Some(clean.clone()),
                Some("upstream_error".into()),
                elapsed_ms(start),
            );
            self.record_audit(audit.clone()).await;
            return (Err(ChannelError::Protocol(clean)), Some(audit));
        };
        self.finish_ok(
            cid, req, call, idem, receipt_id, status, body, &secrets, ctx, start,
        )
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
        ctx: &BrokerActorCtx,
        start: Instant,
    ) -> (Result<BrokerResponse>, Option<BrokerAudit>) {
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
        let audit = make_audit(
            receipt_id,
            cid,
            ctx,
            req.method,
            &call,
            true,
            Some(status),
            None,
            None,
            elapsed_ms(start),
        );
        self.record_audit(audit.clone()).await;
        if let Some(key) = idem {
            self.store_receipt(cid, key, req.method, call.path, resp.clone())
                .await;
        }
        (Ok(resp), Some(audit))
    }

    async fn check_receipt(
        &self,
        cid: ChannelId,
        key: &str,
        req: &BrokerRequest,
        call: &Approved,
        ctx: &BrokerActorCtx,
        start: Instant,
    ) -> std::result::Result<Option<BrokerResponse>, (ChannelError, BrokerAudit)> {
        let res = self.lookup_receipt(cid, key, req.method, &call.path).await;
        let Err(err) = res else {
            return Ok(res.ok().flatten());
        };
        let msg = err.to_string();
        let audit = self
            .deny(
                cid,
                req,
                &call.domain,
                &call.scope,
                &msg,
                "idempotency_conflict",
                ctx,
                start,
            )
            .await;
        Err((err, audit))
    }

    async fn lookup_receipt(
        &self,
        cid: ChannelId,
        key: &str,
        method: BrokerMethod,
        path: &str,
    ) -> Result<Option<BrokerResponse>> {
        self.state.lock().await.lookup(cid, key, method, path)
    }

    async fn store_receipt(
        &self,
        cid: ChannelId,
        key: String,
        method: BrokerMethod,
        path: String,
        response: BrokerResponse,
    ) {
        self.state.lock().await.store(
            cid,
            key,
            method,
            path,
            response,
            self.config.max_idempotency,
        );
    }

    async fn acquire_rate_slot(&self, cid: ChannelId) -> bool {
        self.state
            .lock()
            .await
            .acquire_slot(cid, self.config.rate_limit, self.config.rate_window)
    }

    #[allow(clippy::too_many_arguments)]
    async fn deny(
        &self,
        cid: ChannelId,
        req: &BrokerRequest,
        domain: &str,
        scope: &str,
        reason: &str,
        error_code: &str,
        ctx: &BrokerActorCtx,
        start: Instant,
    ) -> BrokerAudit {
        let audit = BrokerAudit {
            receipt_id: format!("brk_{}", Uuid::now_v7()),
            channel_id: cid,
            actor_kind: ctx.actor,
            delegated_by: ctx.delegated_by.clone(),
            method: req.method,
            path: redact_text(&req.path, &[]),
            domain: domain.into(),
            scope: scope.into(),
            is_write: req.method.is_write(),
            allowed: false,
            status: None,
            error: Some(redact_text(reason, &[])),
            error_code: Some(error_code.into()),
            duration_ms: elapsed_ms(start),
            at: OffsetDateTime::now_utc(),
        };
        self.record_audit(audit.clone()).await;
        audit
    }

    async fn record_audit(&self, entry: BrokerAudit) {
        let mut g = self.state.lock().await;
        while g.audits.len() >= self.config.max_audits {
            g.audits.pop_front();
        }
        g.audits.push_back(entry);
    }
}
