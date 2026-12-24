use std::{
    collections::VecDeque,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};
use workshop_core::LeaseId;

const MAX_ERROR_CHARS: usize = 512;
const MAX_STOPPING_TRACKED: usize = 256;

#[derive(Default)]
pub struct StopTracker(Mutex<VecDeque<LeaseId>>);

impl StopTracker {
    pub fn mark_opt(&self, id: Option<LeaseId>) {
        let Some(id) = id else {
            return;
        };
        let mut queue = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if !queue.contains(&id) {
            if queue.len() >= MAX_STOPPING_TRACKED {
                queue.pop_front();
            }
            queue.push_back(id);
        }
    }

    pub fn clear_opt(&self, id: Option<LeaseId>) {
        let Some(id) = id else {
            return;
        };
        let mut queue = self.0.lock().unwrap_or_else(|e| e.into_inner());
        queue.retain(|item| *item != id);
    }

    pub fn take(&self, id: LeaseId) -> bool {
        let mut queue = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pos) = queue.iter().position(|item| *item == id) else {
            return false;
        };
        queue.remove(pos);
        true
    }
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".1");
    PathBuf::from(name)
}

fn backup_tmp_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".1.tmp");
    PathBuf::from(name)
}

pub fn log_line(scope: &str, msg: &str) {
    let ts = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    let line = format!("[{ts}] [{scope}] {msg}\n");
    let _ = io::Write::write_all(&mut io::stderr().lock(), line.as_bytes());
}

pub fn rotate_if_large(path: &Path, max_bytes: u64) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    if meta.len() < max_bytes {
        return;
    }
    if let Err(err) = fs::rename(path, backup_path(path)) {
        log_line(
            "log",
            &format!("failed to rotate {}: {err}", path.display()),
        );
    }
}

fn try_compact_in_place(path: &Path, max_bytes: u64) -> io::Result<()> {
    let meta = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };
    if meta.len() < max_bytes {
        return Ok(());
    }
    let tmp = backup_tmp_path(path);
    if let Err(err) = fs::copy(path, &tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp, backup_path(path)) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    fs::File::options().write(true).open(path)?.set_len(0)?;
    Ok(())
}

pub fn compact_in_place(path: &Path, max_bytes: u64) {
    if let Err(err) = try_compact_in_place(path, max_bytes) {
        log_line(
            "log",
            &format!("failed to compact {}: {err}", path.display()),
        );
    }
}

pub fn format_turn_error(stderr: &str) -> String {
    let trimmed = stderr.trim();
    if trimmed.is_empty() {
        return "runtime session exited unexpectedly".into();
    }
    match trimmed.char_indices().rev().nth(MAX_ERROR_CHARS - 1) {
        Some((idx, _)) => trimmed[idx..].to_string(),
        None => trimmed.to_string(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{App, Context, pump::process};
    use serde_json::json;
    use std::io::Write;
    use workshop_core::{Agent, AgentId, Group, GroupId, Lease, LeaseId, SYSTEM_WORKER, TurnState};
    use workshop_runtime::RuntimeEvent as Event;

    pub(crate) fn test_app(dir: &Path) -> App {
        let mut cfg = crate::config::Config {
            runtime: None,
            dir: dir.to_path_buf(),
            bind: "127.0.0.1:0".parse::<std::net::SocketAddrV4>().unwrap(),
            host: "localhost".into(),
            web: None,
            inbox_timeout: std::time::Duration::from_secs(60),
        };
        let bridge = crate::bridge::Runtime::new(&mut cfg);
        let upgrade = crate::upgrade::Upgrade::new(&cfg);
        std::sync::Arc::new(Context {
            config: cfg,
            db: tokio::sync::Mutex::new(workshop_store::Store::open(dir.join("state")).unwrap()),
            prompts: Default::default(),
            operations: Default::default(),
            inbox: Default::default(),
            bus: tokio::sync::broadcast::channel(64).0,
            bridge,
            browser: Default::default(),
            gui: Default::default(),
            upgrade,
            quota: Default::default(),
            read_limit: Default::default(),
        })
    }

    pub(crate) fn seed_started_turn(app: &App) -> (AgentId, LeaseId) {
        let now = "2026-01-01T00:00:00Z";
        let gid = GroupId::new();
        let group: Group = serde_json::from_value(json!({
            "id": gid, "title": "LogTest", "status": "active",
            "created_at": now, "updated_at": now
        }))
        .unwrap();
        let agent: Agent = serde_json::from_value(json!({
            "id": AgentId::new(), "group_id": gid, "name": "Worker",
            "tags": [SYSTEM_WORKER], "harness": "codex", "tier": "standard",
            "model": "gpt-6.3-astra", "effort": "medium", "turn_state": "queued",
            "created_at": now
        }))
        .unwrap();
        let lease: Lease = serde_json::from_value(json!({
            "id": LeaseId::new(), "agent_id": agent.id, "group_id": gid,
            "generation": 1, "harness": "codex", "model": "gpt-6.3-astra",
            "token_hash": "digest", "thread_ref": "thread-1", "active": true,
            "started_at": now, "ended_at": null
        }))
        .unwrap();
        let mut db = app.db.try_lock().unwrap();
        db.create_group(&group).unwrap();
        db.create_agent(&agent).unwrap();
        let issued = db.issue_lease(lease).unwrap();
        (agent.id, issued.id)
    }

    #[test]
    fn rotate_if_large_rotates_and_replaces_backup() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("runtime-host.log");
        let backup = dir.path().join("runtime-host.log.1");

        rotate_if_large(&log, 10);
        assert!(!backup.exists());

        fs::write(&log, "small").unwrap();
        rotate_if_large(&log, 10);
        assert!(log.exists());
        assert!(!backup.exists());

        fs::write(&log, "0123456789").unwrap();
        rotate_if_large(&log, 10);
        assert!(!log.exists());
        assert_eq!(fs::read_to_string(&backup).unwrap(), "0123456789");

        fs::write(&log, "replacement-payload").unwrap();
        rotate_if_large(&log, 10);
        assert!(!log.exists());
        assert_eq!(fs::read_to_string(&backup).unwrap(), "replacement-payload");
    }

    #[test]
    fn compact_in_place_copies_and_truncates_open_fd() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("daemon.log");
        let backup = dir.path().join("daemon.log.1");

        compact_in_place(&log, 10);
        assert!(!log.exists());
        assert!(!backup.exists());

        fs::write(&log, "short").unwrap();
        compact_in_place(&log, 10);
        assert_eq!(fs::read_to_string(&log).unwrap(), "short");
        assert!(!backup.exists());

        let mut writer = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .unwrap();
        writer.write_all(b"-more-bytes").unwrap();
        writer.flush().unwrap();

        compact_in_place(&log, 10);
        assert_eq!(fs::read_to_string(&backup).unwrap(), "short-more-bytes");
        assert_eq!(fs::metadata(&log).unwrap().len(), 0);

        writer.write_all(b"after-compact").unwrap();
        writer.flush().unwrap();
        assert_eq!(fs::read_to_string(&log).unwrap(), "after-compact");
    }

    #[test]
    fn format_turn_error_handles_empty_short_and_multibyte_utf8() {
        assert_eq!(format_turn_error(""), "runtime session exited unexpectedly");
        assert_eq!(
            format_turn_error("  \n\t "),
            "runtime session exited unexpectedly"
        );
        assert_eq!(format_turn_error("  boom\n "), "boom");

        let exact: String = "x".repeat(512);
        assert_eq!(format_turn_error(&exact), exact);

        let long_ascii = format!("{}tail-end", "a".repeat(600));
        let formatted = format_turn_error(&long_ascii);
        assert_eq!(formatted.chars().count(), 512);
        assert!(formatted.ends_with("tail-end"));

        let multi = format!("{}{}", "中".repeat(500), "🚀".repeat(20));
        let truncated = format_turn_error(&multi);
        assert_eq!(truncated.chars().count(), 512);
        assert!(truncated.starts_with('中'));
        assert!(truncated.ends_with(&"🚀".repeat(20)));
    }

    #[tokio::test]
    async fn exited_event_with_stderr_persists_turn_error() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let (agent_id, lease_id) = seed_started_turn(&app);

        process(
            &app,
            Event::TurnState {
                agent_id,
                lease_id,
                state: TurnState::Started,
            },
        )
        .await;
        process(
            &app,
            Event::Exited {
                lease_id,
                agent_id,
                stderr: "  fatal: runtime crashed\n".into(),
            },
        )
        .await;

        let db = app.db.lock().await;
        let turn = db.latest_turn(lease_id).unwrap().unwrap();
        assert_eq!(turn.state, TurnState::Failed);
        assert_eq!(turn.error.as_deref(), Some("fatal: runtime crashed"));
    }

    #[tokio::test]
    async fn exited_event_empty_stderr_and_failed_turn_state_persist_default_errors() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let (agent_a, lease_a) = seed_started_turn(&app);
        let (agent_b, lease_b) = seed_started_turn(&app);

        process(
            &app,
            Event::TurnState {
                agent_id: agent_a,
                lease_id: lease_a,
                state: TurnState::Started,
            },
        )
        .await;
        process(
            &app,
            Event::Exited {
                lease_id: lease_a,
                agent_id: agent_a,
                stderr: String::new(),
            },
        )
        .await;

        process(
            &app,
            Event::TurnState {
                agent_id: agent_b,
                lease_id: lease_b,
                state: TurnState::Failed,
            },
        )
        .await;

        let db = app.db.lock().await;
        let turn_a = db.latest_turn(lease_a).unwrap().unwrap();
        assert_eq!(turn_a.state, TurnState::Failed);
        assert_eq!(
            turn_a.error.as_deref(),
            Some("runtime session exited unexpectedly")
        );

        let turn_b = db.latest_turn(lease_b).unwrap().unwrap();
        assert_eq!(turn_b.state, TurnState::Failed);
        assert_eq!(turn_b.error.as_deref(), Some("turn failed in runtime"));
    }

    #[test]
    fn stop_tracker_marks_clears_and_takes_once() {
        let tracker = StopTracker::default();
        let a = LeaseId::new();
        let b = LeaseId::new();
        tracker.mark_opt(None);
        tracker.mark_opt(Some(a));
        tracker.mark_opt(Some(b));
        assert!(tracker.take(a));
        assert!(!tracker.take(a));
        tracker.clear_opt(Some(b));
        assert!(!tracker.take(b));
    }
}
