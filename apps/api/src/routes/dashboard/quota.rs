use super::*;
use axum::extract::Query;
use serde::Deserialize;
use std::{
    path::Path as FsPath,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};
use time::format_description::well_known::Rfc3339;
use tokio::sync::{RwLock, watch};

const PERIOD: Duration = Duration::from_secs(240);

#[derive(Deserialize, Default)]
pub struct HistoryQuery {
    limit: Option<usize>,
    since: Option<String>,
}

pub struct QuotaCache {
    enabled: bool,
    snapshot: RwLock<QuotaSnapshot>,
    flight: Mutex<()>,
    generation: AtomicU64,
    refreshing: AtomicBool,
}

impl Default for QuotaCache {
    fn default() -> Self {
        Self::new(false)
    }
}

impl QuotaCache {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            snapshot: RwLock::new(QuotaSnapshot::default()),
            flight: Mutex::new(()),
            generation: AtomicU64::new(0),
            refreshing: AtomicBool::new(false),
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub async fn snapshot(&self) -> QuotaSnapshot {
        let mut current = self.snapshot.read().await.clone();
        current.refreshing = self.refreshing.load(Ordering::Acquire);
        current
    }

    #[cfg(test)]
    pub async fn set_snapshot(&self, snapshot: QuotaSnapshot) {
        *self.snapshot.write().await = snapshot;
    }

    pub async fn refresh(&self, agy: &FsPath, codex: &FsPath) -> QuotaSnapshot {
        if !self.enabled {
            return self.snapshot().await;
        }
        let seen = self.generation.load(Ordering::Acquire);
        let _flight = self.flight.lock().await;
        if self.generation.load(Ordering::Acquire) != seen {
            return self.snapshot().await;
        }
        self.refreshing.store(true, Ordering::Release);
        let prior = self.snapshot.read().await.providers.clone();
        let (first, second) = tokio::join!(probe::agy(agy), probe::codex(codex));
        let at = Clock::now_utc().format(&Rfc3339).unwrap_or_default();
        let prev = |id: &str| prior.iter().find(|p| p.id == id);
        let agy_provider = provider(
            "antigravity",
            "Antigravity",
            first,
            prev("antigravity"),
            &at,
        );
        let codex_provider = provider("codex", "Codex", second, prev("codex"), &at);
        let fresh = QuotaSnapshot {
            providers: vec![agy_provider, codex_provider],
            refreshed_at: Some(at),
            refreshing: false,
        };
        *self.snapshot.write().await = fresh;
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.refreshing.store(false, Ordering::Release);
        self.snapshot().await
    }
}

fn provider(
    id: &str,
    label: &str,
    outcome: std::result::Result<probe::Reading, probe::Fault>,
    prev: Option<&QuotaProvider>,
    at: &str,
) -> QuotaProvider {
    let base = QuotaProvider {
        id: id.into(),
        label: label.into(),
        updated_at: at.into(),
        ..Default::default()
    };
    let fault = match outcome {
        Ok(reading) => {
            return QuotaProvider {
                status: "ok".into(),
                plan: reading.plan,
                buckets: reading.buckets,
                credits_balance: reading.credits_balance,
                ..base
            };
        }
        Err(fault) => fault,
    };
    if let Some(cached) = prev.filter(|p| !p.buckets.is_empty()) {
        return QuotaProvider {
            status: "stale".into(),
            plan: cached.plan.clone(),
            buckets: cached.buckets.clone(),
            credits_balance: cached.credits_balance,
            error: Some(fault.message),
            updated_at: cached.updated_at.clone(),
            ..base
        };
    }
    let status = if fault.missing {
        "unavailable"
    } else {
        "error"
    };
    QuotaProvider {
        status: status.into(),
        error: Some(fault.message),
        ..base
    }
}

async fn probe_now(app: &App) -> QuotaSnapshot {
    let Some((agy, codex)) = app.bridge.quota_bins() else {
        return app.quota.snapshot().await;
    };
    let cache = app.quota.clone();
    let task = tokio::spawn(async move { cache.refresh(&agy, &codex).await });
    match task.await {
        Ok(snapshot) => {
            if let Some(at) = snapshot.refreshed_at.as_deref() {
                let db = app.db.lock().await;
                let _ = db.save_quota_snapshot(at, &snapshot);
            }
            snapshot
        }
        Err(_) => app.quota.snapshot().await,
    }
}

pub async fn show(app: App) -> Api {
    let mut snapshot = app.quota.snapshot().await;
    if app.quota.enabled() && snapshot.refreshed_at.is_none() {
        snapshot.refreshing = true;
        let background = app.clone();
        tokio::spawn(async move { probe_now(&background).await });
    }
    let sweetspot = sweetspot_value(&snapshot);
    Ok(Json(
        json!({"quota": snapshot, "quota_sweetspot": sweetspot}),
    ))
}

fn quota_remaining(snapshot: &QuotaSnapshot, id: &str) -> f64 {
    snapshot
        .providers
        .iter()
        .find(|provider| provider.id == id)
        .map(|provider| {
            provider
                .buckets
                .iter()
                .map(|bucket| bucket.remaining_pct)
                .fold(100.0, f64::min)
        })
        .unwrap_or(0.0)
}

pub fn sweetspot_value(snapshot: &QuotaSnapshot) -> Value {
    let remaining = |id: &str| quota_remaining(snapshot, id);
    let agy = remaining("antigravity");
    let codex = remaining("codex");
    let ratio = if codex > 0.0 { agy / codex } else { 0.0 };
    let tier = if agy < 15.0 && codex < 15.0 {
        "G4"
    } else if ratio > 1.35 {
        "G2"
    } else if ratio > 0.0 && ratio < 0.74 {
        "G3"
    } else {
        "G1"
    };
    let guidance = match tier {
        "G2" => "prefer_codex",
        "G3" => "prefer_agy",
        "G4" => "conserve_light_pi",
        _ => "balanced",
    };
    json!({"ratio": ratio, "rho": 0.0, "agy_remaining_pct": agy, "codex_remaining_pct": codex, "tier": tier, "guidance": guidance})
}

pub async fn refresh(app: App) -> Api {
    let snapshot = probe_now(&app).await;
    Ok(Json(json!({"quota": snapshot})))
}

pub async fn history(State(app): State<App>, mode: Mode, Query(query): Query<HistoryQuery>) -> Api {
    let db = app.db.lock().await;
    if !matches!(mode, Mode::Operator) && mode.secretary_member(&db)?.is_none() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    let snapshots = db.quota_snapshots(query.since.as_deref(), query.limit.unwrap_or(50))?;
    Ok(Json(
        json!({"count": snapshots.len(), "snapshots": snapshots}),
    ))
}

async fn cycle(app: &App, stop: &mut watch::Receiver<bool>) -> bool {
    tokio::select! {
        _ = stop.changed() => false,
        _ = probe_now(app) => true,
    }
}

pub async fn watch(app: App, mut stop: watch::Receiver<bool>) {
    if !app.quota.enabled() {
        return;
    }
    let mut timer = tokio::time::interval(PERIOD);
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = stop.changed() => return,
            _ = timer.tick() => {}
        }
        if !cycle(&app, &mut stop).await {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

    const USAGE: &str = r#"{"command":{"data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-5h","window":"5h","remaining_fraction":0.5,"reset_time":"2026-12-19T07:55:53Z"}]}]}}}"#;
    const LIMITS: &str = r#"{"jsonrpc":"2.0","id":2,"result":{"rateLimits":{"primary":{"usedPercent":25,"windowDurationMins":300,"resetsAt":1766131553},"secondary":{"usedPercent":50,"windowDurationMins":10080,"resetsAt":1766563200},"credits":{"balance":"53600"},"planType":"pro"}}}"#;

    fn script(dir: &FsPath, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn fake_codex(dir: &FsPath) -> PathBuf {
        let body = format!(
            "echo noise\nwhile read line; do case \"$line\" in *'\"id\":2'*) echo '{LIMITS}'; break;; esac; done\nsleep 30"
        );
        script(dir, "codex", &body)
    }

    #[tokio::test]
    async fn refresh_reports_both_providers() {
        let dir = tempfile::tempdir().unwrap();
        let agy = script(dir.path(), "agy", &format!("echo '{USAGE}'"));
        let codex = fake_codex(dir.path());
        let cache = QuotaCache::new(true);
        assert!(cache.snapshot().await.refreshed_at.is_none());
        let snapshot = cache.refresh(&agy, &codex).await;
        assert!(snapshot.refreshed_at.is_some());
        assert!(!snapshot.refreshing);
        let ids: Vec<&str> = snapshot.providers.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["antigravity", "codex"]);
        let gemini = &snapshot.providers[0];
        assert_eq!(gemini.status, "ok");
        assert_eq!(gemini.buckets[0].label, "Gemini · 5h");
        assert_eq!(gemini.buckets[0].remaining_pct, 50.0);
        let pro = &snapshot.providers[1];
        assert_eq!(pro.status, "ok");
        assert_eq!(pro.plan.as_deref(), Some("pro"));
        assert_eq!(pro.buckets[1].window, "7d");
        assert_eq!(pro.buckets[1].remaining_pct, 50.0);
        assert_eq!(cache.snapshot().await.providers.len(), 2);
    }

    #[tokio::test]
    async fn failures_degrade_per_provider() {
        let dir = tempfile::tempdir().unwrap();
        let agy = script(dir.path(), "agy", "exit 3");
        let missing = dir.path().join("absent");
        let cache = QuotaCache::new(true);
        let snapshot = cache.refresh(&agy, &missing).await;
        assert_eq!(snapshot.providers[0].status, "error");
        assert!(
            snapshot.providers[0]
                .error
                .as_deref()
                .unwrap()
                .contains("exited")
        );
        assert!(snapshot.providers[0].buckets.is_empty());
        assert_eq!(snapshot.providers[1].status, "unavailable");
        let junk = script(dir.path(), "junk", "echo '<html>'");
        let closed = script(dir.path(), "closed", "exit 0");
        let snapshot = cache.refresh(&junk, &closed).await;
        assert_eq!(snapshot.providers[0].status, "error");
        assert_eq!(snapshot.providers[1].status, "error");
        assert!(snapshot.providers[1].error.is_some());
    }

    #[tokio::test]
    async fn failure_preserves_stale_buckets() {
        let dir = tempfile::tempdir().unwrap();
        let agy_ok = script(dir.path(), "agy_ok", &format!("echo '{USAGE}'"));
        let agy_fail = script(dir.path(), "agy_fail", "exit 3");
        let codex = fake_codex(dir.path());
        let cache = QuotaCache::new(true);
        let first = cache.refresh(&agy_ok, &codex).await;
        assert_eq!(first.providers[0].status, "ok");
        assert_eq!(first.providers[0].buckets.len(), 1);
        let second = cache.refresh(&agy_fail, &codex).await;
        let gemini = &second.providers[0];
        assert_eq!(gemini.status, "stale");
        assert_eq!(gemini.buckets.len(), 1);
        assert_eq!(gemini.buckets[0].remaining_pct, 50.0);
        assert!(gemini.error.as_deref().unwrap().contains("exited"));
        assert_eq!(second.providers[1].status, "ok");
    }

    #[tokio::test]
    async fn concurrent_refreshes_share_one_probe() {
        let dir = tempfile::tempdir().unwrap();
        let count = dir.path().join("count");
        let body = format!("echo x >> {}\nsleep 0.4\necho '{USAGE}'", count.display());
        let agy = script(dir.path(), "agy", &body);
        let codex = fake_codex(dir.path());
        let cache = Arc::new(QuotaCache::new(true));
        let runs: Vec<_> = (0..5)
            .map(|_| {
                let (cache, agy, codex) = (cache.clone(), agy.clone(), codex.clone());
                tokio::spawn(async move { cache.refresh(&agy, &codex).await })
            })
            .collect();
        for run in runs {
            assert_eq!(run.await.unwrap().providers.len(), 2);
        }
        assert_eq!(fs::read_to_string(&count).unwrap().lines().count(), 1);
    }

    #[tokio::test]
    async fn disabled_cache_never_spawns() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("ran");
        let agy = script(dir.path(), "agy", &format!("touch {}", marker.display()));
        let cache = QuotaCache::default();
        let snapshot = cache.refresh(&agy, &agy).await;
        assert!(snapshot.providers.is_empty());
        assert!(snapshot.refreshed_at.is_none());
        assert!(!marker.exists());
    }

    #[tokio::test]
    async fn bridge_keeps_quota_bins_after_config_is_consumed() {
        let dir = tempfile::tempdir().unwrap();
        let (agy, codex) = (PathBuf::from("/opt/agy"), PathBuf::from("/opt/codex"));
        let mut cfg = crate::config::Config {
            runtime: Some(crate::config::Settings {
                codex: codex.clone(),
                agy: agy.clone(),
                pi: "pi".into(),
                workshop: "workshop".into(),
                url: Some("http://127.0.0.1:1".into()),
            }),
            dir: dir.path().to_path_buf(),
            bind: "127.0.0.1:0".parse().unwrap(),
            host: "localhost".into(),
            web: None,
            inbox_timeout: Duration::from_secs(60),
        };
        let bridge = crate::bridge::Runtime::new(&mut cfg);
        assert!(cfg.runtime.is_none());
        assert_eq!(bridge.quota_bins(), Some((agy, codex)));
        let mut stub = crate::config::Config {
            runtime: None,
            ..cfg
        };
        assert_eq!(crate::bridge::Runtime::new(&mut stub).quota_bins(), None);
    }

    #[test]
    fn sweetspot_guidance_follows_pool_ratio() {
        let provider = |id: &str, remaining: f64| QuotaProvider {
            id: id.into(),
            buckets: vec![QuotaBucket {
                remaining_pct: remaining,
                ..Default::default()
            }],
            ..Default::default()
        };
        let value = sweetspot_value(&QuotaSnapshot {
            providers: vec![provider("antigravity", 80.0), provider("codex", 20.0)],
            ..Default::default()
        });
        assert_eq!(value["tier"], "G2");
        assert_eq!(value["guidance"], "prefer_codex");
    }
}
