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
    BotSecret, BrokerPolicy, CapabilityBroker, ChannelError, ChannelVault, FeishuCredentials,
    OfficeClient, TenantTokenCache, build_http_client,
};
use workshop_core::{
    BrokerAudit, BrokerRequest, BrokerResponse, BrokerRule, Channel, CredentialHandle,
    OfficeAction, normalize_broker_path, redact_channel_text,
};

pub(crate) const HARD_BLOCKED: &[&str] = &[
    "/open-apis/auth",
    "/open-apis/authen",
    "/open-apis/security_and_compliance",
    "/open-apis/application",
];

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

fn api_base() -> Option<String> {
    std::env::var("WORKSHOP_FEISHU_API_BASE")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

async fn credentials(app: &App, channel: &Channel) -> Api<FeishuCredentials> {
    let handle = delivery_handle(app, channel).await?;
    Ok(match api_base() {
        Some(base) => FeishuCredentials::with_api_base(handle, base),
        None => FeishuCredentials::new(handle),
    })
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
) -> Api<serde_json::Value> {
    let rt = runtime(&app.config.dir)?;
    let creds = credentials(app, channel).await?;
    rt.office.execute(&creds, action).await.map_err(map_error)
}

pub(crate) async fn execute_broker(
    app: &App,
    channel: &Channel,
    req: &BrokerRequest,
    policy: &BrokerPolicy,
) -> Api<(BrokerResponse, BrokerAudit)> {
    let rt = runtime(&app.config.dir)?;
    let creds = credentials(app, channel).await?;
    let response = rt
        .broker
        .execute(&creds, req, policy)
        .await
        .map_err(map_error)?;
    let audit = rt
        .broker
        .audits_for(channel.id)
        .await
        .into_iter()
        .rev()
        .find(|item| item.receipt_id == response.receipt_id)
        .unwrap_or_else(|| fallback_audit(channel, req, &response));
    Ok((response, audit))
}

fn fallback_audit(channel: &Channel, req: &BrokerRequest, resp: &BrokerResponse) -> BrokerAudit {
    let path = normalize_broker_path(&req.path).unwrap_or_else(|_| req.path.clone());
    BrokerAudit {
        receipt_id: resp.receipt_id.clone(),
        channel_id: channel.id,
        method: req.method,
        path,
        domain: resp.domain.clone(),
        scope: resp.scope.clone(),
        is_write: resp.is_write,
        status: Some(resp.status),
        error: None,
        at: OffsetDateTime::now_utc(),
    }
}
