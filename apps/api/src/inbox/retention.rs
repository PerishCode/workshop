use crate::*;
use std::time::Duration;

const DEFAULT_STREAM_DAYS: i64 = 7;
const DEFAULT_DOMAIN_DAYS: i64 = 30;
const MAX_DAYS: i64 = 365_000;
const BATCH_SIZE: usize = 2000;
const MAX_BATCHES_PER_TICK: usize = 200;

pub fn startup_delay() -> Duration {
    Duration::from_secs(30)
}

pub fn tick_interval() -> Duration {
    Duration::from_secs(6 * 3600)
}

fn parse_days(raw: Option<&str>, default: i64) -> i64 {
    raw.and_then(|v| v.trim().parse::<i64>().ok())
        .map(|d| d.clamp(1, MAX_DAYS))
        .unwrap_or(default)
}

fn retention_days() -> (i64, i64) {
    let stream = parse_days(
        std::env::var("WORKSHOP_EVENT_STREAM_RETENTION_DAYS")
            .ok()
            .as_deref(),
        DEFAULT_STREAM_DAYS,
    );
    let domain = parse_days(
        std::env::var("WORKSHOP_EVENT_DOMAIN_RETENTION_DAYS")
            .ok()
            .as_deref(),
        DEFAULT_DOMAIN_DAYS,
    );
    (stream, domain)
}

pub async fn tick(app: &App) {
    let (stream_days, domain_days) = retention_days();
    let now = Clock::now_utc();
    let stream_cutoff = now - time::Duration::days(stream_days);
    let domain_cutoff = now - time::Duration::days(domain_days);
    let mut stream_deleted = 0usize;
    let mut tool_deleted = 0usize;
    let mut domain_deleted = 0usize;
    for _ in 0..MAX_BATCHES_PER_TICK {
        if app.upgrade.draining().await {
            return;
        }
        let step = {
            let db = app.db.lock().await;
            db.prune_events_batch(stream_cutoff, domain_cutoff, BATCH_SIZE)
        };
        match step {
            Ok(report) if report.total() == 0 => break,
            Ok(report) => {
                stream_deleted += report.stream_deleted;
                tool_deleted += report.tool_deleted;
                domain_deleted += report.domain_deleted;
            }
            Err(err) => {
                let msg = format!("event retention prune failed: {err}");
                crate::bridge::log::log_line("retention", &msg);
                return;
            }
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let total = stream_deleted + tool_deleted + domain_deleted;
    if total > 0 && !app.upgrade.draining().await {
        let _ = app.db.lock().await.checkpoint_wal_passive();
        crate::bridge::log::log_line(
            "retention",
            &format!(
                "pruned {total} events (stream={stream_deleted} tool={tool_deleted} domain={domain_deleted})"
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddrV4;
    use tokio::sync::broadcast;

    fn test_app(dir: &std::path::Path) -> App {
        let mut cfg = config::Config {
            runtime: None,
            dir: dir.to_path_buf(),
            bind: "127.0.0.1:0".parse::<SocketAddrV4>().unwrap(),
            host: "localhost".into(),
            web: None,
            inbox_timeout: Duration::from_secs(300),
        };
        let bridge = bridge::Runtime::new(&mut cfg);
        let upgrade = upgrade::Upgrade::new(&cfg);
        Arc::new(Context {
            config: cfg,
            db: Mutex::new(Store::open(dir.join("state")).unwrap()),
            prompts: Default::default(),
            operations: Default::default(),
            inbox: Default::default(),
            bus: broadcast::channel(64).0,
            bridge,
            browser: Default::default(),
            gui: Default::default(),
            upgrade,
            quota: Default::default(),
            read_limit: Default::default(),
        })
    }

    #[test]
    fn parses_and_clamps_retention_days() {
        assert_eq!(parse_days(None, 7), 7);
        assert_eq!(parse_days(Some(""), 7), 7);
        assert_eq!(parse_days(Some("abc"), 30), 30);
        assert_eq!(parse_days(Some("0"), 7), 1);
        assert_eq!(parse_days(Some("-5"), 30), 1);
        assert_eq!(parse_days(Some(" 14 "), 7), 14);
        assert_eq!(parse_days(Some("999999999999"), 30), MAX_DAYS);
    }

    #[tokio::test]
    async fn tick_runs_when_idle_and_skips_when_draining() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let lid = LeaseId::new();
        let delta = |s: &str| EventPayload::TurnDelta {
            lease_id: lid,
            delta: s.into(),
        };
        {
            let db = app.db.lock().await;
            db.append_event(None, delta("recent-1")).unwrap();
            db.append_event(None, delta("recent-2")).unwrap();
        }
        tick(&app).await;
        let count = app.db.lock().await.events_since(0, 10).unwrap().len();
        assert_eq!(count, 2);
        let req = upgrade::Request {
            force: true,
            when_idle: false,
            timeout: 1,
            restart_host: false,
            notify: None,
        };
        app.upgrade.request(app.clone(), req).await.unwrap();
        assert!(app.upgrade.draining().await);
        let _guard = app.db.lock().await;
        tokio::time::timeout(Duration::from_millis(200), tick(&app))
            .await
            .unwrap();
    }
}
