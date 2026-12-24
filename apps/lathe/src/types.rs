use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;
use thiserror::Error;

pub const DEFAULT_SAFETY_RATIO: f64 = 0.8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireApi {
    #[default]
    Chat,
    Responses,
    Anthropic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    XHigh,
}

impl Effort {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" => Some(Self::Low),
            "medium" | "med" => Some(Self::Medium),
            "high" => Some(Self::High),
            "xhigh" | "max" => Some(Self::XHigh),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    pub input: u64,
    pub output: u64,
    pub cached: u64,
    pub total: u64,
    pub context_used: u64,
    pub context_limit: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub base_url: String,
    pub wire_api: WireApi,
    pub api_key: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub agent_id: String,
    pub lease_id: String,
    pub group_id: String,
    pub agent_name: String,
    pub tags: Vec<String>,
    pub template_hint: Option<String>,
    pub model: String,
    pub effort: Option<Effort>,
    pub provider: ProviderConfig,
    pub system_prompt: String,
    pub cwd: PathBuf,
    pub repo_root: Option<PathBuf>,
    pub worktree_root: Option<PathBuf>,
    pub worktree_branch: Option<String>,
    pub base_dir: PathBuf,
    pub thread_ref: Option<String>,
    pub fork_from_thread: Option<String>,
    pub api_url: String,
    pub lease_token: String,
    pub ca_cert: PathBuf,
    pub context_limit: u64,
    pub max_output_tokens: u32,
    pub compact_threshold: u64,
    pub safety_ratio: f64,
    pub max_retries: u32,
    pub stall_timeout: Duration,
    pub cancel_grace: Duration,
    pub tool_timeout: Duration,
    pub spill_bytes: usize,
    pub spill_lines: usize,
}

impl Config {
    pub fn scratch_dir(&self) -> PathBuf {
        self.base_dir.join("scratch")
    }

    pub fn sessions_dir(&self) -> PathBuf {
        self.base_dir.join("sessions")
    }

    pub fn is_readonly(&self) -> bool {
        let tag_ro = self.tags.iter().any(|tag| {
            matches!(
                tag.trim().to_ascii_lowercase().as_str(),
                "read-only" | "readonly" | "scout" | "direct-readonly"
            )
        });
        let tpl_ro = self.template_hint.as_deref().is_some_and(|hint| {
            let lower = hint.trim().to_ascii_lowercase();
            lower == "pi-light" || lower == "pi-check"
        });
        let primary_no_wt = self.worktree_root.is_none()
            && self
                .repo_root
                .as_ref()
                .is_some_and(|repo| same_path(repo, &self.cwd));
        tag_ro || tpl_ro || primary_no_wt
    }

    pub fn effective_compact_threshold(&self) -> u64 {
        let ratio = if self.safety_ratio > 0.0 && self.safety_ratio <= 1.0 {
            self.safety_ratio
        } else {
            DEFAULT_SAFETY_RATIO
        };
        let window_cap = if self.context_limit > 0 {
            ((self.context_limit as f64) * ratio) as u64
        } else {
            0
        };
        match (self.compact_threshold > 0, window_cap > 0) {
            (true, true) => self.compact_threshold.min(window_cap),
            (true, false) => self.compact_threshold,
            (false, true) => window_cap.min(180_000),
            (false, false) => 180_000,
        }
    }
}

pub fn same_path(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
    Tool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_content: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolResult {
    pub call_id: String,
    pub name: String,
    pub content: String,
    pub is_error: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_result: Option<ToolResult>,
}

impl Message {
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            text: text.into(),
            reasoning: None,
            tool_calls: Vec::new(),
            tool_result: None,
        }
    }

    pub fn assistant(text: String, reasoning: Option<String>, tool_calls: Vec<ToolCall>) -> Self {
        Self {
            role: Role::Assistant,
            text,
            reasoning,
            tool_calls,
            tool_result: None,
        }
    }

    pub fn tool(result: ToolResult) -> Self {
        Self {
            role: Role::Tool,
            text: String::new(),
            reasoning: None,
            tool_calls: Vec::new(),
            tool_result: Some(result),
        }
    }

    pub fn estimate_tokens(&self) -> u64 {
        let mut chars = self.text.len();
        if let Some(r) = &self.reasoning {
            chars += r.len();
        }
        for call in &self.tool_calls {
            chars += call.name.len() + call.arguments.to_string().len() + 16;
        }
        if let Some(res) = &self.tool_result {
            chars += res.name.len() + res.content.len() + 16;
        }
        (chars as u64).div_ceil(4)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum StopReason {
    #[default]
    EndTurn,
    ToolUse,
    MaxTokens,
    StopSequence,
    Other(String),
}

#[derive(Clone, Debug, Default)]
pub struct TurnReply {
    pub text: String,
    pub reasoning: String,
    pub tool_calls: Vec<ToolCall>,
    pub usage: TokenUsage,
    pub stop: StopReason,
}

#[derive(Clone, Debug)]
pub enum StreamEvent {
    TextDelta(String),
    ReasoningDelta(String),
    ToolCall(ToolCall),
    Usage(TokenUsage),
    Heartbeat,
    Done(StopReason),
}

#[derive(Clone, Debug)]
pub enum HarnessEvent {
    TurnStarted,
    Delta(String),
    Reasoning(String),
    ToolStarted {
        id: String,
        name: String,
        arguments: Value,
    },
    ToolFinished {
        id: String,
        name: String,
        bytes: u64,
        is_error: bool,
        error: Option<String>,
    },
    Usage(TokenUsage),
    Retry {
        attempt: u32,
        error: String,
    },
    CompactStarted {
        manual: bool,
    },
    CompactFinished {
        id: String,
        pre_tokens: u64,
        post_tokens: u64,
        summary: String,
        kept_from_entry_id: Option<String>,
        error: Option<String>,
    },
    Heartbeat,
    TurnEnded {
        state: EndState,
        error: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndState {
    Completed,
    Cancelled,
    Limited,
    Auth,
    Failed,
}

#[derive(Debug, Error, Clone)]
pub enum HarnessError {
    #[error("cancelled")]
    Cancelled,
    #[error("auth error ({status}): {message}")]
    Auth { status: u16, message: String },
    #[error("rate limited ({status}): {message}")]
    RateLimited {
        status: u16,
        message: String,
        retry_after: Option<Duration>,
    },
    #[error("bad request ({status}): {message}")]
    BadRequest { status: u16, message: String },
    #[error("transient error: {message}")]
    Transient {
        status: Option<u16>,
        message: String,
    },
    #[error("stream stalled after {0:?}")]
    Stalled(Duration),
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("io error: {0}")]
    Io(String),
}

impl HarnessError {
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. } | Self::Transient { .. } | Self::Stalled(_)
        )
    }

    pub fn end_state(&self) -> EndState {
        match self {
            Self::Cancelled => EndState::Cancelled,
            Self::RateLimited { .. } => EndState::Limited,
            Self::Auth { .. } => EndState::Auth,
            _ => EndState::Failed,
        }
    }
}

impl From<std::io::Error> for HarnessError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

pub fn normalize_usage(raw_input: u64, cached: u64, output: u64, raw_total: u64) -> TokenUsage {
    let input = raw_input.max(cached);
    let clamped_cached = cached.min(input);
    let total = raw_total.max(input.saturating_add(output));
    TokenUsage {
        input,
        output,
        cached: clamped_cached,
        total,
        context_used: input.saturating_add(output),
        context_limit: 0,
    }
}
