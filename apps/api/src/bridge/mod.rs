pub mod browser;
pub mod channel;
pub mod host;
pub mod log;
use crate::*;
use std::{
    collections::HashMap,
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use workshop_runtime::{
    Adapter, AgentSessionInfo, AgyConfig, CodexConfig, CodexProvider, PiConfig, RuntimeEvent,
    SpawnSpec,
};
use workshop_tls::CertPaths;
pub trait RuntimeBridge: Send + Sync {
    async fn spawn_agent(
        &self,
        agent: &Agent,
        lease: &Lease,
        token: &str,
        root: &Path,
        provider: Option<CodexProvider>,
        feedback_enabled: bool,
        hierarchy: HierarchyHint,
        system_prompt: String,
    ) -> Api<String>;
    async fn prompt(&self, agent: &Agent, text: String, steer: bool) -> Api<TurnState>;
    async fn cancel(&self, agent: &Agent) -> Api<()>;
    async fn stop_agent(&self, agent: &Agent) -> Api<()>;
}
#[derive(Clone, Debug, Default)]
pub enum HierarchyHint {
    #[default]
    None,
    L1Leader,
    Secretary,
    L2Leader {
        parent_title: String,
        parent_id: GroupId,
    },
}
fn compact_default(hierarchy: &HierarchyHint) -> String {
    if matches!(hierarchy, HierarchyHint::Secretary) {
        "360K"
    } else if matches!(hierarchy, HierarchyHint::None) {
        "180K"
    } else {
        "300K"
    }
    .into()
}
pub struct LiveRuntime {
    hosts: host::HostPool,
    settings: config::Settings,
    dir: PathBuf,
    url: String,
    stopping: log::StopTracker,
}
pub enum Runtime {
    Live(LiveRuntime),
    Stub,
}
fn read_version(binary: &Path) -> Option<String> {
    let output = Command::new(binary).arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().to_string());
    line.or_else(|| {
        let err = String::from_utf8_lossy(&output.stderr);
        err.lines()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim().to_string())
    })
}
fn codex_default_model() -> Option<String> {
    let path = env::home_dir()?.join(".codex/config.toml");
    let raw = fs::read_to_string(path).ok()?;
    for line in raw.lines() {
        let trimmed = line.trim();
        let Some((key, rest)) = trimmed.split_once('=') else {
            continue;
        };
        if key.trim() == "model" {
            let val = rest.trim().trim_matches('"').trim_matches('\'');
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}
fn codex_cached_models() -> Vec<String> {
    let Some(path) = env::home_dir().map(|d| d.join(".codex/models_cache.json")) else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    let Some(items) = parsed["models"].as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter(|m| m["visibility"].as_str() != Some("hide"))
        .filter_map(|m| m["slug"].as_str().map(String::from))
        .collect()
}
fn probe_one(kind: HarnessKind, binary: &Path, active_agents: usize) -> HarnessStatus {
    let version = read_version(binary);
    let available = version.is_some();
    let (default_model, mut models) = match kind {
        HarnessKind::Codex => {
            let default = codex_default_model().or_else(|| Some("gpt-6.3-astra".into()));
            let cached = codex_cached_models();
            let list = if cached.is_empty() {
                vec!["gpt-6.3-astra".into(), "gpt-6.2-sol".into()]
            } else {
                cached
            };
            (default, list)
        }
        HarnessKind::Antigravity => (
            Some("gemini-4-neon-high".into()),
            vec![
                "gemini-4-neon-high".into(),
                "gemini-4-neon-medium".into(),
                "gemini-helium-high".into(),
                "gemini-helium-xhigh".into(),
                "gemini-helium-medium".into(),
                "gemini-helium-low".into(),
                "gemini-4-carbon-high".into(),
                "gemini-4-carbon-medium".into(),
            ],
        ),
        HarnessKind::Pi => (
            Some("deepseek-chat".into()),
            vec![
                "deepseek-chat".into(),
                "deepseek-reasoner".into(),
                "qwen3-coder-plus".into(),
                "glm-4.7".into(),
                "kimi-k2.5".into(),
                "MiniMax-M2.5".into(),
            ],
        ),
    };
    if let Some(ref model) = default_model
        && !models.contains(model)
    {
        models.insert(0, model.clone());
    }
    let (profile_path, env) = workshop_runtime::profile::redacted(kind);
    HarnessStatus {
        kind,
        binary: binary.to_string_lossy().to_string(),
        available,
        version,
        default_model,
        models,
        active_agents,
        profile_path,
        env,
    }
}
impl Runtime {
    fn live(&self) -> Option<&LiveRuntime> {
        match self {
            Self::Live(live) => Some(live),
            Self::Stub => None,
        }
    }
    pub fn quota_bins(&self) -> Option<(PathBuf, PathBuf)> {
        self.live()
            .map(|l| (l.settings.agy.clone(), l.settings.codex.clone()))
    }
    #[cfg(test)]
    pub fn new(config: &mut config::Config) -> Self {
        let Some(mut settings) = config.runtime.take() else {
            return Self::Stub;
        };
        let url = default_url(&mut settings, config);
        Self::Live(LiveRuntime {
            hosts: host::HostPool::local(config.dir.clone()),
            settings,
            dir: config.dir.clone(),
            url,
            stopping: Default::default(),
        })
    }
    pub async fn connect(config: &mut config::Config, since_seq: u64) -> crate::Result<Self> {
        let Some(mut settings) = config.runtime.take() else {
            return Ok(Self::Stub);
        };
        let url = default_url(&mut settings, config);
        let hosts = host::HostPool::connect(config.dir.clone(), since_seq).await?;
        Ok(Self::Live(LiveRuntime {
            hosts,
            settings,
            dir: config.dir.clone(),
            url,
            stopping: Default::default(),
        }))
    }
    pub(crate) fn hosts(&self) -> Option<&host::HostPool> {
        self.live().map(|l| &l.hosts)
    }
    pub fn take_stopping(&self, id: LeaseId) -> bool {
        self.live().is_some_and(|l| l.stopping.take(id))
    }
    pub fn take_migrating(&self, id: LeaseId) -> bool {
        self.hosts().is_some_and(|h| h.take_migrating(id))
    }
    pub fn is_remote(&self) -> bool {
        self.hosts().is_some_and(|h| h.active().is_remote())
    }
    pub fn is_connected(&self) -> bool {
        self.hosts().is_none_or(|h| h.active().is_connected())
    }
    pub fn runtime_host_pid(&self) -> Option<u32> {
        self.hosts().and_then(|h| h.active().host_pid())
    }
    pub fn runtime_protocol_version(&self) -> Option<u32> {
        self.hosts().and_then(|h| h.active().protocol_version())
    }
    pub fn runtime_last_seq(&self) -> Option<u64> {
        self.hosts().and_then(|h| h.active().last_seq())
    }
    pub fn initial_agents(&self) -> Vec<AgentSessionInfo> {
        self.hosts()
            .map(|h| h.active().initial_agents())
            .unwrap_or_default()
    }
    pub fn draining_status(&self) -> (Option<u32>, usize) {
        self.hosts()
            .map(host::HostPool::draining_status)
            .unwrap_or((None, 0))
    }
    pub fn is_draining_agent(&self, agent_id: AgentId) -> bool {
        self.hosts().is_some_and(|h| h.is_draining_agent(agent_id))
    }
    pub fn subscribe(&self) -> Option<broadcast::Receiver<RuntimeEvent>> {
        self.hosts().map(host::HostPool::subscribe)
    }
    pub async fn probe_harnesses(&self, counts: HashMap<HarnessKind, usize>) -> Vec<HarnessStatus> {
        let codex_active = counts.get(&HarnessKind::Codex).copied().unwrap_or(0);
        let agy_active = counts.get(&HarnessKind::Antigravity).copied().unwrap_or(0);
        let Self::Live(live) = self else {
            return stub_harnesses(
                codex_active,
                agy_active,
                counts.get(&HarnessKind::Pi).copied().unwrap_or(0),
            );
        };
        let codex = live.settings.codex.clone();
        let agy = live.settings.agy.clone();
        let pi = live.settings.pi.clone();
        let pi_active = counts.get(&HarnessKind::Pi).copied().unwrap_or(0);
        tokio::task::spawn_blocking(move || {
            vec![
                probe_one(HarnessKind::Codex, &codex, codex_active),
                probe_one(HarnessKind::Antigravity, &agy, agy_active),
                probe_one(HarnessKind::Pi, &pi, pi_active),
            ]
        })
        .await
        .unwrap_or_default()
    }
    pub async fn shutdown(&self, shutdown_host: bool) {
        if let Some(live) = self.live() {
            live.hosts.shutdown(shutdown_host).await;
        }
    }
}
const FEEDBACK_PRIMER: &str = "Platform feedback: if you hit genuine recurring friction—missing stable context, slow or broken internal tools, or a missing handle—fire-and-forget `workshop report --kind context|tool|gap|friction --title \"...\" --detail \"...\"` (max 1-2 per task; stay on your assigned task and do not wait for a reply).";
pub(crate) fn role_notes(feedback_enabled: bool, hierarchy: &HierarchyHint) -> Vec<String> {
    let mut notes = Vec::new();
    if feedback_enabled {
        notes.push(FEEDBACK_PRIMER.into());
    }
    match hierarchy {
        HierarchyHint::None => {}
        HierarchyHint::Secretary => notes.push(format!(
            "You are the Workshop Secretary Chief-of-Staff. Use `workshop secretary radar`, `workshop secretary dispatch`, `workshop secretary dispatches`, `workshop group wake set|list|cancel`, and `workshop group hint cadence`. The human still chats directly with L1 Leaders, so check `last_human_at` before interrupting. Prefer `when_idle` with `auto_deliver` to minimize wakeups. {}",
            workshop_core::SECRETARY_BOUNDARY
        )),
        HierarchyHint::L1Leader => notes.push("You may delegate bounded, verifiable work to child groups at max depth 2 via `workshop group create --title ... --template ... --prompt ...`, then inspect or steer them with `workshop group {list,show,retire}` and `workshop agent prompt --group <child_id>`.".into()),
        HierarchyHint::L2Leader { parent_title, parent_id } => notes.push(format!("You are an L2 leader under parent {} ({}). Max depth is 2. Keep execution chatter local and report upward with `workshop group report-up --kind progress|done|blocked|decide --summary ...`.", parent_title, parent_id)),
    }
    notes
}
fn compose_context(
    context: Option<&str>,
    feedback_enabled: bool,
    hierarchy: &HierarchyHint,
) -> Option<String> {
    let mut parts = role_notes(feedback_enabled, hierarchy);
    if let Some(text) = context.map(str::trim).filter(|s| !s.is_empty()) {
        let clean = text
            .split_once("<workshop-fork-thread>")
            .map_or(text, |(head, _)| head)
            .trim();
        if !clean.is_empty() {
            parts.push(clean.into());
        }
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}
fn fork_thread(c: Option<&str>) -> Option<String> {
    c?.split_once("<workshop-fork-thread>")?
        .1
        .split('<')
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}
fn default_url(settings: &mut config::Settings, config: &config::Config) -> String {
    settings.url.take().unwrap_or_else(|| {
        if config.bind.port() == 9443 {
            format!("https://{}", config.host)
        } else {
            format!("https://{}", config.bind)
        }
    })
}
impl From<io::Error> for Failure {
    fn from(err: io::Error) -> Self {
        let message = err.to_string();
        if message.is_empty() {
            StatusCode::BAD_GATEWAY.into()
        } else {
            Self(StatusCode::BAD_GATEWAY, message)
        }
    }
}
impl RuntimeBridge for Runtime {
    async fn spawn_agent(
        &self,
        agent: &Agent,
        lease: &Lease,
        token: &str,
        root: &Path,
        provider: Option<CodexProvider>,
        feedback_enabled: bool,
        hierarchy: HierarchyHint,
        system_prompt: String,
    ) -> Api<String> {
        let Self::Live(live) = self else {
            return Ok(lease
                .thread_ref
                .clone()
                .unwrap_or_else(|| format!("stub-{}", lease.id)));
        };
        let settings = &live.settings;
        let adapter = match agent.harness {
            HarnessKind::Codex => Adapter::Codex(CodexConfig {
                binary: settings.codex.clone(),
                effort: Some(agent.effort),
                provider,
            }),
            HarnessKind::Antigravity => Adapter::Antigravity(AgyConfig {
                binary: settings.agy.clone(),
                base_dir: live.dir.join("runtime/agy"),
                workshop_bin: settings.workshop.clone(),
                effort: Some(agent.effort),
                compact_default: Some(compact_default(&hierarchy)),
            }),
            HarnessKind::Pi => Adapter::Pi(PiConfig {
                binary: settings.pi.clone(),
                base_dir: live.dir.join("runtime/pi"),
                effort: Some(agent.effort),
                provider,
            }),
        };
        let spec = SpawnSpec {
            agent_id: agent.id,
            lease_id: lease.id,
            group_id: agent.group_id,
            agent_name: agent.name.clone(),
            template_id: agent.template_id,
            tags: agent.tags.clone(),
            adapter,
            model: agent.model.clone(),
            cwd: root.to_path_buf(),
            repo_root: agent.repo_root.clone(),
            base_branch: agent.base_branch.clone(),
            worktree_root: agent.worktree_path.clone(),
            worktree_branch: agent.branch.clone(),
            thread_ref: lease.thread_ref.clone(),
            fork_from_thread: lease
                .thread_ref
                .is_none()
                .then(|| fork_thread(agent.context.as_deref()))
                .flatten(),
            api_url: live.url.clone(),
            lease_token: token.into(),
            ca_cert: CertPaths::new(&live.dir).ca_cert,
            system_prompt: Some(system_prompt),
            context: compose_context(agent.context.as_deref(), feedback_enabled, &hierarchy),
            cancel_grace: Duration::from_secs(5),
        };
        live.hosts.untrack_draining(agent.id);
        Ok(live.hosts.active().spawn_agent(spec).await?.thread_ref)
    }
    async fn prompt(&self, agent: &Agent, text: String, steer: bool) -> Api<TurnState> {
        let Self::Live(live) = self else {
            return Ok(TurnState::Accepted);
        };
        let (sup, on_draining) = live.hosts.supervisor_for(agent.id);
        if on_draining && !steer && crate::inbox::idle(agent.turn_state) {
            return Err(Failure(
                StatusCode::CONFLICT,
                "agent is migrating to active runtime host".into(),
            ));
        }
        sup.prompt(agent.id, text, steer).await?;
        Ok(TurnState::Accepted)
    }
    async fn cancel(&self, agent: &Agent) -> Api<()> {
        if let Self::Live(live) = self {
            let (sup, _) = live.hosts.supervisor_for(agent.id);
            sup.cancel(agent.id).await?;
        }
        Ok(())
    }
    async fn stop_agent(&self, agent: &Agent) -> Api<()> {
        let Self::Live(live) = self else {
            return Ok(());
        };
        live.stopping.mark_opt(agent.active_lease);
        let (sup, on_draining) = live.hosts.supervisor_for(agent.id);
        if let Err(e) = sup.stop_agent(agent.id).await
            && e.kind() != io::ErrorKind::BrokenPipe
        {
            live.stopping.clear_opt(agent.active_lease);
            return Err(e.into());
        }
        if on_draining && live.hosts.untrack_draining(agent.id) {
            live.hosts.finish_draining_if_empty().await;
        }
        Ok(())
    }
}
fn stub_harnesses(codex_active: usize, agy_active: usize, pi_active: usize) -> Vec<HarnessStatus> {
    [
        (HarnessKind::Codex, "codex", codex_active),
        (HarnessKind::Antigravity, "agy", agy_active),
        (HarnessKind::Pi, "pi", pi_active),
    ]
    .into_iter()
    .map(|(kind, binary, active_agents)| {
        let (profile_path, env) = workshop_runtime::profile::redacted(kind);
        HarnessStatus {
            kind,
            binary: binary.into(),
            available: true,
            version: Some("stub".into()),
            default_model: Some("mock".into()),
            models: vec!["mock".into()],
            active_agents,
            profile_path,
            env,
        }
    })
    .collect()
}
#[cfg(test)]
mod tests;
