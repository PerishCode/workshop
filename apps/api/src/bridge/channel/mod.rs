pub(crate) mod admission;
pub(crate) mod alert;
pub(crate) mod im;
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
    ChannelClient, ChannelHostStatus, ChannelRuntimeSpec, DeliveryClient, HostEnvelope,
};
use workshop_core::{ChannelId, HostRole};

fn timeout_error(role: HostRole) -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!("channel {} host socket timeout", role.as_str()),
    )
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

impl Host {
    pub async fn connect(dir: &Path, since_seq: u64) -> crate::Result<Self> {
        if env::var("WORKSHOP_CHANNEL_HOST").is_ok_and(|v| v.eq_ignore_ascii_case("disabled")) {
            return Err(io::Error::other("channel host disabled").into());
        }
        if let Ok((client, events)) = ChannelClient::connect_ingress(dir, since_seq).await {
            return Ok(Self { client, events });
        }
        let mut child = spawn_host(dir, HostRole::Ingress)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok((client, events)) = ChannelClient::connect_ingress(dir, since_seq).await {
                return Ok(Self { client, events });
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

    #[allow(dead_code)]
    pub async fn status(&self) -> ChannelHostStatus {
        self.client.status().await.unwrap_or(ChannelHostStatus {
            role: HostRole::Ingress,
            pid: 0,
            protocol_version: workshop_channel::CHANNEL_PROTOCOL_VERSION,
            generation: 0,
            connected_channels: 0,
            last_seq: 0,
        })
    }

    pub async fn upsert(&self, spec: ChannelRuntimeSpec) -> crate::Result<()> {
        self.client.upsert_channel(spec).await.map_err(Into::into)
    }

    #[allow(dead_code)]
    pub async fn remove(&self, id: ChannelId) -> crate::Result<()> {
        self.client.remove_channel(id).await.map_err(Into::into)
    }

    #[allow(dead_code)]
    pub async fn shutdown(&self) {
        let _ = self.client.shutdown().await;
    }

    pub fn events(&mut self) -> &mut mpsc::UnboundedReceiver<HostEnvelope> {
        &mut self.events
    }
}

pub struct DeliveryHost {
    client: DeliveryClient,
}

impl DeliveryHost {
    pub async fn connect(dir: &Path) -> crate::Result<Self> {
        if env::var("WORKSHOP_CHANNEL_HOST").is_ok_and(|v| v.eq_ignore_ascii_case("disabled")) {
            return Err(io::Error::other("channel host disabled").into());
        }
        if let Ok(client) = DeliveryClient::connect(dir).await {
            return Ok(Self { client });
        }
        let mut child = spawn_host(dir, HostRole::Delivery)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(client) = DeliveryClient::connect(dir).await {
                return Ok(Self { client });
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
    if env::var("WORKSHOP_CHANNEL_HOST")
        .is_ok_and(|v| v.eq_ignore_ascii_case("disabled") || v.eq_ignore_ascii_case("inproc"))
    {
        return Ok(None);
    }
    Ok(Some(Host::connect(&app.config.dir, since_seq).await?))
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
