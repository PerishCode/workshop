use super::vault;
use crate::{Api, App, Failure};
use axum::http::StatusCode;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex as StdMutex, OnceLock},
};
use time::OffsetDateTime;
use workshop_channel::{
    BotSecret, BrokerActorCtx, BrokerPolicy, CapabilityBroker, ChannelError, ChannelVault,
    FeishuCredentials, OfficeClient, TenantTokenCache, build_http_client,
};
use workshop_core::{
    ActorKind, BrokerAudit, BrokerRequest, BrokerResponse, BrokerRule, CapabilityScope, Channel,
    CredentialHandle, HARD_BLOCKED_PREFIXES, OfficeAction, normalize_broker_path,
    redact_channel_text,
};

pub(crate) const HARD_BLOCKED: &[&str] = HARD_BLOCKED_PREFIXES;

struct Runtime {
    office: OfficeClient,
    broker: CapabilityBroker,
}

type RuntimeMap = HashMap<PathBuf, Arc<Runtime>>;

static RUNTIMES: OnceLock<StdMutex<RuntimeMap>> = OnceLock::new();

fn runtime(dir: &Path) -> Api<Arc<Runtime>> {
    let key = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let map = RUNTIMES.get_or_init(|| StdMutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.get(&key) {
        return Ok(existing.clone());
    }
    let http = build_http_client().map_err(|_| {
        Failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "http client unavailable".into(),
        )
    })?;
    let vault = ChannelVault::from_state_dir(&key);
    let tokens = TenantTokenCache::new(http);
    let created = Arc::new(Runtime {
        office: OfficeClient::new(vault.clone(), tokens.clone()),
        broker: CapabilityBroker::new(vault, tokens),
    });
    guard.insert(key, created.clone());
    Ok(created)
}

fn secret(value: &serde_json::Value) -> Option<BotSecret> {
    Some(BotSecret {
        app_id: value.get("app_id")?.as_str()?.into(),
        app_secret: value.get("app_secret")?.as_str()?.into(),
        encrypt_key: None,
        verification_token: None,
    })
}

async fn delivery_handle(app: &App, channel: &Channel) -> Api<CredentialHandle> {
    if let Some(handle) = vault::issue_delivery_handle(&app.config.dir, channel.id)? {
        return Ok(handle);
    }
    let db = app.db.lock().await;
    let (ct, nonce, _) = db.get_channel_secret(channel.id)?.ok_or(Failure(
        StatusCode::FORBIDDEN,
        "channel credentials required".into(),
    ))?;
    let value = vault::open(&app.config.dir, channel.id, &ct, &nonce)?;
    let bot = secret(&value).ok_or(Failure(
        StatusCode::FORBIDDEN,
        "channel credentials required".into(),
    ))?;
    drop(db);
    vault::ensure_delivery_handle(&app.config.dir, channel.id, &bot)
}

fn issue_user_handle(
    dir: &Path,
    channel: &Channel,
    scope: CapabilityScope,
) -> Option<CredentialHandle> {
    let v = ChannelVault::from_state_dir(dir);
    let slot = ActorKind::User.default_slot();
    v.actor_slot_info(channel.id, ActorKind::User, slot)
        .ok()
        .flatten()?;
    v.issue_handle(channel.id, ActorKind::User, slot, scope, 300)
        .ok()
}

fn api_base() -> Option<String> {
    std::env::var("WORKSHOP_FEISHU_API_BASE")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

async fn credentials(
    app: &App,
    channel: &Channel,
    user_handle: Option<CredentialHandle>,
) -> Api<FeishuCredentials> {
    let handle = delivery_handle(app, channel).await?;
    let mut creds = match api_base() {
        Some(base) => FeishuCredentials::with_api_base(handle, base),
        None => FeishuCredentials::new(handle),
    };
    if let Some(uh) = user_handle {
        creds = creds.with_user_handle(uh);
    }
    Ok(creds)
}

fn is_client_protocol(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    if low.starts_with("invalid json after http") {
        return false;
    }
    [
        "invalid ",
        "must not be empty",
        "exceeds 20 mib",
        "forbidden characters",
        "encoded traversal",
        "broker path must start",
        "requires idempotency_key",
        "idempotency_key",
    ]
    .iter()
    .any(|p| low.contains(p))
}

fn map_error(err: ChannelError) -> Failure {
    match err {
        ChannelError::CapabilityDenied(msg)
        | ChannelError::Permission(msg)
        | ChannelError::Auth(msg) => Failure(StatusCode::FORBIDDEN, redact_channel_text(&msg, &[])),
        ChannelError::SecretProjectionForbidden(_) => {
            Failure(StatusCode::FORBIDDEN, "secret projection forbidden".into())
        }
        ChannelError::Protocol(msg) => {
            let status = if is_client_protocol(&msg) {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::BAD_GATEWAY
            };
            Failure(status, redact_channel_text(&msg, &[]))
        }
        ChannelError::Http(_) => Failure(StatusCode::BAD_GATEWAY, "upstream request failed".into()),
        other => Failure(
            StatusCode::BAD_GATEWAY,
            redact_channel_text(&other.to_string(), &[]),
        ),
    }
}

pub(crate) fn broker_rules(app: &App) -> Api<Vec<BrokerRule>> {
    Ok(runtime(&app.config.dir)?.broker.rules().to_vec())
}

pub(crate) async fn execute_office(
    app: &App,
    channel: &Channel,
    action: &OfficeAction,
    actor: ActorKind,
) -> Api<serde_json::Value> {
    let rt = runtime(&app.config.dir)?;
    let user_handle = if actor == ActorKind::User {
        let scope = if action.is_write() {
            CapabilityScope::UserWrite
        } else {
            CapabilityScope::UserRead
        };
        issue_user_handle(&app.config.dir, channel, scope)
    } else {
        None
    };
    let creds = credentials(app, channel, user_handle).await?;
    rt.office
        .execute_as(&creds, action, actor)
        .await
        .map_err(map_error)
}

pub(crate) async fn execute_broker(
    app: &App,
    channel: &Channel,
    req: &BrokerRequest,
    policy: &BrokerPolicy,
    actor: ActorKind,
    delegated_by: Option<String>,
) -> Api<(BrokerResponse, BrokerAudit)> {
    let rt = runtime(&app.config.dir)?;
    let is_write = req.method.is_write();
    let user_handle = if actor == ActorKind::User {
        let scope = if is_write {
            CapabilityScope::UserWrite
        } else {
            CapabilityScope::UserRead
        };
        issue_user_handle(&app.config.dir, channel, scope)
    } else {
        None
    };
    let creds = credentials(app, channel, user_handle.clone()).await?;
    let ctx = BrokerActorCtx {
        actor,
        user_handle,
        delegated_by: delegated_by.clone(),
    };
    let (res, audit_opt) = rt.broker.execute_audited(&creds, req, policy, &ctx).await;
    if let Some(ref audit) = audit_opt {
        let db = app.db.lock().await;
        let _ = db.record_broker_audit(audit);
    }
    let response = res.map_err(map_error)?;
    let audit =
        audit_opt.unwrap_or_else(|| fallback_audit(channel, req, &response, actor, delegated_by));
    Ok((response, audit))
}

fn fallback_audit(
    channel: &Channel,
    req: &BrokerRequest,
    resp: &BrokerResponse,
    actor_kind: ActorKind,
    delegated_by: Option<String>,
) -> BrokerAudit {
    let path = normalize_broker_path(&req.path).unwrap_or_else(|_| req.path.clone());
    BrokerAudit {
        receipt_id: resp.receipt_id.clone(),
        channel_id: channel.id,
        actor_kind,
        delegated_by,
        method: req.method,
        path,
        domain: resp.domain.clone(),
        scope: resp.scope.clone(),
        is_write: resp.is_write,
        allowed: true,
        status: Some(resp.status),
        error: None,
        error_code: None,
        duration_ms: 0,
        at: OffsetDateTime::now_utc(),
    }
}
