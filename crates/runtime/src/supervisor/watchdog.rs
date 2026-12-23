use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::{Instant, Interval, MissedTickBehavior, interval_at};

const DEFAULT_POLL: Duration = Duration::from_secs(2);
const DEFAULT_IDLE: Duration = Duration::from_secs(60);

#[cfg(unix)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SocketId {
    dev: u64,
    ino: u64,
}

#[cfg(not(unix))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SocketId;

pub(super) struct SocketGuard {
    pub(super) socket_path: PathBuf,
    pub(super) socket_id: SocketId,
    pub(super) pid_path: PathBuf,
    pub(super) _lock: File,
}

impl Drop for SocketGuard {
    fn drop(&mut self) {
        if socket_matches(&self.socket_path, self.socket_id) {
            let _ = std::fs::remove_file(&self.socket_path);
        }
        if pid_matches(&self.pid_path, std::process::id()) {
            let _ = std::fs::remove_file(&self.pid_path);
        }
    }
}

pub(super) struct Watchdog {
    socket_path: PathBuf,
    expected_socket: SocketId,
    poll: Duration,
    idle_timeout: Duration,
    idle_since: Option<Instant>,
}

impl Watchdog {
    pub(super) fn from_env(socket_path: PathBuf, expected_socket: SocketId) -> Self {
        Self {
            socket_path,
            expected_socket,
            poll: poll_interval(),
            idle_timeout: idle_timeout(),
            idle_since: None,
        }
    }

    pub(super) fn interval(&self) -> Interval {
        let mut timer = interval_at(Instant::now() + self.poll, self.poll);
        timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
        timer
    }

    pub(super) fn should_exit(&mut self, has_client: bool, has_agents: bool) -> bool {
        if !socket_matches(&self.socket_path, self.expected_socket) {
            return true;
        }
        if has_client || has_agents {
            self.idle_since = None;
            return false;
        }
        let now = Instant::now();
        let started = *self.idle_since.get_or_insert(now);
        now.duration_since(started) >= self.idle_timeout
    }
}

pub(super) fn capture_socket(path: &Path) -> io::Result<SocketId> {
    let meta = std::fs::symlink_metadata(path)?;
    Ok(metadata_id(&meta))
}

pub(super) fn socket_matches(path: &Path, expected: SocketId) -> bool {
    std::fs::symlink_metadata(path)
        .ok()
        .is_some_and(|meta| metadata_id(&meta) == expected)
}

pub(super) fn pid_matches(path: &Path, pid: u32) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .is_some_and(|raw| raw.trim().parse::<u32>().ok() == Some(pid))
}

#[cfg(unix)]
fn metadata_id(meta: &std::fs::Metadata) -> SocketId {
    use std::os::unix::fs::MetadataExt;
    SocketId {
        dev: meta.dev(),
        ino: meta.ino(),
    }
}

#[cfg(not(unix))]
fn metadata_id(_meta: &std::fs::Metadata) -> SocketId {
    SocketId
}

fn env_u64(key: &str) -> Option<u64> {
    std::env::var(key).ok()?.trim().parse::<u64>().ok()
}

fn poll_interval() -> Duration {
    env_u64("WORKSHOP_RUNTIME_HOST_WATCHDOG_MS")
        .map(|ms| Duration::from_millis(ms.max(1)))
        .unwrap_or(DEFAULT_POLL)
}

fn idle_timeout() -> Duration {
    if let Some(ms) = env_u64("WORKSHOP_RUNTIME_HOST_IDLE_MS") {
        return Duration::from_millis(ms);
    }
    if let Some(secs) = env_u64("WORKSHOP_RUNTIME_HOST_IDLE_SECS") {
        return Duration::from_secs(secs);
    }
    DEFAULT_IDLE
}

#[cfg(unix)]
pub(super) async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut sigterm = signal(SignalKind::terminate()).ok();
    let ctrl_c = tokio::signal::ctrl_c();
    match sigterm.as_mut() {
        Some(term) => {
            tokio::select! {
                _ = ctrl_c => {}
                _ = term.recv() => {}
            }
        }
        None => {
            let _ = ctrl_c.await;
        }
    }
}

#[cfg(not(unix))]
pub(super) async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Adapter, AgyConfig, SpawnSpec, Supervisor, SupervisorMode,
        supervisor::host::run_host_with_ready,
    };
    use tokio::{
        sync::{Mutex, oneshot},
        task::JoinHandle,
        time::timeout,
    };
    use workshop_core::{AgentId, GroupId, LeaseId};

    static ENV_LOCK: Mutex<()> = Mutex::const_new(());

    struct EnvGuard(Vec<(&'static str, Option<String>)>);

    fn set_env(key: &str, value: &str) {
        unsafe { std::env::set_var(key, value) };
    }

    impl EnvGuard {
        fn set(vars: &[(&'static str, &str)]) -> Self {
            let mut saved = Vec::with_capacity(vars.len());
            for (key, value) in vars {
                saved.push((*key, std::env::var(key).ok()));
                set_env(key, value);
            }
            Self(saved)
        }
    }

    fn restore_env(key: &str, prior: Option<String>) {
        match prior {
            Some(val) => set_env(key, &val),
            None => unsafe { std::env::remove_var(key) },
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            for (key, prior) in self.0.drain(..).rev() {
                restore_env(key, prior);
            }
        }
    }

    fn stub_spec(dir: &Path) -> SpawnSpec {
        SpawnSpec {
            agent_id: AgentId::new(),
            lease_id: LeaseId::new(),
            group_id: GroupId::new(),
            agent_name: "Leader".into(),
            template_id: None,
            tags: Vec::new(),
            adapter: Adapter::Antigravity(AgyConfig::default()),
            model: "stub-model".into(),
            cwd: dir.to_path_buf(),
            repo_root: None,
            base_branch: None,
            worktree_root: None,
            worktree_branch: None,
            thread_ref: None,
            fork_from_thread: None,
            api_url: "https://127.0.0.1:0".into(),
            lease_token: "token".into(),
            ca_cert: dir.join("ca.pem"),
            system_prompt: None,
            root_secretary_leader: false,
            context: None,
            cancel_grace: Duration::from_secs(2),
        }
    }

    async fn start_host(sock: &Path, pid: &Path) -> JoinHandle<io::Result<()>> {
        let (ready_tx, ready_rx) = oneshot::channel();
        let sock = sock.to_path_buf();
        let pid = pid.to_path_buf();
        let task = tokio::spawn(run_host_with_ready(
            sock,
            pid,
            SupervisorMode::Stub,
            Some(ready_tx),
        ));
        timeout(Duration::from_secs(3), ready_rx)
            .await
            .unwrap()
            .unwrap();
        task
    }

    #[tokio::test]
    async fn exits_when_socket_removed() {
        let _lock = ENV_LOCK.lock().await;
        let _env = EnvGuard::set(&[
            ("WORKSHOP_RUNTIME_HOST_WATCHDOG_MS", "40"),
            ("WORKSHOP_RUNTIME_HOST_IDLE_MS", "60000"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("runtime.sock");
        let pid = dir.path().join("runtime.pid");
        let host = start_host(&sock, &pid).await;

        std::fs::remove_file(&sock).unwrap();
        timeout(Duration::from_secs(1), host)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn exits_when_socket_replaced() {
        let _lock = ENV_LOCK.lock().await;
        let _env = EnvGuard::set(&[
            ("WORKSHOP_RUNTIME_HOST_WATCHDOG_MS", "40"),
            ("WORKSHOP_RUNTIME_HOST_IDLE_MS", "60000"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("runtime.sock");
        let pid = dir.path().join("runtime.pid");
        let host = start_host(&sock, &pid).await;

        std::fs::remove_file(&sock).unwrap();
        std::fs::write(&sock, "replaced").unwrap();
        timeout(Duration::from_secs(1), host)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(sock.exists());
    }

    #[tokio::test]
    async fn exits_after_idle_when_empty_and_disconnected() {
        let _lock = ENV_LOCK.lock().await;
        let _env = EnvGuard::set(&[
            ("WORKSHOP_RUNTIME_HOST_WATCHDOG_MS", "25"),
            ("WORKSHOP_RUNTIME_HOST_IDLE_MS", "120"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("runtime.sock");
        let pid = dir.path().join("runtime.pid");
        let host = start_host(&sock, &pid).await;

        let client = Supervisor::connect_host(&sock, 0).await.unwrap();
        assert!(client.is_connected());
        let disconnected = Instant::now();
        drop(client);

        timeout(Duration::from_secs(2), host)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(disconnected.elapsed() >= Duration::from_millis(100));
        assert!(!sock.exists());
    }

    #[tokio::test]
    async fn stays_alive_while_disconnected_with_active_agent() {
        let _lock = ENV_LOCK.lock().await;
        let _env = EnvGuard::set(&[
            ("WORKSHOP_RUNTIME_HOST_WATCHDOG_MS", "25"),
            ("WORKSHOP_RUNTIME_HOST_IDLE_MS", "120"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("runtime.sock");
        let pid = dir.path().join("runtime.pid");
        let host = start_host(&sock, &pid).await;

        let client = Supervisor::connect_host(&sock, 0).await.unwrap();
        let info = client.spawn_agent(stub_spec(dir.path())).await.unwrap();
        drop(client);

        tokio::time::sleep(Duration::from_millis(320)).await;
        assert!(!host.is_finished());

        let reconnected = Supervisor::connect_host(&sock, 0).await.unwrap();
        assert_eq!(reconnected.active_agents().await, vec![info]);
        drop(reconnected);

        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!host.is_finished());

        std::fs::remove_file(&sock).unwrap();
        timeout(Duration::from_secs(1), host)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}
