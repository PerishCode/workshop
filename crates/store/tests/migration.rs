use rusqlite::Connection;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::*;
use workshop_store::*;
const V8_DDL: &str = "
PRAGMA journal_mode=WAL;
PRAGMA foreign_keys=ON;
CREATE TABLE groups(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE);
CREATE TABLE templates(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,name TEXT AS (json_extract(data,'$.name')) STORED NOT NULL UNIQUE);
CREATE TABLE agents(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,name TEXT AS (json_extract(data,'$.name')) STORED NOT NULL,counter TEXT NOT NULL DEFAULT '0',UNIQUE(id,group_id),UNIQUE(group_id,name),FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE);
CREATE TABLE leases(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,agent_id TEXT AS (json_extract(data,'$.agent_id')) STORED NOT NULL,generation INTEGER AS (json_extract(data,'$.generation')) STORED NOT NULL,active INTEGER AS (json_extract(data,'$.active')) STORED NOT NULL,UNIQUE(agent_id,generation),UNIQUE(id,agent_id,group_id),FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE,FOREIGN KEY(agent_id,group_id) REFERENCES agents(id,group_id) ON DELETE CASCADE);
CREATE TABLE tasks(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,assignee_agent_id TEXT AS (json_extract(data,'$.assignee_agent_id')) STORED NOT NULL,issuer_agent_id TEXT AS (json_extract(data,'$.issuer_agent_id')) STORED,FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE,FOREIGN KEY(assignee_agent_id,group_id) REFERENCES agents(id,group_id),FOREIGN KEY(issuer_agent_id,group_id) REFERENCES agents(id,group_id));
CREATE TABLE posts(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,author_agent_id TEXT AS (json_extract(data,'$.author_agent_id')) STORED,seq INTEGER AS (json_extract(data,'$.seq')) STORED NOT NULL,UNIQUE(group_id,seq),FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE,FOREIGN KEY(author_agent_id,group_id) REFERENCES agents(id,group_id));
CREATE TABLE cursors(data TEXT NOT NULL,agent_id TEXT AS (json_extract(data,'$.agent_id')) STORED NOT NULL UNIQUE,FOREIGN KEY(agent_id) REFERENCES agents(id) ON DELETE CASCADE);
CREATE TABLE materials(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,author_agent_id TEXT AS (json_extract(data,'$.author_agent_id')) STORED,name TEXT AS (json_extract(data,'$.name')) STORED NOT NULL,version INTEGER AS (json_extract(data,'$.version')) STORED NOT NULL,UNIQUE(group_id,name,version),FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE,FOREIGN KEY(author_agent_id,group_id) REFERENCES agents(id,group_id));
CREATE TABLE turns(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,agent_id TEXT AS (json_extract(data,'$.agent_id')) STORED NOT NULL,lease_id TEXT AS (json_extract(data,'$.lease_id')) STORED NOT NULL,ended_at TEXT AS (json_extract(data,'$.ended_at')) STORED,FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE,FOREIGN KEY(agent_id,group_id) REFERENCES agents(id,group_id) ON DELETE CASCADE,FOREIGN KEY(lease_id,agent_id,group_id) REFERENCES leases(id,agent_id,group_id) ON DELETE CASCADE);
CREATE TABLE projects(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL UNIQUE,seq INTEGER NOT NULL DEFAULT 0,FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE);
CREATE TABLE items(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,project_id TEXT AS (json_extract(data,'$.project_id')) STORED NOT NULL,group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,key TEXT AS (json_extract(data,'$.key')) STORED NOT NULL,UNIQUE(project_id,key),UNIQUE(id,group_id),FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE);
CREATE TABLE checkouts(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,item_id TEXT AS (json_extract(data,'$.item_id')) STORED,FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE,FOREIGN KEY(item_id,group_id) REFERENCES items(id,group_id));
CREATE UNIQUE INDEX current ON leases(agent_id) WHERE active=1;
CREATE TABLE events(seq INTEGER PRIMARY KEY AUTOINCREMENT,group_id TEXT REFERENCES groups(id) ON DELETE CASCADE,at TEXT NOT NULL,payload TEXT NOT NULL);
CREATE TABLE handoff(id INTEGER PRIMARY KEY CHECK(id=1),data TEXT NOT NULL);
PRAGMA user_version=8;
";
fn user_version(path: &std::path::Path) -> i64 {
    Connection::open(path)
        .unwrap()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap()
}
#[test]
fn v8_to_v9_preserves_data_and_allows_retired_name_reuse() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let gid = GroupId::new();
    let aid = AgentId::new();
    let lid = LeaseId::new();
    let tid = TaskId::new();
    let mid = MaterialId::new();
    let pid = ProjectId::new();
    let iid = ItemId::new();
    let now = OffsetDateTime::now_utc();
    let stamp = now
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    {
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(V8_DDL).unwrap();
        let group_json = serde_json::json!({
            "id": gid, "title": "V8", "goal": null, "leader_agent_id": aid,
            "status": "active", "created_at": stamp, "updated_at": stamp
        });
        let agent_json = serde_json::json!({
            "id": aid, "group_id": gid, "template_id": null, "name": "Worker",
            "tags": ["system:worker"], "harness": "codex", "tier": "standard",
            "model": "gpt-6.3-astra", "effort": "medium", "worktree_path": null,
            "branch": null, "active_lease": lid, "turn_state": "completed",
            "created_at": stamp
        });
        let lease_json = serde_json::json!({
            "id": lid, "agent_id": aid, "group_id": gid, "generation": 4,
            "harness": "codex", "model": "gpt-6.3-astra", "token_hash": "h",
            "thread_ref": "t-1", "active": true, "started_at": stamp, "ended_at": null
        });
        let task_json = serde_json::json!({
            "id": tid, "group_id": gid, "kind": "implement",
            "assignee_agent_id": aid, "issuer_agent_id": aid,
            "status": "open", "repair_budget": 1, "repair_count": 0,
            "title": "Keep", "summary": "v8", "material_ids": [], "verdict": null,
            "created_at": stamp, "updated_at": stamp
        });
        let post_json = serde_json::json!({
            "id": PostId::new(), "seq": 1, "group_id": gid,
            "author_agent_id": null, "author_label": "workshop",
            "body": "legacy notice", "mentions": [], "material_ids": [],
            "created_at": stamp
        });
        let cursor_json = serde_json::json!({
            "agent_id": aid, "last_seq": 1, "updated_at": stamp
        });
        let mat_json = serde_json::json!({
            "id": mid, "group_id": gid, "name": "doc", "version": 1,
            "kind": "brief", "content": "ok", "author_agent_id": aid,
            "created_at": stamp
        });
        let turn_json = serde_json::json!({
            "id": TurnId::new(), "group_id": gid, "agent_id": aid, "lease_id": lid,
            "template_id": null, "harness": "codex", "model": "gpt-6.3-astra",
            "state": "completed", "prompt": "[Board #1 from Leader] hi",
            "output": "done", "tools": [],
            "usage": {"input": 1, "output": 1, "cached": 0, "total": 2},
            "started_at": stamp, "ended_at": stamp, "error": null
        });
        let project_json = serde_json::json!({
            "id": pid, "group_id": gid, "title": "P", "summary": "",
            "repos": [], "created_at": stamp, "updated_at": stamp
        });
        let item_json = serde_json::json!({
            "id": iid, "project_id": pid, "group_id": gid, "key": "P-1",
            "title": "Item", "summary": "", "lane": "backlog", "priority": "p1",
            "task_ids": [tid], "verifications": [], "created_at": stamp, "updated_at": stamp
        });
        for (sql, val) in [
            ("INSERT INTO groups(data) VALUES (?)", group_json),
            (
                "INSERT INTO agents(data, counter) VALUES (?, '4')",
                agent_json,
            ),
            ("INSERT INTO leases(data) VALUES (?)", lease_json),
            ("INSERT INTO tasks(data) VALUES (?)", task_json),
            ("INSERT INTO posts(data) VALUES (?)", post_json),
            ("INSERT INTO cursors(data) VALUES (?)", cursor_json),
            ("INSERT INTO materials(data) VALUES (?)", mat_json),
            ("INSERT INTO turns(data) VALUES (?)", turn_json),
            (
                "INSERT INTO projects(data, seq) VALUES (?, 1)",
                project_json,
            ),
            ("INSERT INTO items(data) VALUES (?)", item_json),
        ] {
            raw.execute(sql, [val.to_string()]).unwrap();
        }
    }
    let mut db = Store::open(&path).unwrap();
    let migrated = db.get_agent(aid).unwrap().unwrap();
    assert_eq!(migrated.name, "Worker");
    assert!(!migrated.is_retired());
    assert_eq!(db.list_leases(gid).unwrap().len(), 1);
    assert_eq!(db.list_tasks(gid).unwrap().len(), 1);
    let posts = db.list_posts(gid, 0).unwrap();
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].origin, PostOrigin::System);
    assert_eq!(db.get_cursor(aid).unwrap().unwrap().last_seq, 1);
    assert_eq!(db.list_materials(gid).unwrap().len(), 1);
    let turns = db.list_turns(Some(gid)).unwrap();
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0].origin, TurnOrigin::Board);
    assert_eq!(db.list_items(gid).unwrap().len(), 1);
    let duplicate = Agent {
        id: AgentId::new(),
        active_lease: None,
        ..migrated.clone()
    };
    assert!(db.create_agent(&duplicate).is_err());
    db.deactivate_lease(lid).unwrap();
    let mut retired = db.get_agent(aid).unwrap().unwrap();
    retired.retired_at = Some(now);
    retired.retire_reason = Some("rotated".into());
    db.update_agent(&retired).unwrap();
    assert!(db.active_agents().unwrap().is_empty());
    db.create_agent(&duplicate).unwrap();
    assert_eq!(db.list_agents(gid).unwrap().len(), 2);
    let next_lease = db
        .issue_lease(Lease {
            id: LeaseId::new(),
            agent_id: aid,
            group_id: gid,
            generation: 0,
            harness: HarnessKind::Codex,
            model: "gpt-6.3-astra".into(),
            token_hash: "tok".into(),
            thread_ref: None,
            charter_rev: 0,
            bylaws_rev: 0,
            active: true,
            started_at: now,
            ended_at: None,
        })
        .unwrap();
    assert_eq!(next_lease.generation, 5);
    assert!(db.active_agents().unwrap().is_empty());
    drop(db);
    assert_eq!(user_version(&path), 23);
    let raw = Connection::open(&path).unwrap();
    let mut fk = raw.prepare("PRAGMA foreign_key_check").unwrap();
    assert!(!fk.exists([]).unwrap());
}
#[test]
fn v9_to_v10_adds_providers_table_non_destructively() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let gid = GroupId::new();
    let tid = TemplateId::new();
    let now = OffsetDateTime::now_utc();
    let stamp = now
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    {
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(V8_DDL).unwrap();
        raw.execute_batch(
            "CREATE TABLE v9_check AS SELECT 1;
             DROP TABLE v9_check;
             ALTER TABLE agents ADD COLUMN retired_at TEXT AS (json_extract(data,'$.retired_at')) STORED;
             PRAGMA user_version=9;",
        )
        .unwrap();
        let group_json = serde_json::json!({
            "id": gid, "title": "V9", "goal": null, "leader_agent_id": null,
            "status": "active", "created_at": stamp, "updated_at": stamp
        });
        let tpl_json = serde_json::json!({
            "id": tid, "name": "v9-custom", "harness": "codex", "tier": "standard",
            "model": "gpt-6.3-astra", "effort": "medium", "description": "",
            "context": "v9", "builtin": false, "created_at": stamp, "updated_at": stamp
        });
        raw.execute(
            "INSERT INTO groups(data) VALUES (?)",
            [group_json.to_string()],
        )
        .unwrap();
        raw.execute(
            "INSERT INTO templates(data) VALUES (?)",
            [tpl_json.to_string()],
        )
        .unwrap();
    }
    let db = Store::open(&path).unwrap();
    assert_eq!(db.list_groups().unwrap().len(), 1);
    assert_eq!(db.get_template(tid).unwrap().unwrap().provider_id, None);
    assert!(db.list_providers().unwrap().is_empty());
    let prid = ProviderId::new();
    let provider = Provider {
        id: prid,
        name: "relay".into(),
        harness: HarnessKind::Codex,
        base_url: "https://relay.example.com/v1".into(),
        wire_api: WireApi::Responses,
        has_api_key: true,
        api_key_hint: "sk-…abcd".into(),
        created_at: now,
        updated_at: now,
    };
    db.create_provider(&provider).unwrap();
    assert_eq!(db.get_provider(prid).unwrap(), Some(provider.clone()));
    assert_eq!(db.find_provider("relay").unwrap(), Some(provider.clone()));
    assert_eq!(db.list_providers().unwrap(), vec![provider.clone()]);
    let mut tpl = db.get_template(tid).unwrap().unwrap();
    tpl.provider_id = Some(prid);
    db.update_template(&tpl).unwrap();
    let refs = db.templates_using_provider(prid).unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].id, tid);
    let mut updated = provider.clone();
    updated.wire_api = WireApi::Chat;
    db.update_provider(&updated).unwrap();
    assert_eq!(
        db.get_provider(prid).unwrap().unwrap().wire_api,
        WireApi::Chat
    );
    db.delete_provider(prid).unwrap();
    assert!(db.list_providers().unwrap().is_empty());
    drop(db);
    assert_eq!(user_version(&path), 23);
}
#[test]
fn v10_to_v11_adds_settings_table_non_destructively() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let gid = GroupId::new();
    let now = OffsetDateTime::now_utc();
    let stamp = now
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    {
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(V8_DDL).unwrap();
        raw.execute_batch(
            "ALTER TABLE agents ADD COLUMN retired_at TEXT AS (json_extract(data,'$.retired_at')) STORED;
             CREATE TABLE providers(data TEXT NOT NULL, id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE, name TEXT AS (json_extract(data,'$.name')) STORED NOT NULL UNIQUE);
             PRAGMA user_version=10;",
        )
        .unwrap();
        let group_json = serde_json::json!({
            "id": gid, "title": "V10", "goal": null, "leader_agent_id": null,
            "status": "active", "created_at": stamp, "updated_at": stamp
        });
        raw.execute(
            "INSERT INTO groups(data) VALUES (?)",
            [group_json.to_string()],
        )
        .unwrap();
    }
    let db = Store::open(&path).unwrap();
    let groups = db.list_groups().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].title, "V10");
    assert_eq!(db.get_hint_config().unwrap(), HintConfig::default());
    let custom = HintConfig {
        enabled: false,
        interval_mins: 45,
        condition: HintCondition::Always,
        max_consecutive: 5,
        message: "Check board".into(),
    };
    db.save_hint_config(&custom).unwrap();
    assert_eq!(db.get_hint_config().unwrap(), custom);
}
#[test]
fn v11_to_v12_adds_signals_table_non_destructively() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    {
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(V8_DDL).unwrap();
        raw.execute_batch(
            "ALTER TABLE agents ADD COLUMN retired_at TEXT AS (json_extract(data,'$.retired_at')) STORED;
             CREATE TABLE providers(data TEXT NOT NULL, id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE, name TEXT AS (json_extract(data,'$.name')) STORED NOT NULL UNIQUE);
             CREATE TABLE settings(key TEXT PRIMARY KEY, data TEXT NOT NULL);
             PRAGMA user_version=11;",
        )
        .unwrap();
    }
    let db = Store::open(&path).unwrap();
    assert_eq!(db.get_feedback_config().unwrap(), FeedbackConfig::default());
    assert!(!db.has_open_signals().unwrap());
    let now = OffsetDateTime::now_utc();
    let sig = Signal {
        id: SignalId::new(),
        kind: SignalKind::Tool,
        status: SignalStatus::Open,
        title: "slow cli".into(),
        detail: "takes 20s".into(),
        target: Some("sqlctl".into()),
        source_group_id: None,
        source_agent_id: None,
        source_lease_id: None,
        source_harness: None,
        source_model: None,
        source_cwd: None,
        source_repo_root: None,
        resolution: None,
        item_id: None,
        external_ref: None,
        created_at: now,
        updated_at: now,
    };
    db.create_signal(&sig).unwrap();
    assert!(db.has_open_signals().unwrap());
    assert_eq!(
        db.list_signals(Some(SignalStatus::Open), None, 10).unwrap(),
        vec![sig]
    );
}
#[test]
fn v17_to_v18_adds_channel_admission_tables_non_destructively() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let now = OffsetDateTime::now_utc();
    let s = now
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let (cid, rid, gid, iid) = (
        ChannelId::new(),
        RouteId::new(),
        GroupId::new(),
        IngressId::new(),
    );
    {
        let db = Store::open(&path).unwrap();
        let g: Group = serde_json::from_value(serde_json::json!({"id": gid, "title": "Ops", "status": "active", "created_at": s, "updated_at": s})).unwrap();
        db.create_group(&g).unwrap();
        let ch: Channel = serde_json::from_value(serde_json::json!({"id": cid, "name": "feishu-ops", "kind": "feishu", "mode": "ingress_and_delivery", "status": "connected", "delivery_policy": "secretary_only", "app_id": "cli_x", "bot_open_id": null, "admin_open_id": null, "has_credentials": false, "credential_hint": null, "last_event_at": null, "last_error": null, "created_at": s, "updated_at": s})).unwrap();
        db.save_channel(&ch).unwrap();
        drop(db);
        let raw = Connection::open(&path).unwrap();
        let route_v17 = serde_json::json!({"id": rid, "channel_id": cid, "chat_filter": "any", "chat_ids": [], "sender_ids": [], "require_mention": false, "target_group_id": gid, "feed_mode": "post_only", "ack_onit": false, "enabled": true, "created_at": s, "updated_at": s});
        let ing_v17 = serde_json::json!({"id": iid, "channel_id": cid, "external_id": "om_v17", "chat_id": "oc_1", "chat_type": "group", "root_id": null, "anchor_key": "thread:oc_1/om_v17", "sender_id": "ou_1", "sender_name": null, "sender_type": "user", "mentions": [], "mentioned_bot": false, "text": "legacy", "raw_event_type": "im.message.receive_v1", "matched_route_ids": [], "posted_group_ids": [], "created_at": s});
        raw.execute(
            "INSERT INTO channel_routes(data) VALUES (?)",
            [route_v17.to_string()],
        )
        .unwrap();
        raw.execute(
            "INSERT INTO channel_ingress(data) VALUES (?)",
            [ing_v17.to_string()],
        )
        .unwrap();
        raw.execute_batch("DROP TABLE IF EXISTS channel_rules; DROP TABLE IF EXISTS channel_breakers; PRAGMA user_version=17;").unwrap();
    }
    let db = Store::open(&path).unwrap();
    assert!(!db.get_channel_route(rid).unwrap().unwrap().allow_wake);
    let legacy = db.get_ingress(iid).unwrap().unwrap();
    assert_eq!(legacy.status, IngressStatus::Recorded);
    let r_low: StaticRule = serde_json::from_value(serde_json::json!({"id": RuleId::new(), "channel_id": cid, "priority": 20, "enabled": true, "keyword": "ping", "action": {"type": "drop_silent"}, "cooldown_secs": 0, "created_at": s, "updated_at": s})).unwrap();
    let r_high: StaticRule = serde_json::from_value(serde_json::json!({"id": RuleId::new(), "channel_id": cid, "priority": 5, "enabled": true, "prefix": "/help", "action": {"type": "static_reply", "text": "help text"}, "cooldown_secs": 60, "created_at": s, "updated_at": s})).unwrap();
    db.save_channel_rule(&r_low).unwrap();
    db.save_channel_rule(&r_high).unwrap();
    let rules = db.list_channel_rules(cid).unwrap();
    assert_eq!(
        (rules.len(), rules[0].id, rules[1].id),
        (2, r_high.id, r_low.id)
    );
    let mut cfg = db.channel_breaker_or_default(cid).unwrap();
    assert_eq!(cfg.quota_floor_pct, 25.0);
    cfg.mode = CircuitMode::Open;
    cfg.degrade_reply = Some("paused".into());
    db.save_channel_breaker(&cfg).unwrap();
    assert_eq!(db.get_channel_breaker(cid).unwrap(), Some(cfg));
    for (ext, status) in [
        ("m1", IngressStatus::Handled0Token),
        ("m2", IngressStatus::Quarantined),
        ("m3", IngressStatus::QuotaShed),
        ("m4", IngressStatus::Woke),
    ] {
        let mut ev = legacy.clone();
        ev.id = IngressId::new();
        ev.external_id = ext.into();
        ev.status = status;
        ev.created_at = now;
        assert!(db.record_ingress(&ev).unwrap());
    }
    let c = db.channel_admission_counts_today(cid, now).unwrap();
    assert_eq!((c.handled_0token, c.blocked, c.wakes), (1, 2, 1));
    let dlv = ChannelDelivery {
        id: DeliveryId::new(),
        channel_id: cid,
        idempotency_key: "adm:1".into(),
        status: DeliveryStatus::Applied,
        delivery_kind: DeliveryKind::Message,
        data: serde_json::json!({"kind": "admission_reply"}),
        created_at: now,
        updated_at: now,
    };
    assert!(db.create_channel_delivery(&dlv).unwrap());
    assert_eq!(
        db.list_channel_deliveries_audit(Some(cid), Some(DeliveryStatus::Applied), 10)
            .unwrap(),
        vec![dlv]
    );
    db.delete_channel_rule(r_low.id).unwrap();
    assert_eq!(db.list_channel_rules(cid).unwrap().len(), 1);
    db.delete_channel(cid).unwrap();
    assert!(db.list_channel_rules(cid).unwrap().is_empty());
    assert!(db.get_channel_breaker(cid).unwrap().is_none());
    drop(db);
    assert!(user_version(&path) >= 18);
}
#[test]
fn v18_to_v19_adds_group_inspections_non_destructively() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let s = OffsetDateTime::now_utc().format(&Rfc3339).unwrap();
    let gid = GroupId::new();
    let db = Store::open(&path).unwrap();
    let g: Group = serde_json::from_value(serde_json::json!({"id": gid, "title": "Resident", "status": "active", "created_at": s, "updated_at": s})).unwrap();
    db.create_group(&g).unwrap();
    drop(db);
    Connection::open(&path)
        .unwrap()
        .execute_batch("DROP TABLE IF EXISTS group_inspections; PRAGMA user_version=18;")
        .unwrap();
    let db = Store::open(&path).unwrap();
    assert!(db.get_group(gid).unwrap().unwrap().labels.is_empty());
    let rec: GroupInspection = serde_json::from_value(serde_json::json!({"id": GroupInspection::new_id(), "group_id": gid, "trigger": INSPECTION_TRIGGER_PERIODIC, "status": INSPECTION_STATUS_RUNNING, "started_at": s})).unwrap();
    db.create_inspection(&rec).unwrap();
    assert_eq!(db.latest_inspection(gid).unwrap().unwrap().id, rec.id);
    let cid = ChannelId::new();
    let channel: Channel = serde_json::from_value(serde_json::json!({"id":cid,"name":"Primary Bot","kind":"feishu","mode":"ingress_and_delivery","status":"connected","delivery_policy":"secretary_only","has_credentials":false,"last_event_at":null,"retired_at":null,"created_at":s,"updated_at":s})).unwrap();
    db.save_channel(&channel).unwrap();
    let draft: ChannelDraft = serde_json::from_value(serde_json::json!({"id":ChannelDraftId::new(),"channel_id":cid,"status":"pending","author_label":"worker","target":{"type":"send_message","receive_id_type":"chat_id","receive_id":"chat-demo"},"markdown":"hello","gate_verdict":"allow","published_at":null,"created_at":s,"updated_at":s})).unwrap();
    db.create_channel_draft(&draft).unwrap();
    assert_eq!(db.get_channel_draft(draft.id).unwrap().unwrap(), draft);
    assert_eq!(
        db.list_channel_drafts(cid, Some(DraftStatus::Pending), 10)
            .unwrap(),
        vec![draft]
    );
    drop(db);
    assert_eq!(user_version(&path), 23);
    let raw = Connection::open(&path).unwrap();
    raw.execute_batch(
        "DROP INDEX IF EXISTS idx_interactions_material;
         ALTER TABLE interactions DROP COLUMN material_id;
         DROP TABLE IF EXISTS channel_security_events;
         PRAGMA user_version=20;",
    )
    .unwrap();
    drop(raw);
    let db = Store::open(&path).unwrap();
    let sec: ChannelSecurityEvent = serde_json::from_value(serde_json::json!({"id":ChannelSecurityEventId::new(),"channel_id":cid,"chat_id":"chat-demo","direction":"inbound","severity":"high","kind":"inbound_risk","code":"prompt_injection:ignore_instructions","summary":"risk","risk_flags":["prompt_injection:ignore_instructions"],"created_at":s})).unwrap();
    db.record_security_event(&sec).unwrap();
    assert_eq!(
        db.list_security_events(cid, Some("chat-demo"), 10).unwrap(),
        vec![sec]
    );
    drop(db);
    assert_eq!(user_version(&path), 23);
    let cols: Vec<String> = Connection::open(&path)
        .unwrap()
        .prepare("SELECT name FROM pragma_table_xinfo('interactions')")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert!(cols.iter().any(|c| c == "material_id"));
}
