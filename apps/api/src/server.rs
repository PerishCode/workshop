use crate::{config::Config, *};
use hyper_util::{
    rt::{TokioExecutor, TokioIo},
    server::conn::auto::Builder,
    service::TowerToHyperService,
};
use tokio::{
    net::TcpListener,
    signal::unix::{SignalKind, signal},
    sync::watch,
    task::JoinSet,
    time::{Duration, timeout},
};
use tokio_rustls::TlsAcceptor;
use workshop_tls::*;

pub enum RunOutcome {
    Stopped,
    Upgrade(upgrade::Target),
}

pub async fn run(mut config: Config) -> Result<RunOutcome> {
    let lock = workshop_store::InstanceLock::acquire(&config.dir)?;
    let state = config.dir.canonicalize()?;
    config.dir = state.clone();
    bridge::log::compact_in_place(&state.join("daemon.log"), 10 * 1024 * 1024);
    if config
        .web
        .as_ref()
        .is_some_and(|root| state.starts_with(root))
    {
        return Err("web root cannot contain daemon state".into());
    }
    let paths = CertPaths::new(&config.dir);
    ensure_ca(&paths)?;
    ensure_leaf(
        &paths,
        &CaConfig {
            host: config.host.clone(),
            ip: *config.bind.ip(),
            port: config.bind.port(),
        },
    )?;
    let tls = TlsAcceptor::from(Arc::new(build_server_config(&paths)?));
    let listener = TcpListener::bind(config.bind).await?;
    config.bind.set_port(listener.local_addr()?.port());
    let database = state.join("workshop.db");
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let file = std::fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&database)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    drop(file);
    let mut db = Store::open(database)?;
    let handoff = db.take_handoff()?;
    let since_seq = handoff
        .as_ref()
        .filter(|item| item.hot_attach)
        .and_then(|item| item.runtime_last_seq)
        .unwrap_or(0);
    let channel_since_seq = handoff
        .as_ref()
        .filter(|item| item.channel_hot_attach)
        .and_then(|item| item.channel_last_seq)
        .unwrap_or(0);
    let bridge = bridge::Runtime::connect(&mut config, since_seq).await?;
    let quota_enabled = bridge.quota_bins().is_some()
        && std::env::var("WORKSHOP_QUOTA_DISABLE").map_or(true, |v| v != "1");
    let app = Arc::new(Context {
        db: Mutex::new(db),
        bus: broadcast::channel(256).0,
        operations: Default::default(),
        prompts: Default::default(),
        inbox: Default::default(),
        bridge,
        browser: Default::default(),
        gui: Default::default(),
        upgrade: upgrade::Upgrade::new(&config),
        quota: Arc::new(routes::dashboard::quota::QuotaCache::new(quota_enabled)),
        read_limit: Arc::new(routes::channel::im::ReadLimiter::from_env()),
        config,
    });
    tokio::spawn(upgrade::recover(app.clone(), handoff));
    let channel_host = bridge::channel::connect(&app, channel_since_seq).await?;
    if let Some(ref host) = channel_host
        && let Err(err) = bridge::channel::pump::sync(&app, host).await
    {
        bridge::log::log_line("channel", &format!("boot sync failed: {err:?}"));
    }
    bridge::channel::ack::resolve::spawn_startup_backfill(app.clone());
    let (finish, done) = watch::channel(false);
    let watcher = tokio::spawn(inbox::watch(app.clone(), finish.subscribe()));
    let updater = tokio::spawn(upgrade::watch(app.clone(), finish.subscribe()));
    let quota = tokio::spawn(routes::dashboard::quota::watch(
        app.clone(),
        finish.subscribe(),
    ));
    let watchdog = tokio::spawn(bridge::channel::ack::watchdog::watch(
        app.clone(),
        finish.subscribe(),
    ));
    let intake_watch = tokio::spawn(bridge::channel::ack::intake::watch(
        app.clone(),
        finish.subscribe(),
    ));
    let reaper = tokio::spawn(routes::agent::reaper::watch(
        app.clone(),
        finish.subscribe(),
    ));
    let timer_watch = tokio::spawn(bridge::timer::watch(app.clone(), finish.subscribe()));
    let channel_pump = channel_host.map(|host| {
        tokio::spawn(bridge::channel::pump::run(
            app.clone(),
            host,
            finish.subscribe(),
        ))
    });
    let pump = app
        .bridge
        .subscribe()
        .map(|events| tokio::spawn(pump::run(app.clone(), events, done)));
    let router = routes::router(app.clone());
    let mut term = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut shutdown = app.upgrade.subscribe_shutdown();
    let mut tasks = JoinSet::new();
    let (stop, _) = watch::channel(false);
    let addr = listener.local_addr()?;
    println!("https://{addr}");
    bridge::log::log_line("daemon", &format!("listening on https://{addr}"));
    let upgrade_target = loop {
        tokio::select! {
            _ = term.recv() => break None,
            _ = interrupt.recv() => break None,
            Ok(()) = shutdown.changed() => {
                let target = shutdown.borrow().clone();
                if target.is_some() { break target; }
            }
            Some(_) = tasks.join_next(), if !tasks.is_empty() => {},
            socket = listener.accept() => {
                let (tcp, _) = socket?;
                tasks.spawn(serve(tcp, tls.clone(), router.clone(), stop.subscribe()));
            }
        }
    };
    drop(listener);
    let _ = stop.send(true);
    let _ = timeout(Duration::from_secs(3), tasks.join_all()).await;
    if let Some(ref target) = upgrade_target {
        let mode = if target.hot { "hot" } else { "cold" };
        bridge::log::log_line("daemon", &format!("upgrade shutdown ({mode})"));
        app.upgrade.save_handoff(&app, target.hot).await;
    } else {
        bridge::log::log_line("daemon", "clean stop");
    }
    let shutdown_host = upgrade_target.as_ref().is_none_or(|target| !target.hot);
    app.bridge.shutdown(shutdown_host).await;
    let _ = finish.send(true);
    let _ = timeout(Duration::from_secs(2), watcher).await;
    let _ = timeout(Duration::from_secs(2), updater).await;
    let _ = timeout(Duration::from_secs(2), quota).await;
    let _ = timeout(Duration::from_secs(2), watchdog).await;
    let _ = timeout(Duration::from_secs(2), intake_watch).await;
    let _ = timeout(Duration::from_secs(2), reaper).await;
    let _ = timeout(Duration::from_secs(2), timer_watch).await;
    if let Some(pump) = pump {
        let _ = timeout(Duration::from_secs(2), pump).await;
    }
    if let Some(pump) = channel_pump {
        let _ = timeout(Duration::from_secs(2), pump).await;
    }
    if shutdown_host {
        bridge::channel::shutdown(&app.config.dir).await;
    }
    drop(app);
    drop(lock);
    Ok(match upgrade_target {
        Some(target) => RunOutcome::Upgrade(target),
        None => RunOutcome::Stopped,
    })
}

async fn serve(
    tcp: tokio::net::TcpStream,
    tls: TlsAcceptor,
    router: axum::Router,
    mut done: watch::Receiver<bool>,
) {
    let Ok(Ok(socket)) = timeout(Duration::from_secs(10), tls.accept(tcp)).await else {
        return;
    };
    let builder = Builder::new(TokioExecutor::new());
    let service = TowerToHyperService::new(router);
    let conn = builder.serve_connection_with_upgrades(TokioIo::new(socket), service);
    tokio::pin!(conn);
    tokio::select! {
        _ = &mut conn => {},
        _ = done.changed() => {
            conn.as_mut().graceful_shutdown();
            let _ = conn.await;
        }
    }
}
