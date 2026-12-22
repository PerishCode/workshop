pub(crate) mod ack;
pub(crate) mod admission;
pub(crate) mod alert;
pub(crate) mod burst;
pub(crate) mod im;
pub(crate) mod notify;
pub(crate) mod office;
pub mod pump;
pub(crate) mod vault;
use crate::App;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
use workshop_channel::{
    CHANNEL_PROTOCOL_VERSION, ChannelClient, ChannelHostStatus, ChannelRuntimeSpec, DeliveryClient,
    HostEnvelope, current_exe_identity, host_identity_matches,
};
use workshop_core::{ChannelId, HostRole};

fn timeout_error(role: HostRole) -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!("channel {} host socket timeout", role.as_str()),
    )
}

fn host_disabled() -> bool {
    env::var("WORKSHOP_CHANNEL_HOST").is_ok_and(|v| v.eq_ignore_ascii_case("disabled"))
}

fn host_inproc() -> bool {
    env::var("WORKSHOP_CHANNEL_HOST").is_ok_and(|v| v.eq_ignore_ascii_case("inproc"))
}

fn pid_file(dir: &Path, role: HostRole) -> PathBuf {
    let name = match role {
        HostRole::Ingress => "channel-ingress.pid",
        HostRole::Delivery => "channel-delivery.pid",
    };
    dir.join(name)
}

pub(crate) fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

fn signal_pid(pid: u32, signal: &str) {
    if pid == 0 || pid == std::process::id() {
        return;
    }
    #[cfg(unix)]
    {
        let _ = Command::new("kill")
            .args([signal, &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(unix))]
    {
        let _ = signal;
    }
}

fn looks_like_host(pid: u32, role: HostRole) -> bool {
    if pid == 0 || pid == std::process::id() {
        return false;
    }
    #[cfg(unix)]
    {
        Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "command="])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .is_some_and(|o| {
                let cmd = String::from_utf8_lossy(&o.stdout);
                cmd.contains("--channel-host") && cmd.contains(role.as_str())
            })
    }
    #[cfg(not(unix))]
    {
        let _ = role;
        false
    }
}

async fn wait_host_exit(dir: &Path, role: HostRole, pid: Option<u32>) {
    let socket = dir.join(role.socket_name());
    let own = std::process::id();
    let deadline = Instant::now() + Duration::from_secs(1);
    while Instant::now() < deadline {
        let gone = pid.is_some_and(|p| p != own && !pid_alive(p));
        if gone || !socket.exists() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    if let Some(p) = pid.filter(|&p| p > 0 && p != own) {
        signal_pid(p, "-TERM");
        let term_deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < term_deadline {
            if !pid_alive(p) {
                let _ = fs::remove_file(&socket);
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        signal_pid(p, "-KILL");
        tokio::time::sleep(Duration::from_millis(50)).await;
        let _ = fs::remove_file(&socket);
    }
}

async fn recycle_unresponsive(dir: &Path, role: HostRole) {
    let pid = fs::read_to_string(pid_file(dir, role))
        .ok()
        .and_then(|raw| raw.trim().parse::<u32>().ok())
        .filter(|&p| looks_like_host(p, role));
    if let Some(p) = pid {
        crate::bridge::log::log_line(
            "channel",
            &format!("recycling unresponsive {} host pid={p}", role.as_str()),
        );
    }
    wait_host_exit(dir, role, pid).await;
    if pid.is_none() {
        let _ = fs::remove_file(dir.join(role.socket_name()));
    }
}

fn spawn_host(dir: &Path, role: HostRole) -> io::Result<Child> {
    fs::create_dir_all(dir)?;
    let exe = env::current_exe()?;
    let log = dir.join(format!("channel-{}-host.log", role.as_str()));
    let out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)?;
    let err = out.try_clone()?;
    let mut command = Command::new(exe);
    command
        .args(["--channel-host", "--role", role.as_str(), "--state-dir"])
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn()
}

pub struct Host {
    client: ChannelClient,
    events: mpsc::UnboundedReceiver<HostEnvelope>,
}

fn status_matches(status: &ChannelHostStatus, expected: &(Option<String>, Option<String>)) -> bool {
    host_identity_matches(
        status,
        CHANNEL_PROTOCOL_VERSION,
        expected.0.as_deref(),
        expected.1.as_deref(),
    )
}

fn log_stale(role: HostRole, status: &ChannelHostStatus) {
    crate::bridge::log::log_line(
        "channel",
        &format!(
            "recycling stale {} host pid={} proto={} expected_proto={} exe={:?}",
            role.as_str(),
            status.pid,
            status.protocol_version,
            CHANNEL_PROTOCOL_VERSION,
            status.exe_path
        ),
    );
}

async fn connect_or_recycle(
    dir: &Path,
    since_seq: u64,
    expected: &(Option<String>, Option<String>),
) -> crate::Result<Option<Host>> {
    let socket = dir.join(HostRole::Ingress.socket_name());
    let (client, events) = match ChannelClient::connect_ingress(dir, since_seq).await {
        Ok(pair) => pair,
        Err(err) if socket.exists() => {
            crate::bridge::log::log_line("channel", &format!("ingress host connect failed: {err}"));
            recycle_unresponsive(dir, HostRole::Ingress).await;
            return Ok(None);
        }
        Err(_) => return Ok(None),
    };
    let status = client.status().await?;
    if status_matches(&status, expected) {
        return Ok(Some(Host { client, events }));
    }
    log_stale(HostRole::Ingress, &status);
    let _ = client.shutdown().await;
    drop((client, events));
    wait_host_exit(dir, HostRole::Ingress, Some(status.pid)).await;
    Ok(None)
}

async fn try_attach_matching(
    dir: &Path,
    since_seq: u64,
    expected: &(Option<String>, Option<String>),
) -> Option<Host> {
    let (client, events) = ChannelClient::connect_ingress(dir, since_seq).await.ok()?;
    let status = client.status().await.ok()?;
    status_matches(&status, expected).then_some(Host { client, events })
}

impl Host {
    pub async fn connect(dir: &Path, since_seq: u64) -> crate::Result<Self> {
        if host_disabled() {
            return Err(io::Error::other("channel host disabled").into());
        }
        let (exe_path, exe_stamp) = current_exe_identity();
        let expected = (exe_path, exe_stamp);
        if let Some(host) = connect_or_recycle(dir, since_seq, &expected).await? {
            return Ok(host);
        }
        let mut child = spawn_host(dir, HostRole::Ingress)?;
        crate::bridge::log::log_line(
            "channel",
            &format!("spawned ingress host pid={}", child.id()),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(host) = try_attach_matching(dir, since_seq, &expected).await {
                return Ok(host);
            }
            if child.try_wait()?.is_some() {
                return Err(io::Error::other("channel host exited early").into());
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                return Err(Box::new(timeout_error(HostRole::Ingress)));
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    pub async fn upsert(&self, spec: ChannelRuntimeSpec) -> crate::Result<()> {
        self.client.upsert_channel(spec).await.map_err(Into::into)
    }

    pub async fn remove(&self, id: ChannelId) -> crate::Result<()> {
        self.client.remove_channel(id).await.map_err(Into::into)
    }

    pub fn events(&mut self) -> &mut mpsc::UnboundedReceiver<HostEnvelope> {
        &mut self.events
    }
}

pub struct DeliveryHost {
    client: DeliveryClient,
}

async fn connect_delivery_or_recycle(
    dir: &Path,
    expected: &(Option<String>, Option<String>),
) -> Option<DeliveryHost> {
    let socket = dir.join(HostRole::Delivery.socket_name());
    let client = match DeliveryClient::connect(dir).await {
        Ok(client) => client,
        Err(err) if socket.exists() => {
            crate::bridge::log::log_line(
                "channel",
                &format!("delivery host connect failed: {err}"),
            );
            recycle_unresponsive(dir, HostRole::Delivery).await;
            return None;
        }
        Err(_) => return None,
    };
    match client.status().await {
        Ok(status) if status_matches(&status, expected) => Some(DeliveryHost { client }),
        Ok(status) => {
            log_stale(HostRole::Delivery, &status);
            let _ = client.shutdown().await;
            drop(client);
            wait_host_exit(dir, HostRole::Delivery, Some(status.pid)).await;
            None
        }
        Err(err) => {
            crate::bridge::log::log_line("channel", &format!("delivery host status failed: {err}"));
            let _ = client.shutdown().await;
            drop(client);
            recycle_unresponsive(dir, HostRole::Delivery).await;
            None
        }
    }
}

async fn try_attach_delivery(
    dir: &Path,
    expected: &(Option<String>, Option<String>),
) -> Option<DeliveryHost> {
    let client = DeliveryClient::connect(dir).await.ok()?;
    let status = client.status().await.ok()?;
    status_matches(&status, expected).then_some(DeliveryHost { client })
}

impl DeliveryHost {
    pub async fn connect(dir: &Path) -> crate::Result<Self> {
        if host_disabled() {
            return Err(io::Error::other("channel host disabled").into());
        }
        let expected = current_exe_identity();
        if let Some(host) = connect_delivery_or_recycle(dir, &expected).await {
            return Ok(host);
        }
        let mut child = spawn_host(dir, HostRole::Delivery)?;
        crate::bridge::log::log_line(
            "channel",
            &format!("spawned delivery host pid={}", child.id()),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(host) = try_attach_delivery(dir, &expected).await {
                return Ok(host);
            }
            if child.try_wait()?.is_some() {
                return Err(io::Error::other("channel delivery host exited early").into());
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                return Err(Box::new(timeout_error(HostRole::Delivery)));
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    pub fn client(&self) -> &DeliveryClient {
        &self.client
    }
}

pub async fn connect(app: &App, since_seq: u64) -> crate::Result<Option<Host>> {
    if host_disabled() || host_inproc() {
        return Ok(None);
    }
    Ok(Some(Host::connect(&app.config.dir, since_seq).await?))
}

pub(crate) async fn connect_existing(dir: &Path) -> Option<Host> {
    if host_disabled() || host_inproc() {
        return None;
    }
    if !dir.join(HostRole::Ingress.socket_name()).exists() {
        return None;
    }
    let expected = current_exe_identity();
    let (client, events) = ChannelClient::connect_ingress(dir, u64::MAX).await.ok()?;
    let status = client.status().await.ok()?;
    status_matches(&status, &expected).then_some(Host { client, events })
}

pub(crate) fn live_pid(dir: &Path) -> Option<u32> {
    let pid = fs::read_to_string(pid_file(dir, HostRole::Ingress))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    pid_alive(pid).then_some(pid)
}

pub(crate) async fn live_protocol(dir: &Path) -> Option<u32> {
    if !dir.join(HostRole::Ingress.socket_name()).exists() {
        return None;
    }
    ChannelClient::probe_status(dir)
        .await
        .ok()
        .map(|s| s.protocol_version)
}

pub(crate) async fn shutdown(dir: &Path) {
    if dir.join(HostRole::Ingress.socket_name()).exists() {
        let _ = ChannelClient::shutdown_at(dir).await;
    }
    if dir.join(HostRole::Delivery.socket_name()).exists() {
        let _ = DeliveryClient::shutdown_at(dir).await;
    }
}

pub fn run_host_cli() -> crate::Result<()> {
    let mut dir = env::var_os("WORKSHOP_STATE_DIR").map(PathBuf::from);
    let mut role = HostRole::Ingress;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--channel-host" {
            continue;
        }
        let (key, value) = arg
            .split_once('=')
            .map(|(k, v)| (k, v.to_owned()))
            .unwrap_or((arg.as_str(), args.next().ok_or("missing argument")?));
        match key {
            "--state-dir" => dir = Some(value.into()),
            "--role" => role = parse_role(&value)?,
            _ => return Err(format!("unknown channel host argument {key}").into()),
        }
    }
    let dir = dir
        .or_else(|| env::home_dir().map(|h| h.join(".local/state/workshop")))
        .ok_or("missing state directory")?;
    let rt = tokio::runtime::Runtime::new()?;
    match role {
        HostRole::Ingress => rt.block_on(workshop_channel::serve_ingress_host(&dir))?,
        HostRole::Delivery => rt.block_on(workshop_channel::serve_delivery_host(&dir))?,
    }
    Ok(())
}

fn parse_role(value: &str) -> crate::Result<HostRole> {
    match value {
        "ingress" => Ok(HostRole::Ingress),
        "delivery" => Ok(HostRole::Delivery),
        other => Err(format!("unknown channel host role {other}").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_status_and_live_pid_checks() {
        let mk = |p, path: Option<&str>, st: Option<&str>| ChannelHostStatus {
            role: HostRole::Ingress,
            pid: 1,
            protocol_version: p,
            generation: 1,
            connected_channels: 0,
            last_seq: 0,
            exe_path: path.map(str::to_owned),
            exe_stamp: st.map(str::to_owned),
        };
        let exp = (Some("/b/w".into()), Some("1:2".into()));
        let v = CHANNEL_PROTOCOL_VERSION;
        assert!(status_matches(&mk(v, Some("/b/w"), Some("1:2")), &exp));
        assert!(!status_matches(&mk(2, Some("/b/w"), Some("1:2")), &exp));
        assert!(!status_matches(&mk(v, None, None), &exp));
        assert!(!status_matches(&mk(v, Some("/b/w"), Some("9:2")), &exp));
        let dir = env::temp_dir().join(format!("ws-ch-pid-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let pf = pid_file(&dir, HostRole::Ingress);
        fs::write(&pf, std::process::id().to_string()).unwrap();
        assert_eq!(live_pid(&dir), Some(std::process::id()));
        fs::write(&pf, "99999999").unwrap();
        assert_eq!(live_pid(&dir), None);
        let _ = fs::remove_dir_all(&dir);
    }
}
