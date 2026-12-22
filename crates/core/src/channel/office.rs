use crate::ChannelId;
use time::OffsetDateTime;

const HARD_BLOCKED: &[&str] = &[
    "/open-apis/auth",
    "/open-apis/authen",
    "/open-apis/security_and_compliance",
    "/open-apis/application",
];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DriveDocRef {
    pub doc_token: String,
    pub doc_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum OfficeAction {
    DocGet {
        document_id: String,
    },
    DocRawContent {
        document_id: String,
    },
    DocListBlocks {
        document_id: String,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    DocCreate {
        title: String,
        #[serde(default)]
        folder_token: Option<String>,
    },
    DocAppendBlocks {
        document_id: String,
        block_id: String,
        children: serde_json::Value,
        #[serde(default)]
        index: Option<i32>,
    },
    DocUpdateBlock {
        document_id: String,
        block_id: String,
        payload: serde_json::Value,
    },
    WikiListSpaces {
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    WikiGetNode {
        token: String,
        #[serde(default)]
        obj_type: Option<String>,
    },
    WikiListNodes {
        space_id: String,
        #[serde(default)]
        parent_node_token: Option<String>,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    WikiCreateNode {
        space_id: String,
        obj_type: String,
        node_type: String,
        #[serde(default)]
        parent_node_token: Option<String>,
        #[serde(default)]
        title: Option<String>,
    },
    DriveListFiles {
        #[serde(default)]
        folder_token: Option<String>,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    DriveFileMeta {
        request_docs: Vec<DriveDocRef>,
    },
    DriveCreateFolder {
        name: String,
        folder_token: String,
    },
    DriveDownload {
        file_token: String,
    },
    DriveUpload {
        file_name: String,
        parent_type: String,
        parent_node: String,
        data_base64: String,
    },
}

impl OfficeAction {
    pub fn is_write(&self) -> bool {
        matches!(
            self,
            Self::DocCreate { .. }
                | Self::DocAppendBlocks { .. }
                | Self::DocUpdateBlock { .. }
                | Self::WikiCreateNode { .. }
                | Self::DriveCreateFolder { .. }
                | Self::DriveUpload { .. }
        )
    }

    pub fn scope(&self) -> &'static str {
        match self {
            Self::DocGet { .. } | Self::DocRawContent { .. } | Self::DocListBlocks { .. } => {
                "docx:document:readonly"
            }
            Self::DocCreate { .. } | Self::DocAppendBlocks { .. } | Self::DocUpdateBlock { .. } => {
                "docx:document"
            }
            Self::WikiListSpaces { .. } | Self::WikiGetNode { .. } | Self::WikiListNodes { .. } => {
                "wiki:wiki:readonly"
            }
            Self::WikiCreateNode { .. } => "wiki:wiki",
            Self::DriveListFiles { .. }
            | Self::DriveFileMeta { .. }
            | Self::DriveDownload { .. } => "drive:drive:readonly",
            Self::DriveCreateFolder { .. } | Self::DriveUpload { .. } => "drive:drive",
        }
    }

    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::DocGet { .. } => "doc_get",
            Self::DocRawContent { .. } => "doc_raw_content",
            Self::DocListBlocks { .. } => "doc_list_blocks",
            Self::DocCreate { .. } => "doc_create",
            Self::DocAppendBlocks { .. } => "doc_append_blocks",
            Self::DocUpdateBlock { .. } => "doc_update_block",
            Self::WikiListSpaces { .. } => "wiki_list_spaces",
            Self::WikiGetNode { .. } => "wiki_get_node",
            Self::WikiListNodes { .. } => "wiki_list_nodes",
            Self::WikiCreateNode { .. } => "wiki_create_node",
            Self::DriveListFiles { .. } => "drive_list_files",
            Self::DriveFileMeta { .. } => "drive_file_meta",
            Self::DriveCreateFolder { .. } => "drive_create_folder",
            Self::DriveDownload { .. } => "drive_download",
            Self::DriveUpload { .. } => "drive_upload",
        }
    }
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
    pub method: BrokerMethod,
    pub path: String,
    pub domain: String,
    pub scope: String,
    pub is_write: bool,
    pub status: Option<u16>,
    pub error: Option<String>,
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
    HARD_BLOCKED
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

pub fn validate_office_segment(value: &str, label: &str) -> Result<(), String> {
    let bad = |c: char| {
        matches!(c, '/' | '\\' | '?' | '#' | '%' | '@') || c.is_whitespace() || c.is_control()
    };
    if value.is_empty() || value.len() > 256 || value.contains("..") || value.chars().any(bad) {
        return Err(format!("invalid {label}"));
    }
    Ok(())
}

pub fn validate_office_file_name(value: &str, label: &str) -> Result<(), String> {
    let bad = |c: char| matches!(c, '/' | '\\' | '"') || c.is_control();
    if value.trim().is_empty()
        || value.len() > 255
        || value.contains("..")
        || value.chars().any(bad)
    {
        return Err(format!("invalid {label}"));
    }
    Ok(())
}

pub fn redact_channel_text(raw: &str, secrets: &[&str]) -> String {
    let mut text = raw.trim().to_string();
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        text = text.replace(secret, "[redacted]");
    }
    let low = text.to_ascii_lowercase();
    if low.contains("authorization") || low.contains("bearer ") || low.contains("app_secret") {
        text = "redacted upstream error".into();
    }
    if text.chars().count() > 240 {
        format!("{}…", text.chars().take(240).collect::<String>())
    } else {
        text
    }
}
