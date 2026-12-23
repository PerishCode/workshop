use crate::*;
use std::{fs, path::PathBuf, sync::Arc};
use tokio::sync::{Mutex, watch};
use workshop_core::*;

mod migrate;
mod notice;
mod recover;

pub use migrate::{finish_draining, migrate_after_turn};
pub use recover::recover;

#[derive(Clone)]
pub struct Target {
    pub exe: PathBuf,
    pub hot: bool,
}

#[derive(Clone)]
pub struct Upgrade {
    pub boot: uuid::Uuid,
    pub started: Clock,
    exe: Option<PathBuf>,
    pub binary: Stamp,
    pub web: Option<Stamp>,
    probe: Arc<Mutex<Option<(Stamp, u32)>>>,
    state: Arc<Mutex<State>>,
    shutdown: watch::Sender<Option<Target>>,
}

struct State {
    kind: UpgradeState,
    error: Option<String>,
    epoch: u64,
    rolling: bool,
}

#[derive(Clone)]
pub struct Stamp {
    pub modified: Option<std::time::SystemTime>,
    pub size: u64,
}

pub struct Request {
    pub force: bool,
    pub when_idle: bool,
    pub timeout: u64,
    pub restart_host: bool,
    pub notify: Option<(GroupId, AgentId)>,
}

type Clock = time::OffsetDateTime;

impl Upgrade {
    pub fn new(config: &config::Config) -> Self {
        let exe = std::env::current_exe().ok();
        let binary = stamp(exe.as_deref());
        let web = config
            .web
            .as_deref()
            .map(|p| stamp(Some(p.join("index.html").as_path())));
        let (shutdown, _) = watch::channel(None);
        Self {
            boot: uuid::Uuid::now_v7(),
            started: Clock::now_utc(),
            exe,
            binary,
            web,
            probe: Arc::new(Mutex::new(None)),
            state: Arc::new(Mutex::new(State {
                kind: UpgradeState::Idle,
                error: None,
                epoch: 0,
                rolling: false,
            })),
            shutdown,
        }
    }

    pub fn subscribe_shutdown(&self) -> watch::Receiver<Option<Target>> {
        self.shutdown.subscribe()
    }
    pub async fn draining(&self) -> bool {
        self.state.lock().await.kind != UpgradeState::Idle
    }
    async fn hot_ready(&self, app: &App, binary_changed: bool) -> bool {
        if !app.bridge.is_remote() || !app.bridge.is_connected() {
            return false;
        }
        let Some(host_proto) = app.bridge.runtime_protocol_version() else {
            return false;
        };
        if !binary_changed {
            return host_proto == workshop_runtime::PROTOCOL_VERSION;
        }
        let Some(ref exe) = self.exe else {
            return false;
        };
        let current = stamp(Some(exe));
        let mut cached = self.probe.lock().await;
        if let Some((cached_stamp, cached_proto)) = cached.as_ref()
            && *cached_stamp == current
        {
            return *cached_proto == host_proto;
        }
        let Some(proto) = probe_binary_protocol(exe).await else {
            return false;
        };
        *cached = Some((current, proto));
        proto == host_proto
    }

    pub async fn status(&self, app: &App) -> Api<DaemonStatus> {
        let (agents, event_seq) = {
            let db = app.db.lock().await;
            (db.active_agents()?, db.latest_event_seq()?)
        };
        let busy_names = agents
            .iter()
            .filter(|a| busy(a.turn_state))
            .map(|a| a.name.clone())
            .collect::<Vec<_>>();
        let binary_changed = stamp(self.exe.as_deref()) != self.binary;
        let current_web = app
            .config
            .web
            .as_deref()
            .map(|p| stamp(Some(p.join("index.html").as_path())));
        let web_changed = current_web
            .as_ref()
            .map(|s| Some(s) != self.web.as_ref())
            .unwrap_or(false);
        let web_version = current_web.and_then(|s| s.version());
        let hot_upgrade_ready = self.hot_ready(app, binary_changed).await;
        let status = if app.bridge.is_remote() && !app.bridge.is_connected() {
            "degraded".into()
        } else {
            "ready".into()
        };
        let state = self.state.lock().await;
        Ok(DaemonStatus {
            status,
            version: env!("CARGO_PKG_VERSION").into(),
            host: app.config.host.clone(),
            harnesses: vec![
                HarnessKind::Codex,
                HarnessKind::Antigravity,
                HarnessKind::Pi,
            ],
            boot_id: self.boot,
            pid: std::process::id(),
            started_at: self.started,
            upgrade_available: binary_changed,
            binary_changed,
            web_changed,
            web_version,
            upgrade_state: state.kind,
            active_agents: agents.len(),
            busy_agents: busy_names.len(),
            busy_names,
            channel_host_pid: bridge::channel::live_pid(&app.config.dir),
            channel_protocol_version: bridge::channel::live_protocol(&app.config.dir).await,
            connected_channels: db_count_channels(&app).await,
            upgrade_error: state.error.clone(),
            event_seq,
            runtime_host_pid: app.bridge.runtime_host_pid(),
            runtime_protocol_version: app.bridge.runtime_protocol_version(),
            hot_upgrade_ready,
        })
    }

    #[cfg(test)]
    pub async fn request(&self, app: App, request: Request) -> Api<DaemonStatus> {
        self.request_mode(app, request, true).await
    }
    pub async fn request_mode(
        &self,
        app: App,
        request: Request,
        rolling: bool,
    ) -> Api<DaemonStatus> {
        let hot_ready = self.hot_ready(&app, true).await;
        let same_host_hot = !request.restart_host && hot_ready;
        let roll_host = !request.force
            && !request.when_idle
            && request.restart_host
            && rolling
            && hot_ready
            && app.bridge.hosts().is_some_and(|h| h.can_roll());
        let immediate = request.force || roll_host || (same_host_hot && !request.when_idle);
        let target = if immediate {
            UpgradeState::Restarting
        } else if request.when_idle {
            UpgradeState::Queued
        } else {
            UpgradeState::Draining
        };
        let epoch = {
            let mut state = self.state.lock().await;
            if state.kind == UpgradeState::Restarting {
                return Err(StatusCode::CONFLICT.into());
            }
            if !immediate && state.kind == target {
                drop(state);
                return self.status(&app).await;
            }
            state.epoch += 1;
            state.error = None;
            state.kind = target;
            state.rolling = roll_host;
            state.epoch
        };
        notice::save(&app, request.notify, self.boot).await;
        let current = self.status(&app).await?;
        emit_status(&app, current.clone()).await?;
        let upgrade = self.clone();
        if immediate {
            let hot = same_host_hot || roll_host;
            tokio::spawn(async move {
                tokio::task::yield_now().await;
                upgrade.trigger_shutdown(hot);
            });
        } else {
            let pending = app.clone();
            let timeout = (!request.when_idle).then_some(request.timeout);
            let restart_host = request.restart_host;
            tokio::spawn(async move {
                drain(upgrade, pending, epoch, timeout, restart_host).await;
            });
        }
        Ok(current)
    }

    pub async fn cancel(&self, app: &App) -> Api<(bool, DaemonStatus)> {
        let cancelled = {
            let mut state = self.state.lock().await;
            if state.kind == UpgradeState::Restarting {
                return Err(StatusCode::CONFLICT.into());
            }
            if state.kind == UpgradeState::Idle {
                false
            } else {
                state.epoch += 1;
                state.kind = UpgradeState::Idle;
                state.error = None;
                state.rolling = false;
                true
            }
        };
        let current = self.status(app).await?;
        if cancelled {
            notice::clear(app).await;
            emit_status(app, current.clone()).await?;
            for aid in app.inbox.queued_agents() {
                crate::inbox::flush(app, aid).await;
            }
        }
        Ok((cancelled, current))
    }

    pub async fn save_handoff(&self, app: &App, hot_attach: bool) {
        let rolling = self.state.lock().await.rolling;
        let runtime_last_seq = hot_attach.then(|| app.bridge.runtime_last_seq()).flatten();
        let channel_last_seq = hot_attach
            .then(|| std::fs::read_to_string(app.config.dir.join("channel.seq")).ok())
            .flatten()
            .and_then(|v| v.trim().parse().ok());
        let (handoff, busy_ids) = {
            let db = app.db.lock().await;
            let agents = db.active_agents().unwrap_or_default();
            let busy_ids = agents
                .iter()
                .filter(|a| busy(a.turn_state))
                .map(|a| a.id)
                .collect::<Vec<_>>();
            let queues = app.inbox.drain_all();
            let items = agents
                .into_iter()
                .map(|agent| recover::build_handoff_agent(&db, &queues, agent))
                .collect();
            let handoff = Handoff {
                agents: items,
                hot_attach,
                runtime_last_seq,
                channel_hot_attach: hot_attach,
                channel_last_seq,
            };
            (handoff, busy_ids)
        };
        if let Some(hosts) = app.bridge.hosts() {
            if hot_attach && rolling {
                let _ = hosts.prepare_rolling(busy_ids).await;
            } else if hot_attach {
                hosts.save_current_rolling();
            } else {
                hosts.clear_rolling();
            }
        }
        let _ = app.db.lock().await.save_handoff(&handoff);
    }

    async fn epoch(&self) -> u64 {
        self.state.lock().await.epoch
    }
    async fn enter_restarting(&self, epoch: u64) -> bool {
        let mut state = self.state.lock().await;
        if state.epoch != epoch {
            return false;
        }
        state.kind = UpgradeState::Restarting;
        true
    }
    async fn reset_idle(&self, epoch: u64, error: String) -> bool {
        let mut state = self.state.lock().await;
        if state.epoch != epoch {
            return false;
        }
        state.kind = UpgradeState::Idle;
        state.error = Some(error);
        state.rolling = false;
        true
    }
    fn trigger_shutdown(&self, hot: bool) {
        let Some(exe) = self.exe.clone().or_else(|| std::env::current_exe().ok()) else {
            return;
        };
        let _ = self.shutdown.send(Some(Target { exe, hot }));
    }
}
async fn probe_binary_protocol(exe: &std::path::Path) -> Option<u32> {
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        tokio::process::Command::new(exe)
            .arg("--print-protocol-version")
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8(output.stdout).ok()?.trim().parse().ok())
        .flatten()
}
fn timeout_message(status: Option<&DaemonStatus>) -> String {
    let Some(st) = status else {
        return "graceful drain timed out".into();
    };
    if st.busy_names.is_empty() {
        format!(
            "graceful drain timed out with {} busy agent(s)",
            st.busy_agents
        )
    } else {
        format!(
            "graceful drain timed out with {} busy agent(s): {}",
            st.busy_agents,
            st.busy_names.join(", ")
        )
    }
}

async fn drain(
    upgrade: Upgrade,
    app: App,
    epoch: u64,
    timeout_secs: Option<u64>,
    restart_host: bool,
) {
    let deadline =
        timeout_secs.map(|s| tokio::time::Instant::now() + std::time::Duration::from_secs(s));
    loop {
        if upgrade.epoch().await != epoch {
            return;
        }
        let status = upgrade.status(&app).await;
        if let Ok(ref st) = status
            && st.busy_agents == 0
        {
            if !upgrade.enter_restarting(epoch).await {
                return;
            }
            if let Ok(restarting) = upgrade.status(&app).await {
                let _ = emit_status(&app, restarting).await;
            }
            upgrade.trigger_shutdown(!restart_host && st.hot_upgrade_ready);
            return;
        }
        if let Some(limit) = deadline
            && tokio::time::Instant::now() >= limit
        {
            if !upgrade
                .reset_idle(epoch, timeout_message(status.ok().as_ref()))
                .await
            {
                return;
            }
            notice::clear(&app).await;
            if let Ok(idle) = upgrade.status(&app).await {
                let _ = emit_status(&app, idle).await;
            }
            for aid in app.inbox.queued_agents() {
                crate::inbox::flush(&app, aid).await;
            }
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

fn watch_interval() -> std::time::Duration {
    std::env::var("WORKSHOP_UPGRADE_WATCH_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&ms| ms > 0)
        .map(std::time::Duration::from_millis)
        .unwrap_or_else(|| std::time::Duration::from_secs(3))
}
fn watch_key(s: &DaemonStatus) -> (bool, Option<String>, String, bool) {
    (
        s.binary_changed,
        s.web_version.clone(),
        s.status.clone(),
        s.hot_upgrade_ready,
    )
}
async fn watch_tick(app: &App, last: &mut (bool, Option<String>, String, bool)) {
    let Ok(status) = app.upgrade.status(app).await else {
        return;
    };
    let current = watch_key(&status);
    if current != *last {
        *last = current;
        let _ = emit_status(app, status).await;
    }
}
pub async fn watch(app: App, mut stop: watch::Receiver<bool>) {
    let interval = watch_interval();
    let mut last = app
        .upgrade
        .status(&app)
        .await
        .map(|s| watch_key(&s))
        .unwrap_or_else(|_| (false, None, "ready".into(), false));
    loop {
        tokio::select! {
            _ = stop.changed() => return,
            _ = tokio::time::sleep(interval) => watch_tick(&app, &mut last).await,
        }
    }
}
pub(super) fn busy(state: TurnState) -> bool {
    matches!(
        state,
        TurnState::Accepted | TurnState::Started | TurnState::Streaming
    )
}
fn stamp(path: Option<&std::path::Path>) -> Stamp {
    let metadata = path.and_then(|p| fs::metadata(p).ok());
    Stamp {
        modified: metadata.as_ref().and_then(|m| m.modified().ok()),
        size: metadata.map(|m| m.len()).unwrap_or(0),
    }
}
impl Stamp {
    fn version(&self) -> Option<String> {
        let modified = self.modified?.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(format!(
            "{}.{}-{}",
            modified.as_secs(),
            modified.subsec_nanos(),
            self.size
        ))
    }
}
impl PartialEq for Stamp {
    fn eq(&self, other: &Self) -> bool {
        self.modified == other.modified && self.size == other.size
    }
}
pub(super) async fn emit_status(app: &App, status: DaemonStatus) -> Api<()> {
    let db = app.db.lock().await;
    app.emit(&db, None, EventPayload::DaemonChanged(status))
}
async fn db_count_channels(app: &App) -> usize {
    app.db
        .lock()
        .await
        .list_channels()
        .map(|v| {
            v.iter()
                .filter(|c| !c.is_retired() && c.status == ChannelStatus::Connected)
                .count()
        })
        .unwrap_or(0)
}
