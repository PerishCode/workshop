mod client;
pub mod host;
pub mod protocol;
mod watchdog;

use super::*;
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex, Weak},
};
use workshop_core::TurnState;

pub use client::HostClient;
pub use protocol::PROTOCOL_VERSION;

pub type Reply = oneshot::Sender<Result<()>>;
pub enum Action {
    Prompt(String, bool),
    Cancel,
    Stop,
}
pub type Inbox = mpsc::Receiver<(Action, Reply)>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SupervisorMode {
    #[default]
    Live,
    Stub,
}

struct AgentHandle {
    lease: LeaseId,
    sender: mpsc::Sender<(Action, Reply)>,
    info: Option<AgentSessionInfo>,
}
type Registry = Arc<Mutex<HashMap<AgentId, AgentHandle>>>;

#[derive(Clone)]
struct LocalSupervisor {
    mode: SupervisorMode,
    agents: Registry,
    events: broadcast::Sender<RuntimeEvent>,
    limit: Duration,
}

impl LocalSupervisor {
    fn new() -> Self {
        Self::with_mode(SupervisorMode::Live)
    }

    fn with_mode(mode: SupervisorMode) -> Self {
        Self {
            mode,
            agents: Registry::default(),
            events: broadcast::channel(2048).0,
            limit: Duration::from_secs(600),
        }
    }

    fn timeout(mut self, limit: Duration) -> Self {
        self.limit = limit;
        self
    }

    fn subscribe(&self) -> broadcast::Receiver<RuntimeEvent> {
        self.events.subscribe()
    }

    fn registered(&self) -> Vec<AgentId> {
        self.agents.lock().unwrap().keys().copied().collect()
    }

    async fn active_agents(&self) -> Vec<AgentSessionInfo> {
        self.agents
            .lock()
            .unwrap()
            .values()
            .filter_map(|agent| agent.info.clone())
            .collect()
    }

    fn insert_agent(&self, spec: &SpawnSpec, sender: mpsc::Sender<(Action, Reply)>) -> Result<()> {
        let mut agents = self.agents.lock().unwrap();
        let in_use = agents.contains_key(&spec.agent_id)
            || agents.values().any(|a| a.lease == spec.lease_id);
        if in_use {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "agent or lease already in use",
            ));
        }
        let handle = AgentHandle {
            sender,
            lease: spec.lease_id,
            info: None,
        };
        agents.insert(spec.agent_id, handle);
        Ok(())
    }

    async fn spawn_agent(&self, spec: SpawnSpec) -> Result<AgentSessionInfo> {
        let agent_id = spec.agent_id;
        let lease_id = spec.lease_id;
        let (sender, inbox) = mpsc::channel(64);
        self.insert_agent(&spec, sender)?;
        let (ready, wait) = oneshot::channel();
        let agents = Arc::downgrade(&self.agents);
        let events = self.events.clone();
        let limit = self.limit;
        match self.mode {
            SupervisorMode::Live => {
                tokio::spawn(run_agent(spec, agents, events, inbox, ready, limit));
            }
            SupervisorMode::Stub => {
                tokio::spawn(run_stub_agent(spec, agents, events, inbox, ready));
            }
        }
        let info = wait.await.map_err(|_| closed())??;
        let mut agents = self.agents.lock().unwrap();
        let agent = agents
            .get_mut(&agent_id)
            .filter(|a| a.lease == lease_id)
            .ok_or_else(closed)?;
        agent.info = Some(info.clone());
        Ok(info)
    }

    async fn dispatch(&self, agent_id: AgentId, action: Action) -> Result<()> {
        let sender = self
            .agents
            .lock()
            .unwrap()
            .get(&agent_id)
            .ok_or_else(closed)?
            .sender
            .clone();
        let (tx, rx) = oneshot::channel();
        sender.send((action, tx)).await.map_err(|_| closed())?;
        tokio::time::timeout(Duration::from_secs(30), rx)
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "supervisor dispatch timed out"))?
            .map_err(|_| closed())?
    }

    async fn prompt(&self, agent_id: AgentId, text: String, steer: bool) -> Result<()> {
        self.dispatch(agent_id, Action::Prompt(text, steer)).await
    }

    async fn cancel(&self, agent_id: AgentId) -> Result<()> {
        self.dispatch(agent_id, Action::Cancel).await
    }

    async fn stop_agent(&self, agent_id: AgentId) -> Result<()> {
        self.dispatch(agent_id, Action::Stop).await
    }

    async fn shutdown(&self) -> Result<()> {
        for agent_id in self.registered() {
            let _ = self.stop_agent(agent_id).await;
        }
        Ok(())
    }
}

#[derive(Clone)]
enum Backend {
    Local(LocalSupervisor),
    Remote(Arc<HostClient>),
}

#[derive(Clone)]
pub struct Supervisor {
    backend: Backend,
}

impl Default for Supervisor {
    fn default() -> Self {
        Self::new()
    }
}

impl Supervisor {
    pub fn new() -> Self {
        Self {
            backend: Backend::Local(LocalSupervisor::new()),
        }
    }

    pub fn stub() -> Self {
        Self {
            backend: Backend::Local(LocalSupervisor::with_mode(SupervisorMode::Stub)),
        }
    }

    pub async fn connect_host(socket_path: &Path, since_seq: u64) -> Result<Self> {
        let client = HostClient::connect(socket_path, since_seq).await?;
        Ok(Self {
            backend: Backend::Remote(Arc::new(client)),
        })
    }

    pub fn timeout(mut self, limit: Duration) -> Self {
        if let Backend::Local(local) = self.backend {
            self.backend = Backend::Local(local.timeout(limit));
        }
        self
    }

    pub fn is_remote(&self) -> bool {
        matches!(self.backend, Backend::Remote(_))
    }

    pub fn is_connected(&self) -> bool {
        match &self.backend {
            Backend::Local(_) => true,
            Backend::Remote(client) => client.is_connected(),
        }
    }

    pub fn host_pid(&self) -> Option<u32> {
        match &self.backend {
            Backend::Local(_) => None,
            Backend::Remote(client) => Some(client.host_pid()),
        }
    }

    pub fn capabilities(&self) -> Vec<String> {
        match &self.backend {
            Backend::Local(_) => Vec::new(),
            Backend::Remote(client) => client.capabilities(),
        }
    }

    pub async fn drain(&self) -> Result<()> {
        match &self.backend {
            Backend::Local(_) => Ok(()),
            Backend::Remote(client) => client.drain().await,
        }
    }

    pub fn protocol_version(&self) -> Option<u32> {
        match &self.backend {
            Backend::Local(_) => None,
            Backend::Remote(client) => Some(client.protocol_version()),
        }
    }

    pub fn last_seq(&self) -> Option<u64> {
        match &self.backend {
            Backend::Local(_) => None,
            Backend::Remote(client) => Some(client.last_seq()),
        }
    }

    pub fn initial_agents(&self) -> Vec<AgentSessionInfo> {
        match &self.backend {
            Backend::Local(_) => Vec::new(),
            Backend::Remote(client) => client.initial_agents().to_vec(),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<RuntimeEvent> {
        match &self.backend {
            Backend::Local(local) => local.subscribe(),
            Backend::Remote(client) => client.subscribe(),
        }
    }

    pub fn registered(&self) -> Vec<AgentId> {
        match &self.backend {
            Backend::Local(local) => local.registered(),
            Backend::Remote(client) => client.registered(),
        }
    }

    pub async fn active_agents(&self) -> Vec<AgentSessionInfo> {
        match &self.backend {
            Backend::Local(local) => local.active_agents().await,
            Backend::Remote(client) => client.active_agents().await,
        }
    }

    pub async fn spawn_agent(&self, spec: SpawnSpec) -> Result<AgentSessionInfo> {
        match &self.backend {
            Backend::Local(local) => local.spawn_agent(spec).await,
            Backend::Remote(client) => client.spawn_agent(spec).await,
        }
    }

    pub async fn prompt(
        &self,
        agent_id: AgentId,
        text: impl Into<String>,
        steer: bool,
    ) -> Result<()> {
        let text = text.into();
        match &self.backend {
            Backend::Local(local) => local.prompt(agent_id, text, steer).await,
            Backend::Remote(client) => client.prompt(agent_id, text, steer).await,
        }
    }

    pub async fn cancel(&self, agent_id: AgentId) -> Result<()> {
        match &self.backend {
            Backend::Local(local) => local.cancel(agent_id).await,
            Backend::Remote(client) => client.cancel(agent_id).await,
        }
    }

    pub async fn stop_agent(&self, agent_id: AgentId) -> Result<()> {
        match &self.backend {
            Backend::Local(local) => local.stop_agent(agent_id).await,
            Backend::Remote(client) => client.stop_agent(agent_id).await,
        }
    }

    pub async fn shutdown_host(&self) -> Result<()> {
        match &self.backend {
            Backend::Local(local) => local.shutdown().await,
            Backend::Remote(client) => client.shutdown_host().await,
        }
    }
}

async fn run_agent(
    spec: SpawnSpec,
    agents: Weak<Mutex<HashMap<AgentId, AgentHandle>>>,
    events: broadcast::Sender<RuntimeEvent>,
    inbox: Inbox,
    ready: oneshot::Sender<Result<AgentSessionInfo>>,
    limit: Duration,
) {
    let agent_id = spec.agent_id;
    let lease_id = spec.lease_id;
    let mut startup = Some(ready);
    let mut stop = None;
    let mut stderr = String::new();
    let outcome = match worker::Worker::launch(spec, events.clone(), inbox, limit) {
        Ok(mut worker) => {
            let result = worker.run(&mut startup).await;
            stderr = worker.close(&mut stop).await;
            result
        }
        Err(e) => Err(e),
    };
    finish_agent(
        agent_id, lease_id, stderr, outcome, &agents, &events, startup, stop,
    );
}

async fn run_stub_agent(
    spec: SpawnSpec,
    agents: Weak<Mutex<HashMap<AgentId, AgentHandle>>>,
    events: broadcast::Sender<RuntimeEvent>,
    mut inbox: Inbox,
    ready: oneshot::Sender<Result<AgentSessionInfo>>,
) {
    let agent_id = spec.agent_id;
    let lease_id = spec.lease_id;
    let info = AgentSessionInfo {
        agent_id,
        lease_id,
        harness: spec.kind(),
        thread_ref: spec
            .thread_ref
            .unwrap_or_else(|| format!("stub-{}", agent_id)),
    };
    let _ = ready.send(Ok(info));
    let mut stop = None;
    while let Some((action, reply)) = inbox.recv().await {
        if !handle_stub_action(action, reply, agent_id, lease_id, &events, &mut stop) {
            break;
        }
    }
    finish_agent(
        agent_id,
        lease_id,
        String::new(),
        Ok(()),
        &agents,
        &events,
        None,
        stop,
    );
}

fn handle_stub_action(
    action: Action,
    reply: Reply,
    agent_id: AgentId,
    lease_id: LeaseId,
    events: &broadcast::Sender<RuntimeEvent>,
    stop: &mut Option<Reply>,
) -> bool {
    match action {
        Action::Prompt(text, _) => {
            let _ = events.send(RuntimeEvent::TurnState {
                agent_id,
                lease_id,
                state: TurnState::Started,
            });
            let _ = events.send(RuntimeEvent::Delta {
                lease_id,
                delta: format!("stub:{text}"),
            });
            let _ = events.send(RuntimeEvent::TurnState {
                agent_id,
                lease_id,
                state: TurnState::Completed,
            });
            let _ = reply.send(Ok(()));
            true
        }
        Action::Cancel => {
            let _ = events.send(RuntimeEvent::TurnState {
                agent_id,
                lease_id,
                state: TurnState::Cancelled,
            });
            let _ = reply.send(Ok(()));
            true
        }
        Action::Stop => {
            *stop = Some(reply);
            false
        }
    }
}

fn finish_agent(
    agent_id: AgentId,
    lease_id: LeaseId,
    stderr: String,
    outcome: Result<()>,
    agents: &Weak<Mutex<HashMap<AgentId, AgentHandle>>>,
    events: &broadcast::Sender<RuntimeEvent>,
    startup: Option<oneshot::Sender<Result<AgentSessionInfo>>>,
    stop: Option<oneshot::Sender<Result<()>>>,
) {
    if let Some(registry) = agents.upgrade() {
        let mut entries = registry.lock().unwrap();
        if entries.get(&agent_id).is_some_and(|a| a.lease == lease_id) {
            entries.remove(&agent_id);
        }
    }
    let _ = events.send(RuntimeEvent::Exited {
        agent_id,
        lease_id,
        stderr,
    });
    if let Some(tx) = startup {
        let _ = tx.send(Err(outcome.err().unwrap_or_else(closed)));
    }
    if let Some(tx) = stop {
        let _ = tx.send(Ok(()));
    }
}

pub fn closed() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "runtime disconnected")
}
