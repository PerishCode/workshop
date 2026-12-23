use workshop_core::Status;

pub fn health() -> Status {
    Status::Ready
}

mod driver;
mod gate;
pub mod guard;
pub mod profile;
mod rpc;
mod stream;
pub mod supervisor;
mod worker;

use serde_json::{Value, json};
use std::{io, path::PathBuf, time::Duration};
pub use supervisor::{HostClient, PROTOCOL_VERSION, Supervisor, SupervisorMode};
use time::OffsetDateTime;
use tokio::sync::{broadcast, mpsc, oneshot};
use workshop_core::{
    AgentId, Effort, GroupId, HarnessKind, LeaseId, TemplateId, TokenUsage, TurnState, WireApi,
};

pub type Result<T> = io::Result<T>;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CodexProvider {
    pub base_url: String,
    pub wire_api: WireApi,
    pub api_key: String,
    pub home_dir: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CodexConfig {
    pub binary: PathBuf,
    pub effort: Option<Effort>,
    pub provider: Option<CodexProvider>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PiConfig {
    pub binary: PathBuf,
    pub base_dir: PathBuf,
    pub effort: Option<Effort>,
    pub provider: Option<CodexProvider>,
}

impl Default for CodexConfig {
    fn default() -> Self {
        Self {
            binary: "codex".into(),
            effort: None,
            provider: None,
        }
    }
}

impl Default for PiConfig {
    fn default() -> Self {
        Self {
            binary: "pi".into(),
            base_dir: std::env::temp_dir(),
            effort: None,
            provider: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AgyConfig {
    pub binary: PathBuf,
    pub base_dir: PathBuf,
    pub workshop_bin: PathBuf,
    pub effort: Option<Effort>,
    #[serde(default)]
    pub compact_default: Option<String>,
}

impl Default for AgyConfig {
    fn default() -> Self {
        Self {
            binary: "agy".into(),
            base_dir: std::env::temp_dir(),
            workshop_bin: "workshop".into(),
            effort: None,
            compact_default: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Adapter {
    Codex(CodexConfig),
    Antigravity(AgyConfig),
    Pi(PiConfig),
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct SpawnSpec {
    pub agent_id: AgentId,
    pub lease_id: LeaseId,
    pub group_id: GroupId,
    pub agent_name: String,
    pub template_id: Option<TemplateId>,
    pub tags: Vec<String>,
    pub adapter: Adapter,
    pub model: String,
    pub cwd: PathBuf,
    pub repo_root: Option<PathBuf>,
    pub base_branch: Option<String>,
    pub worktree_root: Option<PathBuf>,
    pub worktree_branch: Option<String>,
    pub thread_ref: Option<String>,
    #[serde(default)]
    pub fork_from_thread: Option<String>,
    pub api_url: String,
    pub lease_token: String,
    pub ca_cert: PathBuf,
    pub context: Option<String>,
    #[serde(default)]
    pub system_prompt: Option<String>,
    #[serde(default)]
    pub root_secretary_leader: bool,
    pub cancel_grace: Duration,
}

impl SpawnSpec {
    fn kind(&self) -> HarnessKind {
        match self.adapter {
            Adapter::Codex(_) => HarnessKind::Codex,
            Adapter::Antigravity(_) => HarnessKind::Antigravity,
            Adapter::Pi(_) => HarnessKind::Pi,
        }
    }

    fn context_prompt(&self) -> String {
        if let Some(prompt) = self
            .system_prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return prompt.to_string();
        }
        guard::build_primer(
            self.kind(),
            self.group_id,
            self.agent_id,
            &self.agent_name,
            &self.tags,
            self.context.as_deref(),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AgentSessionInfo {
    pub agent_id: AgentId,
    pub lease_id: LeaseId,
    pub harness: HarnessKind,
    pub thread_ref: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub enum RuntimeEvent {
    TurnState {
        agent_id: AgentId,
        lease_id: LeaseId,
        state: TurnState,
    },
    Delta {
        lease_id: LeaseId,
        delta: String,
    },
    Tool {
        lease_id: LeaseId,
        item: Value,
    },
    ToolOutput {
        lease_id: LeaseId,
        tool: String,
        stdout_bytes: u64,
    },
    Usage {
        lease_id: LeaseId,
        usage: TokenUsage,
    },
    DelegationBlocked {
        lease_id: LeaseId,
        tool: String,
    },
    Heartbeat {
        lease_id: LeaseId,
        at: OffsetDateTime,
    },
    Exited {
        agent_id: AgentId,
        lease_id: LeaseId,
        stderr: String,
    },
}

fn client() -> Value {
    json!({"name":"workshop","version":"0.1.0"})
}
