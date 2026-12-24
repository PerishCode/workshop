pub mod alert;
pub use alert::*;
pub mod gui;
pub use gui::*;
pub mod daemon;
pub mod timer;
use crate::*;
pub use timer::*;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy, Hash)]
#[serde(rename_all = "snake_case")]
pub enum HarnessKind {
    Codex,
    #[serde(alias = "agy", alias = "gemini")]
    Antigravity,
    #[serde(alias = "lathe")]
    Pi,
}

impl HarnessKind {
    pub fn validate_model(&self, model: &str) -> Result<(), &'static str> {
        let model = model.trim();
        match self {
            Self::Antigravity if !official_gemini(model) => {
                Err("antigravity harness only supports official Gemini models")
            }
            Self::Codex | Self::Pi if model.is_empty() => Err("model must not be empty"),
            _ => Ok(()),
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
            Self::Pi => "pi",
        }
    }
}

fn official_gemini(model: &str) -> bool {
    [
        "gemini-4-neon",
        "gemini-4-carbon",
        "gemini-helium",
        "gemini-pro-orchestrator",
    ]
    .iter()
    .any(|family| {
        model == *family
            || model
                .strip_prefix(family)
                .and_then(|rest| rest.strip_prefix('-'))
                .is_some_and(|tail| !tail.is_empty())
    })
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy, Default)]
#[serde(rename_all = "snake_case")]
pub enum WireApi {
    #[default]
    Responses,
    Chat,
    Anthropic,
}

impl WireApi {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Responses => "responses",
            Self::Chat => "chat",
            Self::Anthropic => "anthropic",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Provider {
    pub id: ProviderId,
    pub name: String,
    pub harness: HarnessKind,
    pub base_url: String,
    #[serde(default)]
    pub wire_api: WireApi,
    #[serde(default)]
    pub has_api_key: bool,
    #[serde(default)]
    pub api_key_hint: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: time::OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Micro,
    Light,
    Standard,
    Heavy,
}

impl Tier {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Micro => "micro",
            Self::Light => "light",
            Self::Standard => "standard",
            Self::Heavy => "heavy",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Effort {
    Low,
    Medium,
    High,
    #[serde(rename = "xhigh")]
    XHigh,
}

impl Effort {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EnvEntry {
    pub key: String,
    pub value: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HarnessStatus {
    pub kind: HarnessKind,
    #[serde(default)]
    pub label: String,
    pub binary: String,
    pub available: bool,
    pub version: Option<String>,
    pub default_model: Option<String>,
    pub models: Vec<String>,
    pub active_agents: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_path: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<EnvEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy)]
#[serde(rename_all = "snake_case")]
pub enum TurnState {
    Queued,
    Accepted,
    Started,
    Streaming,
    Completed,
    Unknown,
    Failed,
    Limited,
    Auth,
    Cancelled,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct TokenUsage {
    pub input: u64,
    pub output: u64,
    pub cached: u64,
    pub total: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub context_used: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub context_limit: u64,
}

impl TokenUsage {
    pub fn add(&mut self, other: &Self) {
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.cached = self.cached.saturating_add(other.cached);
        self.total = self.total.saturating_add(other.total);
        self.context_used = self.context_used.max(other.context_used);
        self.context_limit = self.context_limit.max(other.context_limit);
    }

    pub fn merge(&mut self, sample: &Self) {
        self.input = self.input.max(sample.input);
        self.output = self.output.max(sample.output);
        self.cached = self.cached.max(sample.cached);
        self.total = self.total.max(sample.total).max(self.input + self.output);
        if sample.context_used > 0 {
            self.context_used = sample.context_used;
        }
        if sample.context_limit > 0 {
            self.context_limit = sample.context_limit;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ToolTrace {
    pub tool: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ToolOutput {
    pub tool: String,
    #[serde(default)]
    pub stdout_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy, Default)]
#[serde(rename_all = "snake_case")]
pub enum TurnOrigin {
    #[default]
    Human,
    Board,
    Task,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TurnSteer {
    pub id: String,
    pub origin: TurnOrigin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    pub text: String,
    #[serde(with = "time::serde::rfc3339")]
    pub sent_at: time::OffsetDateTime,
    #[serde(default)]
    pub tool_index: usize,
    #[serde(default)]
    pub output_offset: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Turn {
    pub id: TurnId,
    pub group_id: GroupId,
    pub agent_id: AgentId,
    pub lease_id: LeaseId,
    pub template_id: Option<TemplateId>,
    pub harness: HarnessKind,
    pub model: String,
    pub state: TurnState,
    pub origin: TurnOrigin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_task_id: Option<TaskId>,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub steers: Vec<TurnSteer>,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub tools: Vec<ToolTrace>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_outputs: Vec<ToolOutput>,
    #[serde(default)]
    pub tool_count: u64,
    #[serde(default)]
    pub stdout_bytes: u64,
    pub usage: TokenUsage,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: time::OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub ended_at: Option<time::OffsetDateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ops_summary: Option<TurnOpsSummary>,
    pub error: Option<String>,
}

impl Turn {
    pub fn effective_tool_count(&self) -> u64 {
        self.tool_count.max(self.tools.len() as u64)
    }
}

impl HarnessKind {
    pub fn infer(model: &str) -> Self {
        let lower = model.trim().to_ascii_lowercase();
        if lower.starts_with("gpt-")
            || lower.starts_with("codex")
            || lower.starts_with("o1")
            || lower.starts_with("o3")
            || lower.starts_with("o4")
        {
            Self::Codex
        } else if lower.starts_with("gemini-") || lower.starts_with("claude-") {
            Self::Antigravity
        } else if lower.starts_with("deepseek-") || lower.contains('/') {
            Self::Pi
        } else {
            Self::Codex
        }
    }
}

#[derive(serde::Deserialize)]
struct TurnWire {
    id: TurnId,
    group_id: GroupId,
    agent_id: AgentId,
    lease_id: LeaseId,
    template_id: Option<TemplateId>,
    #[serde(default)]
    harness: Option<HarnessKind>,
    model: String,
    state: TurnState,
    #[serde(default)]
    origin: Option<TurnOrigin>,
    #[serde(default)]
    source_label: Option<String>,
    #[serde(default)]
    source_ref: Option<String>,
    #[serde(default)]
    trigger_task_id: Option<TaskId>,
    #[serde(default)]
    prompt: String,
    #[serde(default)]
    steers: Vec<TurnSteer>,
    #[serde(default)]
    output: String,
    #[serde(default)]
    tools: Vec<ToolTrace>,
    #[serde(default)]
    tool_outputs: Vec<ToolOutput>,
    #[serde(default)]
    tool_count: u64,
    #[serde(default)]
    stdout_bytes: u64,
    usage: TokenUsage,
    #[serde(with = "time::serde::rfc3339")]
    started_at: time::OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    ended_at: Option<time::OffsetDateTime>,
    #[serde(default)]
    ops_summary: Option<TurnOpsSummary>,
    error: Option<String>,
}

impl<'de> serde::Deserialize<'de> for Turn {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let w = TurnWire::deserialize(deserializer)?;
        let origin = w.origin.unwrap_or_else(|| {
            if w.prompt.starts_with("[Board #") || w.prompt.starts_with("[Board Inbox") {
                TurnOrigin::Board
            } else {
                TurnOrigin::Human
            }
        });
        Ok(Self {
            id: w.id,
            group_id: w.group_id,
            agent_id: w.agent_id,
            lease_id: w.lease_id,
            template_id: w.template_id,
            harness: w.harness.unwrap_or_else(|| HarnessKind::infer(&w.model)),
            model: w.model,
            state: w.state,
            origin,
            source_label: w.source_label,
            source_ref: w.source_ref,
            trigger_task_id: w.trigger_task_id,
            prompt: w.prompt,
            steers: w.steers,
            output: w.output,
            tools: w.tools,
            tool_outputs: w.tool_outputs,
            tool_count: w.tool_count,
            stdout_bytes: w.stdout_bytes,
            usage: w.usage,
            started_at: w.started_at,
            ended_at: w.ended_at,
            ops_summary: w.ops_summary,
            error: w.error,
        })
    }
}

#[cfg(test)]
mod tests;
