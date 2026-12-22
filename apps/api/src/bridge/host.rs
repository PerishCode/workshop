use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::{
    sync::broadcast::{self, error::RecvError},
    task::JoinHandle,
};
use workshop_core::{AgentId, LeaseId};
use workshop_runtime::{AgentSessionInfo, RuntimeEvent, Supervisor};
const ROLLING_FILE: &str = "runtime-rolling.json";
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollingHandoff {
    pub active_socket: PathBuf,
    #[serde(default)]
    pub active_last_seq: u64,
    pub draining_socket: PathBuf,
    #[serde(default)]
    pub draining_last_seq: u64,
    #[serde(default)]
    pub draining_agents: Vec<AgentId>,
}
pub struct DrainingHost {
    pub supervisor: Supervisor,
    pub socket_path: PathBuf,
    pub agents: HashSet<AgentId>,
    forwarder: JoinHandle<()>,
}
impl Drop for DrainingHost {
    fn drop(&mut self) {
        self.forwarder.abort();
    }
}
pub struct EventHub {
    tx: broadcast::Sender<RuntimeEvent>,
    initial_rx: Mutex<Option<broadcast::Receiver<RuntimeEvent>>>,
    active_task: JoinHandle<()>,
}
impl EventHub {
    pub fn new(active: &Supervisor) -> Self {
        let (tx, rx) = broadcast::channel(4096);
        let active_task = spawn_forwarder(active.subscribe(), tx.clone());
        Self {
            tx,
            initial_rx: Mutex::new(Some(rx)),
            active_task,
        }
    }
    pub fn attach(&self, rx: broadcast::Receiver<RuntimeEvent>) -> JoinHandle<()> {
        spawn_forwarder(rx, self.tx.clone())
    }
    pub fn subscribe(&self) -> broadcast::Receiver<RuntimeEvent> {
        self.initial_rx
            .lock()
            .unwrap()
            .take()
            .unwrap_or_else(|| self.tx.subscribe())
    }
}
impl Drop for EventHub {
    fn drop(&mut self) {
        self.active_task.abort();
    }
}
async fn forward_events(
    mut rx: broadcast::Receiver<RuntimeEvent>,
    tx: broadcast::Sender<RuntimeEvent>,
) {
    loop {
        match rx.recv().await {
            Ok(event) => drop(tx.send(event)),
            Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => break,
        }
    }
}
fn spawn_forwarder(
    rx: broadcast::Receiver<RuntimeEvent>,
    tx: broadcast::Sender<RuntimeEvent>,
) -> JoinHandle<()> {
    tokio::spawn(forward_events(rx, tx))
}
pub struct HostPool {
    active: Supervisor,
    active_socket: Option<PathBuf>,
    draining: Mutex<Option<DrainingHost>>,
    events: Option<EventHub>,
    dir: PathBuf,
    migrating: super::log::StopTracker,
}
impl HostPool {
    #[cfg(test)]
    pub fn local(dir: PathBuf) -> Self {
        Self {
            active: Supervisor::new(),
            active_socket: None,
            draining: Mutex::new(None),
            events: None,
            dir,
            migrating: Default::default(),
        }
    }
    pub async fn connect(dir: PathBuf, since_seq: u64) -> crate::Result<Self> {
        let (active, active_socket, draining, events) = if use_inproc() {
            let active = Supervisor::new();
            let events = EventHub::new(&active);
            (active, None, None, events)
        } else {
            connect_dual(&dir, since_seq).await?
        };
        Ok(Self {
            active,
            active_socket,
            draining: Mutex::new(draining),
            events: Some(events),
            dir,
            migrating: Default::default(),
        })
    }
    pub fn active(&self) -> &Supervisor {
        &self.active
    }
    pub fn subscribe(&self) -> broadcast::Receiver<RuntimeEvent> {
        match &self.events {
            Some(hub) => hub.subscribe(),
            None => self.active.subscribe(),
        }
    }
    pub fn draining_status(&self) -> (Option<u32>, usize) {
        match self.draining.lock().unwrap().as_ref() {
            Some(host) => (host.supervisor.host_pid(), host.agents.len()),
            None => (None, 0),
        }
    }
    pub fn is_draining_agent(&self, agent_id: AgentId) -> bool {
        self.draining
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|host| host.agents.contains(&agent_id))
    }
    pub fn draining_initial_agents(&self) -> Vec<AgentSessionInfo> {
        self.draining
            .lock()
            .unwrap()
            .as_ref()
            .map(|host| host.supervisor.initial_agents())
            .unwrap_or_default()
    }
    pub fn can_roll(&self) -> bool {
        self.active.is_remote()
            && self.active.is_connected()
            && self.active_socket.is_some()
            && self.draining.lock().unwrap().is_none()
            && self.active.capabilities().iter().any(|c| c == "drain")
    }
    pub fn supervisor_for(&self, agent_id: AgentId) -> (Supervisor, bool) {
        let guard = self.draining.lock().unwrap();
        if let Some(host) = guard.as_ref()
            && host.agents.contains(&agent_id)
        {
            return (host.supervisor.clone(), true);
        }
        (self.active.clone(), false)
    }
    pub fn take_migrating(&self, id: LeaseId) -> bool {
        self.migrating.take(id)
    }
    pub fn untrack_draining(&self, agent_id: AgentId) -> bool {
        let mut guard = self.draining.lock().unwrap();
        let Some(host) = guard.as_mut() else {
            return false;
        };
        host.agents.remove(&agent_id);
        host.agents.is_empty()
    }
    pub async fn stop_draining_agent(
        &self,
        agent_id: AgentId,
        lease_id: Option<LeaseId>,
    ) -> io::Result<()> {
        self.migrating.mark_opt(lease_id);
        let sup = {
            let guard = self.draining.lock().unwrap();
            guard
                .as_ref()
                .filter(|host| host.agents.contains(&agent_id))
                .map(|host| host.supervisor.clone())
        };
        if let Some(sup) = sup
            && let Err(err) = sup.stop_agent(agent_id).await
            && !matches!(
                err.kind(),
                io::ErrorKind::BrokenPipe | io::ErrorKind::NotFound
            )
        {
            self.migrating.clear_opt(lease_id);
            return Err(err);
        }
        self.untrack_draining(agent_id);
        Ok(())
    }
    pub async fn finish_draining_if_empty(&self) -> bool {
        let taken = {
            let mut guard = self.draining.lock().unwrap();
            guard.take_if(|host| host.agents.is_empty())
        };
        let Some(host) = taken else {
            return false;
        };
        let _ = host.supervisor.drain().await;
        drop(host);
        if let Some(ref sock) = self.active_socket {
            sync_active_links(&self.dir, sock, self.active.host_pid());
        }
        true
    }
    pub async fn prepare_rolling(&self, draining_agents: Vec<AgentId>) -> crate::Result<bool> {
        let Some(old_socket) = self.active_socket.clone() else {
            return Ok(false);
        };
        self.active.drain().await?;
        let handoff = RollingHandoff {
            active_socket: next_gen_socket(&self.dir),
            active_last_seq: 0,
            draining_socket: old_socket,
            draining_last_seq: self.active.last_seq().unwrap_or(0),
            draining_agents,
        };
        save_rolling(&self.dir, &handoff)?;
        Ok(true)
    }
    pub fn save_current_rolling(&self) {
        let Some(ref active_socket) = self.active_socket else {
            return;
        };
        let guard = self.draining.lock().unwrap();
        let Some(host) = guard.as_ref() else {
            return;
        };
        let handoff = RollingHandoff {
            active_socket: active_socket.clone(),
            active_last_seq: self.active.last_seq().unwrap_or(0),
            draining_socket: host.socket_path.clone(),
            draining_last_seq: host.supervisor.last_seq().unwrap_or(0),
            draining_agents: host.agents.iter().copied().collect(),
        };
        let _ = save_rolling(&self.dir, &handoff);
    }
    pub fn clear_rolling(&self) {
        let _ = fs::remove_file(self.dir.join(ROLLING_FILE));
    }
    pub async fn shutdown(&self, shutdown_host: bool) {
        if !shutdown_host && self.active.is_remote() {
            return;
        }
        let _ = self.active.shutdown_host().await;
        let draining = self.draining.lock().unwrap().take();
        if let Some(host) = draining {
            let _ = host.supervisor.shutdown_host().await;
        }
    }
}
type Connected = (Supervisor, Option<PathBuf>, Option<DrainingHost>, EventHub);
pub fn use_inproc() -> bool {
    env::var("WORKSHOP_RUNTIME_HOST")
        .map(|value| value.eq_ignore_ascii_case("inproc"))
        .unwrap_or(false)
}
pub fn save_rolling(state_dir: &Path, handoff: &RollingHandoff) -> io::Result<()> {
    fs::create_dir_all(state_dir)?;
    let path = state_dir.join(ROLLING_FILE);
    let tmp = state_dir.join(format!("{ROLLING_FILE}.tmp"));
    let data = serde_json::to_vec(handoff)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))?;
    fs::write(&tmp, data)?;
    set_private_mode(&tmp);
    fs::rename(&tmp, &path)
}
pub fn take_rolling(state_dir: &Path) -> Option<RollingHandoff> {
    let path = state_dir.join(ROLLING_FILE);
    let data = fs::read(&path).ok()?;
    let _ = fs::remove_file(&path);
    serde_json::from_slice(&data).ok()
}
pub fn next_gen_socket(state_dir: &Path) -> PathBuf {
    let max_gen = fs::read_dir(state_dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| parse_gen_number(&e.file_name().to_string_lossy()))
        .max()
        .unwrap_or(0);
    state_dir.join(format!("runtime-g{}.sock", max_gen + 1))
}
fn parse_gen_number(name: &str) -> Option<u64> {
    let rest = name.strip_prefix("runtime-g")?;
    let digits = rest
        .strip_suffix(".sock")
        .or_else(|| rest.strip_suffix(".pid"))
        .or_else(|| rest.strip_suffix(".lock"))?;
    digits.parse::<u64>().ok()
}
fn resolve_current_socket(state_dir: &Path) -> Option<PathBuf> {
    let link = state_dir.join("runtime.sock");
    if !fs::symlink_metadata(&link).ok()?.file_type().is_symlink() {
        return Some(link);
    }
    Some(state_dir.join(fs::read_link(&link).ok()?))
}
fn sync_active_links(state_dir: &Path, socket_path: &Path, pid: Option<u32>) {
    if let Some(pid) = pid {
        let pid_path = state_dir.join("runtime.pid");
        let _ = fs::write(&pid_path, format!("{pid}\n"));
        set_private_mode(&pid_path);
    }
    let link = state_dir.join("runtime.sock");
    let can_replace = socket_path != link
        && fs::symlink_metadata(&link)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(true);
    #[cfg(unix)]
    if can_replace {
        let target = socket_path.strip_prefix(state_dir).unwrap_or(socket_path);
        let tmp = state_dir.join("runtime.sock.tmp");
        let _ = fs::remove_file(&tmp);
        if std::os::unix::fs::symlink(target, &tmp).is_ok() {
            let _ = fs::rename(&tmp, &link);
        }
    }
}
async fn connect_dual(state_dir: &Path, since_seq: u64) -> crate::Result<Connected> {
    if let Some(rolling) = take_rolling(state_dir) {
        let draining_sup =
            Supervisor::connect_host(&rolling.draining_socket, rolling.draining_last_seq)
                .await
                .ok();
        let active =
            ensure_host_path(state_dir, rolling.active_last_seq, &rolling.active_socket).await?;
        sync_active_links(state_dir, &rolling.active_socket, active.host_pid());
        let events = EventHub::new(&active);
        let draining = match draining_sup {
            Some(sup) => build_draining(sup, rolling.draining_socket, &events).await,
            None => None,
        };
        return Ok((active, Some(rolling.active_socket), draining, events));
    }
    let (active, active_socket) = ensure_host(state_dir, since_seq).await?;
    let events = EventHub::new(&active);
    Ok((active, Some(active_socket), None, events))
}
async fn build_draining(
    sup: Supervisor,
    socket_path: PathBuf,
    events: &EventHub,
) -> Option<DrainingHost> {
    let agents: HashSet<AgentId> = sup
        .initial_agents()
        .into_iter()
        .map(|info| info.agent_id)
        .collect();
    if agents.is_empty() {
        let _ = sup.drain().await;
        return None;
    }
    let forwarder = events.attach(sup.subscribe());
    Some(DrainingHost {
        supervisor: sup,
        socket_path,
        agents,
        forwarder,
    })
}
async fn ensure_host(state_dir: &Path, since_seq: u64) -> crate::Result<(Supervisor, PathBuf)> {
    if let Some(existing) = resolve_current_socket(state_dir)
        && let Ok(supervisor) = Supervisor::connect_host(&existing, since_seq).await
    {
        sync_active_links(state_dir, &existing, supervisor.host_pid());
        return Ok((supervisor, existing));
    }
    let socket_path = next_gen_socket(state_dir);
    let supervisor = ensure_host_path(state_dir, since_seq, &socket_path).await?;
    sync_active_links(state_dir, &socket_path, supervisor.host_pid());
    Ok((supervisor, socket_path))
}
pub async fn ensure_host_path(
    state_dir: &Path,
    since_seq: u64,
    socket_path: &Path,
) -> crate::Result<Supervisor> {
    if let Ok(supervisor) = Supervisor::connect_host(socket_path, since_seq).await {
        return Ok(supervisor);
    }
    fs::create_dir_all(state_dir)?;
    let log_path = state_dir.join("runtime-host.log");
    super::log::rotate_if_large(&log_path, 10 * 1024 * 1024);
    let log_file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?;
    let mut cmd = Command::new(env::current_exe()?);
    cmd.args(["--runtime-host", "--state-dir"])
        .arg(state_dir)
        .arg("--socket")
        .arg(socket_path)
        .arg("--pid")
        .arg(socket_path.with_extension("pid"))
        .stdin(Stdio::null())
        .stdout(log_file.try_clone()?)
        .stderr(log_file);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn()?;
    wait_for_host(&mut child, socket_path, since_seq, &log_path).await
}
async fn wait_for_host(
    child: &mut std::process::Child,
    socket_path: &Path,
    since_seq: u64,
    log_path: &Path,
) -> crate::Result<Supervisor> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(supervisor) = Supervisor::connect_host(socket_path, since_seq).await {
            return Ok(supervisor);
        }
        if let Some(status) = child.try_wait()? {
            if let Some(supervisor) = connect_after_exit(socket_path, since_seq).await {
                return Ok(supervisor);
            }
            let detail = read_log_tail(log_path);
            let msg = if detail.is_empty() {
                format!("runtime host exited early: {status}")
            } else {
                format!("runtime host exited early: {status}: {detail}")
            };
            return Err(io::Error::other(msg).into());
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "timed out waiting for runtime host socket",
            )
            .into());
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}
fn set_private_mode(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}
fn read_log_tail(path: &Path) -> String {
    fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|trimmed| !trimmed.is_empty())
        .map(|trimmed| super::log::format_turn_error(&trimmed))
        .unwrap_or_default()
}
async fn connect_after_exit(socket_path: &Path, since_seq: u64) -> Option<Supervisor> {
    for _ in 0..5 {
        if let Ok(supervisor) = Supervisor::connect_host(socket_path, since_seq).await {
            return Some(supervisor);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Supervisor::connect_host(socket_path, since_seq).await.ok()
}
