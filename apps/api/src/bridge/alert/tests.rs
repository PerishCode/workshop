use super::*;
use crate::App;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::sync::Arc;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::sync::{Mutex, broadcast};
use workshop_core::*;
use workshop_store::Store;

pub(super) fn j<T: DeserializeOwned>(v: Value) -> T {
    serde_json::from_value(v).unwrap()
}
pub(super) fn rfc(at: OffsetDateTime) -> String {
    at.format(&Rfc3339).unwrap()
}
pub(super) fn secs(n: i64) -> Duration {
    Duration::seconds(n)
}

pub(super) struct World {
    _dir: tempfile::TempDir,
    pub(super) app: App,
    pub(super) secretary: GroupId,
    pub(super) leader: AgentId,
    pub(super) now: OffsetDateTime,
}

fn make_group(db: &Store, title: &str, at: OffsetDateTime) -> GroupId {
    let gid = GroupId::new();
    let ts = rfc(at);
    let g: Group = j(json!({
        "id": gid, "title": title, "leader_agent_id": null,
        "status": GroupStatus::Active, "created_at": ts, "updated_at": ts,
    }));
    db.create_group(&g).unwrap();
    gid
}

pub(super) fn make_agent(
    db: &mut Store,
    gid: GroupId,
    name: &str,
    tags: &[&str],
    at: OffsetDateTime,
) -> AgentId {
    let (aid, lid, ts) = (AgentId::new(), LeaseId::new(), rfc(at));
    let agent: Agent = j(json!({
        "id": aid, "group_id": gid, "name": name, "tags": tags, "harness": HarnessKind::Codex,
        "tier": "standard", "model": "test-model", "effort": "medium", "worktree_path": null,
        "branch": null, "active_lease": null, "turn_state": TurnState::Completed, "created_at": ts,
    }));
    let lease: Lease = j(json!({
        "id": lid, "agent_id": aid, "group_id": gid, "generation": 1, "harness": HarnessKind::Codex,
        "model": "test-model", "token_hash": "hash", "thread_ref": null, "active": true,
        "started_at": ts, "ended_at": null,
    }));
    db.create_agent(&agent).unwrap();
    db.issue_lease(lease).unwrap();
    aid
}

pub(super) fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("workshop.db")).unwrap();
    let now = OffsetDateTime::parse("2026-12-24T00:00:00Z", &Rfc3339).unwrap();
    let secretary = make_group(&db, "Secretary", now);
    let leader = make_agent(&mut db, secretary, "Leader", &[SYSTEM_LEADER], now);
    let mut group = db.get_group(secretary).unwrap().unwrap();
    group.leader_agent_id = Some(leader);
    db.update_group(&group).unwrap();
    let sec = SecretaryConfig {
        group_id: Some(secretary),
        ..Default::default()
    };
    db.save_secretary_config(&sec).unwrap();
    let mut cfg = crate::config::Config {
        runtime: None,
        dir: dir.path().to_path_buf(),
        bind: "127.0.0.1:0".parse().unwrap(),
        host: "localhost".into(),
        web: None,
        inbox_timeout: std::time::Duration::from_secs(60),
    };
    let app = Arc::new(crate::Context {
        db: Mutex::new(db),
        bus: broadcast::channel(64).0,
        operations: Default::default(),
        prompts: Default::default(),
        inbox: Default::default(),
        bridge: crate::bridge::Runtime::new(&mut cfg),
        browser: Default::default(),
        gui: Default::default(),
        upgrade: crate::upgrade::Upgrade::new(&cfg),
        quota: Arc::new(crate::routes::dashboard::quota::QuotaCache::new(false)),
        read_limit: Default::default(),
        config: cfg,
    });
    World {
        _dir: dir,
        app,
        secretary,
        leader,
        now,
    }
}

fn cand(fp: &str, kind: AlertKind, severity: AlertSeverity) -> AlertCandidate {
    AlertCandidate {
        kind,
        severity,
        fingerprint: fp.into(),
        cooldown_secs: 900,
        source_group_id: None,
        source_agent_id: None,
        subject_id: Some("sub".into()),
        preferred_agent_id: None,
        summary: "test alert".into(),
        suggested_action: "check".into(),
        evidence_json: json!({"ok": true}),
    }
}

async fn fire_ok(w: &World, fp: &str, sev: AlertSeverity, off: i64) -> FireOutcome {
    let c = cand(fp, AlertKind::ToolCallOversizedArgs, sev);
    fire_at(&w.app, c, w.now + secs(off)).await.unwrap()
}

#[tokio::test]
async fn dedup_cooldown_escalation_and_silent_resolve() {
    let w = world();
    let fp = "tool_call_oversized_args:a:run";
    let first = fire_ok(&w, fp, AlertSeverity::Warn, 0).await;
    assert!(matches!(first, FireOutcome::Notified(_)));
    let id = first.alert().id;
    let second = fire_ok(&w, fp, AlertSeverity::Warn, 60).await;
    assert!(matches!(second, FireOutcome::Suppressed(_)));
    assert_eq!(second.alert().occurrences, 2);
    let esc = fire_ok(&w, fp, AlertSeverity::High, 120).await;
    assert!(matches!(esc, FireOutcome::Notified(_)) && esc.alert().id == id);
    assert_eq!(
        (esc.alert().severity, esc.alert().occurrences),
        (AlertSeverity::High, 3)
    );
    assert!(matches!(
        fire_ok(&w, fp, AlertSeverity::High, 1050).await,
        FireOutcome::Notified(_)
    ));
    let posts = w.app.db.lock().await.list_posts(w.secretary, 0).unwrap();
    assert_eq!(posts.len(), 3);
    assert_eq!(posts[0].system_event.as_deref(), Some("internal_alert"));
    assert!(posts[0].woke_agent_ids.is_empty());
    assert_eq!(posts[1].woke_agent_ids, vec![w.leader]);
    assert_eq!(posts[2].woke_agent_ids, vec![w.leader]);
    assert!(
        posts[0]
            .body
            .contains(&format!("inspect: workshop alert show {id}"))
    );
    assert!(resolve_by_fingerprint(&*w.app.db.lock().await, fp, w.now, "done").is_some());
    assert_eq!(
        w.app
            .db
            .lock()
            .await
            .list_posts(w.secretary, 0)
            .unwrap()
            .len(),
        3
    );
}

#[tokio::test]
async fn routing_prefers_deputies_and_excludes_self() {
    let w = world();
    let (envoy, platform, issuer, child_gid) = {
        let mut db = w.app.db.lock().await;
        let envoy = make_agent(&mut db, w.secretary, "Envoy", &["secretary:envoy"], w.now);
        let platform = make_agent(
            &mut db,
            w.secretary,
            "Platform",
            &["domain:platform"],
            w.now,
        );
        let issuer = make_agent(&mut db, w.secretary, "Issuer", &["secretary:deputy"], w.now);
        let child_gid = make_group(&db, "Child", w.now);
        let ts = rfc(w.now);
        let dispatch: Dispatch = j(json!({
            "id": DispatchId::new(), "target_group_id": child_gid, "summary": "s", "body": "b",
            "source_ingress_id": null, "material_ids": [], "trigger": DispatchTrigger::Immediate,
            "auto_deliver": true, "wake_target": true, "status": DispatchStatus::Delivered,
            "note": null, "delivered_post_id": null, "issuer_group_id": w.secretary,
            "issuer_agent_id": issuer, "created_at": ts, "updated_at": ts,
        }));
        db.create_dispatch(&dispatch).unwrap();
        (envoy, platform, issuer, child_gid)
    };
    let db = w.app.db.lock().await;
    let r = |k, g, a| route::resolve_target(&db, k, g, a, None);
    let tool = AlertKind::ToolCallOversizedArgs;
    assert_eq!(
        r(AlertKind::ChannelIngressUnreplied, None, None),
        Some(envoy)
    );
    assert_eq!(r(tool, Some(child_gid), None), Some(issuer));
    assert_eq!(r(tool, Some(w.secretary), Some(platform)), Some(w.leader));
    assert_eq!(r(tool, Some(w.secretary), None), Some(platform));
}

#[tokio::test]
async fn tool_detectors_fire_and_resolve_without_file_false_positives() {
    let w = world();
    let aid = AgentId::new();
    let meta = tool::ToolMeta {
        agent_id: aid,
        group_id: w.secretary,
        agent_name: "Worker".into(),
    };
    let db = w.app.db.lock().await;
    let big = json!({"type": "tool", "name": "run_command", "arguments": {"command": "x".repeat(17_000)}});
    let fired = tool::on_tool_call(&db, &meta, &big, w.now);
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].kind, AlertKind::ToolCallOversizedArgs);
    assert!(
        fired[0].evidence_json["preview_head"]
            .as_str()
            .unwrap()
            .len()
            <= 160
    );
    db.put_alert(&build_fresh(&fired[0], w.now)).unwrap();
    for i in 0..5 {
        let rd = json!({"type": "tool", "name": "read_file", "arguments": {"path": format!("/tmp/f{i}.rs")}});
        assert!(tool::on_tool_call(&db, &meta, &rd, w.now).is_empty());
    }
    let cmd = json!({"type": "tool", "name": "run_command", "arguments": {"command": "FOO=1 git status -s"}});
    for i in 1..=10 {
        let hits = tool::on_tool_call(&db, &meta, &cmd, w.now);
        assert_eq!(hits.len(), usize::from(i >= 6));
        if i == 6 {
            assert_eq!(hits[0].severity, AlertSeverity::Warn);
            assert_eq!(
                hits[0].evidence_json["normalized_prefix"],
                "run_command:git status"
            );
            db.put_alert(&build_fresh(&hits[0], w.now)).unwrap();
        }
        if i == 9 {
            assert_eq!(hits[0].severity, AlertSeverity::Warn);
        }
        if i == 10 {
            assert_eq!(hits[0].severity, AlertSeverity::High);
        }
    }
    tool::on_turn_end(&db, aid, w.now + secs(5), true);
    assert!(
        db.get_firing_by_fingerprint(&fired[0].fingerprint)
            .unwrap()
            .is_some()
    );
    assert!(
        db.list_firing_alerts_by_prefix(&format!("tool_call_repeated_prefix:{aid}:"))
            .unwrap()
            .is_empty()
    );
    tool::on_turn_end(&db, aid, w.now + secs(10), true);
    assert!(
        db.get_firing_by_fingerprint(&fired[0].fingerprint)
            .unwrap()
            .is_none()
    );
}

#[test]
fn tool_prefix_unwraps_shell_string() {
    let item = json!({"arguments": {"command": "zsh -lc \"git status\""}});
    assert_eq!(
        tool::normalize_prefix("commandExecution", &item),
        Some("commandExecution:git status".into())
    );
}

#[test]
fn tool_prefix_unwraps_shell_argv() {
    let item = json!({"arguments": {"command": ["/bin/zsh", "-lc", "cd /tmp && cargo test -p workshopd"]}});
    assert_eq!(
        tool::normalize_prefix("commandExecution", &item),
        Some("commandExecution:cargo test".into())
    );
}

#[tokio::test]
async fn tool_prefix_wrapped_commands_only_repeat_identical_prefixes() {
    let w = world();
    let aid = AgentId::new();
    let meta = tool::ToolMeta {
        agent_id: aid,
        group_id: w.secretary,
        agent_name: "Worker".into(),
    };
    let db = w.app.db.lock().await;
    for command in ["git status", "cargo check", "git diff", "ls"] {
        let item = json!({"type": "tool", "name": "commandExecution", "arguments": {"command": format!("/bin/zsh -lc '{command}'")}});
        assert!(tool::on_tool_call(&db, &meta, &item, w.now).is_empty());
    }
    let item = |command| json!({"type": "tool", "name": "commandExecution", "arguments": {"command": format!("/bin/zsh -lc '{command}'")} });
    for i in 1..=6 {
        let hits = tool::on_tool_call(&db, &meta, &item("gh pr view"), w.now);
        assert_eq!(hits.len(), usize::from(i == 6));
        if i == 6 {
            assert_eq!(
                hits[0].evidence_json["normalized_prefix"],
                "commandExecution:gh pr"
            );
        }
    }
}

#[tokio::test]
async fn warn_is_silent_high_and_ingress_wake_and_flapping_keeps_cooldown() {
    let w = world();
    let fp = "tool_call_repeated_prefix:a:git status";
    let warn = fire_ok(&w, fp, AlertSeverity::Warn, 0).await;
    assert!(matches!(warn, FireOutcome::Notified(_)));
    assert_eq!(warn.alert().routed_agent_id, None);
    assert!(!w.app.inbox.has_items(w.leader));
    assert!(
        resolve_by_fingerprint(&*w.app.db.lock().await, fp, w.now + secs(10), "turn_end").is_some()
    );
    let flapped = fire_ok(&w, fp, AlertSeverity::Warn, 60).await;
    assert!(matches!(flapped, FireOutcome::Suppressed(_)));
    assert_eq!(flapped.alert().last_notified_at, Some(w.now));
    let after_cooldown = fire_ok(&w, fp, AlertSeverity::Warn, 950).await;
    assert!(matches!(after_cooldown, FireOutcome::Notified(_)));

    let ingress = cand(
        "channel_ingress_unreplied:c:i",
        AlertKind::ChannelIngressUnreplied,
        AlertSeverity::Warn,
    );
    let woke = fire_at(&w.app, ingress, w.now).await.unwrap();
    assert!(matches!(woke, FireOutcome::Notified(_)));
    assert_eq!(woke.alert().routed_agent_id, Some(w.leader));

    let posts = w.app.db.lock().await.list_posts(w.secretary, 0).unwrap();
    assert_eq!(posts.len(), 3);
    assert!(posts[0].woke_agent_ids.is_empty());
    assert!(posts[1].woke_agent_ids.is_empty());
    assert_eq!(posts[2].woke_agent_ids, vec![w.leader]);
}
