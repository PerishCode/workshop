use crate::{ActorKind, ChannelId};
use time::OffsetDateTime;

pub const HARD_BLOCKED_PREFIXES: &[&str] = &[
    "/open-apis/auth",
    "/open-apis/authen",
    "/open-apis/application",
    "/open-apis/security_and_compliance",
];

fn default_bot() -> ActorKind {
    ActorKind::Bot
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum BrokerMethod {
    #[serde(alias = "get")]
    Get,
    #[serde(alias = "post")]
    Post,
    #[serde(alias = "put")]
    Put,
    #[serde(alias = "patch")]
    Patch,
    #[serde(alias = "delete")]
    Delete,
}

impl BrokerMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }

    pub fn is_write(self) -> bool {
        !matches!(self, Self::Get)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BrokerRequest {
    pub method: BrokerMethod,
    pub path: String,
    #[serde(default)]
    pub query: Vec<(String, String)>,
    #[serde(default)]
    pub body: Option<serde_json::Value>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BrokerRule {
    pub domain: String,
    pub path_prefix: String,
    pub methods: Vec<BrokerMethod>,
    pub required_scope: String,
    pub is_write: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum BrokerDecision {
    Allow {
        domain: String,
        scope: String,
        is_write: bool,
        normalized_path: String,
    },
    Deny {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BrokerResponse {
    pub status: u16,
    pub body: serde_json::Value,
    pub receipt_id: String,
    pub domain: String,
    pub scope: String,
    pub is_write: bool,
    pub redacted_summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BrokerAudit {
    pub receipt_id: String,
    pub channel_id: ChannelId,
    #[serde(default = "default_bot")]
    pub actor_kind: ActorKind,
    #[serde(default)]
    pub delegated_by: Option<String>,
    pub method: BrokerMethod,
    pub path: String,
    pub domain: String,
    pub scope: String,
    pub is_write: bool,
    #[serde(default)]
    pub allowed: bool,
    pub status: Option<u16>,
    pub error: Option<String>,
    #[serde(default)]
    pub error_code: Option<String>,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BrokerPolicy {
    pub allowed_writes: bool,
    pub granted_scopes: Option<Vec<String>>,
}

impl BrokerPolicy {
    pub fn read_only() -> Self {
        Self {
            allowed_writes: false,
            granted_scopes: None,
        }
    }

    pub fn with_writes(granted_scopes: Option<Vec<String>>) -> Self {
        Self {
            allowed_writes: true,
            granted_scopes,
        }
    }
}

pub fn default_broker_rules() -> Vec<BrokerRule> {
    let specs: &[(&str, &str, &str, &str)] = &[
        (
            "calendar",
            "calendar/v4/",
            "calendar:calendar:readonly",
            "calendar:calendar",
        ),
        ("task", "task/v2/", "task:task:read", "task:task:write"),
        (
            "bitable",
            "bitable/v1/",
            "bitable:app:readonly",
            "bitable:app",
        ),
        (
            "sheets",
            "sheets/v2/",
            "sheets:spreadsheet:readonly",
            "sheets:spreadsheet",
        ),
        (
            "sheets",
            "sheets/v3/",
            "sheets:spreadsheet:readonly",
            "sheets:spreadsheet",
        ),
        ("contact", "contact/v3/", "contact:user.base:readonly", ""),
        (
            "approval",
            "approval/v4/",
            "approval:approval:readonly",
            "approval:approval",
        ),
        (
            "mail",
            "mail/v1/",
            "mail:user_mailbox.message:readonly",
            "mail:user_mailbox.message:send",
        ),
        ("okr", "okr/v1/", "okr:okr:readonly", ""),
        ("minutes", "minutes/v1/", "minutes:minutes:readonly", ""),
    ];
    let w = [
        BrokerMethod::Post,
        BrokerMethod::Put,
        BrokerMethod::Patch,
        BrokerMethod::Delete,
    ];
    let mut out = Vec::with_capacity(18);
    for &(dom, sub, rscope, wscope) in specs {
        let prefix = format!("/open-apis/{sub}");
        out.push(BrokerRule {
            domain: dom.into(),
            path_prefix: prefix.clone(),
            methods: vec![BrokerMethod::Get],
            required_scope: rscope.into(),
            is_write: false,
        });
        if !wscope.is_empty() {
            out.push(BrokerRule {
                domain: dom.into(),
                path_prefix: prefix,
                methods: w.to_vec(),
                required_scope: wscope.into(),
                is_write: true,
            });
        }
    }
    out
}

pub fn normalize_broker_path(raw: &str) -> Result<String, String> {
    if raw.is_empty() || raw.len() > 512 {
        return Err("invalid broker path length".into());
    }
    let bad = |c: char| matches!(c, '@' | '\\' | '?' | '#') || c.is_whitespace() || c.is_control();
    if raw.contains("://") || raw.contains("..") || raw.contains("//") || raw.chars().any(bad) {
        return Err("forbidden characters or ssrf pattern in broker path".into());
    }
    let lower = raw.to_ascii_lowercase();
    if ["%2e", "%2f", "%5c", "%00", "%40"]
        .iter()
        .any(|p| lower.contains(p))
    {
        return Err("encoded traversal or delimiter forbidden in broker path".into());
    }
    if raw.starts_with("/open-apis/") {
        Ok(raw.to_string())
    } else if raw.starts_with('/') {
        Err("broker path must start with /open-apis/".into())
    } else if raw.starts_with("open-apis/") {
        Ok(format!("/{raw}"))
    } else {
        Ok(format!("/open-apis/{raw}"))
    }
}

pub fn is_broker_hard_blocked(path: &str) -> bool {
    let l = path.to_ascii_lowercase();
    HARD_BLOCKED_PREFIXES
        .iter()
        .any(|p| l == *p || l.strip_prefix(p).is_some_and(|r| r.starts_with('/')))
}

pub fn validate_broker_query(query: &[(String, String)]) -> Result<(), String> {
    let bad = query.iter().any(|(k, v)| {
        k.is_empty() || k.chars().any(char::is_control) || v.chars().any(char::is_control)
    });
    if bad {
        Err("invalid broker query parameter".into())
    } else {
        Ok(())
    }
}

pub fn validate_broker_idempotency(raw: Option<&str>) -> Result<String, String> {
    let key = raw
        .ok_or_else(|| "write request requires idempotency_key".to_string())?
        .trim();
    if key.is_empty() || key.len() > 128 || key.chars().any(char::is_control) {
        return Err("invalid idempotency_key".into());
    }
    Ok(key.to_string())
}

pub fn evaluate_broker_request(
    rules: &[BrokerRule],
    req: &BrokerRequest,
    policy: &BrokerPolicy,
) -> BrokerDecision {
    let path = match normalize_broker_path(&req.path) {
        Ok(p) => p,
        Err(reason) => return BrokerDecision::Deny { reason },
    };
    if is_broker_hard_blocked(&path) {
        return BrokerDecision::Deny {
            reason: "path is hard-blocked by broker security policy".into(),
        };
    }
    let Some(m) = rules
        .iter()
        .find(|r| path.starts_with(&r.path_prefix) && r.methods.contains(&req.method))
    else {
        let reason = match rules.iter().find(|r| path.starts_with(&r.path_prefix)) {
            Some(f) => format!(
                "method {} is forbidden for domain {}",
                req.method.as_str(),
                f.domain
            ),
            None => "path is outside broker allowlist".into(),
        };
        return BrokerDecision::Deny { reason };
    };
    if m.is_write && !policy.allowed_writes {
        return BrokerDecision::Deny {
            reason: "broker writes are disabled by policy".into(),
        };
    }
    if policy
        .granted_scopes
        .as_deref()
        .is_some_and(|s| !s.iter().any(|x| x == &m.required_scope))
    {
        return BrokerDecision::Deny {
            reason: format!("missing required scope {}", m.required_scope),
        };
    }
    BrokerDecision::Allow {
        domain: m.domain.clone(),
        scope: m.required_scope.clone(),
        is_write: m.is_write,
        normalized_path: path,
    }
}
