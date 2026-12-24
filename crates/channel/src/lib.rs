pub mod admission;
pub mod auth;
pub mod card;
mod client;
pub mod delivery;
mod driver;
mod host;
pub mod pbbp2;
pub mod vault;

use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::Path,
    time::{Duration, UNIX_EPOCH},
};
use workshop_core::{
    ChannelId, ChannelKind, ChannelStatus, CredentialHandle, HostRole, IngressMention,
};

pub const CHANNEL_PROTOCOL_VERSION: u32 = 3;

#[derive(Debug, thiserror::Error)]
pub enum ChannelError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("http: {0}")]
    Http(#[from] reqwest::Error),
    #[error("websocket: {0}")]
    WebSocket(#[from] tokio_tungstenite::tungstenite::Error),
    #[error("protocol: {0}")]
    Protocol(String),
    #[error("auth: {0}")]
    Auth(String),
    #[error("permission: {0}")]
    Permission(String),
    #[error("crypto: {0}")]
    Crypto(String),
    #[error("capability denied: {0}")]
    CapabilityDenied(String),
    #[error("secret projection forbidden: {0}")]
    SecretProjectionForbidden(String),
    #[error("unknown delivery outcome ({intent_id}): {reason}")]
    UnknownOutcome { intent_id: String, reason: String },
}

pub type Result<T> = std::result::Result<T, ChannelError>;

pub fn build_http_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(8)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .tcp_keepalive(Duration::from_secs(30))
        .build()?)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChannelRuntimeSpec {
    pub channel_id: ChannelId,
    pub name: String,
    pub kind: ChannelKind,
    pub api_base: Option<String>,
    pub app_id: String,
    pub bot_open_id: Option<String>,
    pub credential: CredentialHandle,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RawIngress {
    pub channel_id: ChannelId,
    pub external_id: String,
    pub chat_id: String,
    pub chat_type: String,
    pub root_id: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub anchor_key: String,
    pub sender_id: String,
    pub sender_name: Option<String>,
    pub sender_type: String,
    pub mentions: Vec<IngressMention>,
    pub mentioned_bot: bool,
    pub text: String,
    pub raw_event_type: String,
    #[serde(default)]
    pub msg_type: Option<String>,
    #[serde(default)]
    pub raw_payload_json: Option<String>,
    #[serde(default)]
    pub risk_flags: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum HostEvent {
    StatusChanged {
        channel_id: ChannelId,
        status: ChannelStatus,
        error: Option<String>,
    },
    Ingress(RawIngress),
    CardAction {
        channel_id: ChannelId,
        callback_id: String,
        payload: serde_json::Value,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HostEnvelope {
    pub seq: u64,
    pub event: HostEvent,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChannelHostStatus {
    pub role: HostRole,
    pub pid: u32,
    pub protocol_version: u32,
    pub generation: u64,
    pub connected_channels: usize,
    pub last_seq: u64,
    #[serde(default)]
    pub exe_path: Option<String>,
    #[serde(default)]
    pub exe_stamp: Option<String>,
}

pub fn exe_identity(path: &Path) -> (Option<String>, Option<String>) {
    let canonical = std::fs::canonicalize(path).ok();
    let meta = canonical.as_deref().unwrap_or(path).metadata().ok();
    let stamp = meta.and_then(|m| {
        let modified = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(format!(
            "{}.{}-{}",
            modified.as_secs(),
            modified.subsec_nanos(),
            m.len()
        ))
    });
    let exe_path = canonical.map(|p| p.to_string_lossy().into_owned());
    (exe_path, stamp)
}

pub fn current_exe_identity() -> (Option<String>, Option<String>) {
    match std::env::current_exe() {
        Ok(exe) => exe_identity(&exe),
        Err(_) => (None, None),
    }
}

pub fn host_identity_matches(
    status: &ChannelHostStatus,
    expected_protocol: u32,
    expected_exe_path: Option<&str>,
    expected_exe_stamp: Option<&str>,
) -> bool {
    status.protocol_version == expected_protocol
        && expected_exe_path.is_some()
        && expected_exe_stamp.is_some()
        && status.exe_path.as_deref() == expected_exe_path
        && status.exe_stamp.as_deref() == expected_exe_stamp
}

pub fn sanitize_error(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(512));
    for (idx, part) in raw.split_whitespace().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        let cleaned = match (part.contains("://"), part.split_once('?')) {
            (true, Some((head, _))) => head,
            _ => part,
        };
        out.push_str(cleaned);
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        return "unknown error".into();
    }
    match trimmed.char_indices().nth(512) {
        Some((idx, _)) => trimmed[..idx].to_string(),
        None => trimmed.to_string(),
    }
}

pub fn host_log(scope: &str, msg: &str) {
    let ts = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    let safe = sanitize_error(msg);
    let line = format!("[{ts}] [{scope}] {safe}\n");
    let mut err = std::io::stderr().lock();
    let _ = err.write_all(line.as_bytes());
    let _ = err.flush();
}

pub use admission::{
    AdmissionDecision, AdmissionEngine, BreakerOutcome, QuotaMinimum, StaticPayload, gate_action,
    gate_content, gate_target, min_quota_pct, select_rule,
};
pub use auth::{HandshakeChallenge, HandshakeProof, SessionAuth, owner_uid, verify_peer_uid};
pub use card::{
    AlertCard, ButtonStyle, CallbackSignature, CardOption, CardTemplate, FeishuCard,
    INTAKE_CANCEL_LABEL, INTAKE_CANCELLED_BANNER, INTAKE_EXPIRED_BANNER, INTAKE_SUBMIT_LABEL,
    INTAKE_SUBMITTED_BANNER, INTAKE_TTL_DEFAULT, INTAKE_TTL_MAX, INTAKE_TTL_MIN, IntakeOp,
    ParsedCardAction, ParsedIntakeAction, alert_fingerprint, append_card_footer,
    assert_non_secret_schema, build_auto_footer, build_cancelled_card, build_custom_card,
    build_expired_card, build_intake_card, build_interaction_card, build_submitted_card,
    flatten_message, flatten_value, format_deadline, intake_json_schema, is_valid_field_key,
    markdown_card, notation_footer, parse_alert, parse_card_callback, parse_field_spec,
    parse_intake_callback, plain_with_footer, preview_summary, render_card_template,
    render_intake_template, sanitize_card_markdown, sha256_full_digest, sha256_short_tag,
    strip_trailing_cjk_periods, text_to_feishu_post_if_markdown, validate_field_specs,
    validate_public_key, verify_and_parse_callback, verify_feishu_signature,
};
pub use client::{ChannelClient, DeliveryClient};
pub use delivery::cage::{has_credential, risk::RiskReport, risk::scan_inbound};
pub use delivery::{
    BrokerActorCtx, BrokerConfig, BrokerPolicy, CapabilityBroker, DEFAULT_RATE_LIMIT,
    DEFAULT_RATE_WINDOW, DeliveryAction, DeliveryCommand, DeliveryEngine, DeliveryJournal,
    DeliveryTransport, FeishuCredentials, FeishuDelivery, ImReadCommand, ImReadQuery,
    MAX_BROKER_RESPONSE_BYTES, MAX_DRIVE_BYTES, MAX_RESOURCE_BYTES, MediaKind, OfficeClient,
    OfficeCommand, ReconcileAction, TenantTokenCache, TransportResult, apply_sender_names,
    default_broker_rules, resolve_user_token, validate_download_path, validate_download_target,
    validate_upload, verified_user_token, verify_download_bytes,
};
pub use driver::{
    ClientConfig, FeishuEvent, FragmentBuffer, Frame, Header, parse_event, run as run_driver,
};
pub use host::{
    DeliveryHostRequest, DeliveryHostResponse, HostRequest, HostResponse, serve_delivery_host,
    serve_delivery_host_with, serve_host, serve_ingress_host, serve_ingress_host_with,
};
pub use vault::{
    BotSecret, ChannelVault, DevicePollResult, FeishuOAuthClient, KeyProvider, MachineKeyProvider,
    MemoryKeyProvider, OFFLINE_ACCESS_SCOPE, ParsedGrant, PrivateFile, UserSecret,
    ensure_not_active_overwrite, ensure_offline_access, ensure_private_dir, normalize_scopes,
    parse_grant_payload, require_offline_access, token_stamp, verify_open_id, verify_private_mode,
    verify_token_stamp,
};

pub fn ready() -> bool {
    true
}
