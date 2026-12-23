use rusqlite::{Connection, OptionalExtension};
use time::OffsetDateTime;
use workshop_core::*;
fn builtin(
    name: &str,
    harness: HarnessKind,
    tier: Tier,
    model: &str,
    effort: Effort,
    description: &str,
) -> Template {
    let now = OffsetDateTime::now_utc();
    Template {
        id: TemplateId::new(),
        name: name.into(),
        harness,
        tier,
        model: model.into(),
        effort,
        description: description.into(),
        context: String::new(),
        builtin: true,
        provider_id: None,
        created_at: now,
        updated_at: now,
    }
}
pub fn default_templates() -> Vec<Template> {
    vec![
        builtin(
            "agy-heavy",
            HarnessKind::Antigravity,
            Tier::Heavy,
            "gemini-4-neon-high",
            Effort::High,
            "Heavy Antigravity preset for group leaders, architecture, and final verdicts.",
        ),
        builtin(
            "agy-standard",
            HarnessKind::Antigravity,
            Tier::Standard,
            "gemini-helium-high",
            Effort::High,
            "Standard Antigravity preset for complex workers, multi-module edits, and reviews.",
        ),
        builtin(
            "agy-light",
            HarnessKind::Antigravity,
            Tier::Light,
            "gemini-helium-medium",
            Effort::Medium,
            "Light Antigravity preset for bounded single-module L1 implementation, PR polish, exploration, tests, and routine checks.",
        ),
        builtin(
            "codex-heavy",
            HarnessKind::Codex,
            Tier::Heavy,
            "gpt-6.3-astra",
            Effort::High,
            "Heavy Codex preset for group leaders, architecture, and complex problem solving.",
        ),
        builtin(
            "codex-standard",
            HarnessKind::Codex,
            Tier::Standard,
            "gpt-6.3-astra",
            Effort::Medium,
            "Standard Codex preset for complex workers, feature implementation, and debugging.",
        ),
        builtin(
            "codex-light",
            HarnessKind::Codex,
            Tier::Light,
            "gpt-6.2-sol",
            Effort::Medium,
            "Light Codex preset for bounded single-module L1 implementation, PR polish, targeted edits, scans, and verification.",
        ),
    ]
}
fn prune_stale_builtin(db: &Connection, defaults: &[Template]) -> rusqlite::Result<()> {
    let names: Vec<&str> = defaults.iter().map(|t| t.name.as_str()).collect();
    let mut stmt =
        db.prepare("SELECT id, data FROM templates WHERE json_extract(data,'$.builtin')=1")?;
    let rows: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, raw) in rows {
        let Ok(tpl) = serde_json::from_str::<Template>(&raw) else {
            continue;
        };
        if !names.contains(&tpl.name.as_str()) && tpl.name != "pi-light" {
            db.execute("DELETE FROM templates WHERE id=?", [id])?;
        }
    }
    Ok(())
}
fn refresh_row(db: &Connection, mut item: Template, refresh_builtin: bool) -> rusqlite::Result<()> {
    let row: Option<(String, bool)> = db
        .query_row(
            "SELECT data, coalesce(json_extract(data,'$.builtin'),0)=1 FROM templates WHERE name=?",
            [&item.name],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    match row {
        None => {
            let data = serde_json::to_string(&item).expect("serialize builtin template");
            db.execute("INSERT INTO templates(data) VALUES (?)", [data])?;
        }
        Some((raw, true)) if refresh_builtin => {
            let should_update = if let Ok(old) = serde_json::from_str::<Template>(&raw) {
                item.id = old.id;
                item.created_at = old.created_at;
                item.updated_at = old.updated_at;
                item != old
            } else {
                true
            };
            update_template(db, item, should_update)?;
        }
        Some(_) => {}
    }
    Ok(())
}
fn update_template(db: &Connection, item: Template, should_update: bool) -> rusqlite::Result<()> {
    if !should_update {
        return Ok(());
    }
    let data = serde_json::to_string(&item).expect("serialize builtin template");
    db.execute(
        "UPDATE templates SET data=? WHERE name=?",
        [data, item.name],
    )?;
    Ok(())
}
fn seed_templates(db: &Connection, refresh_builtin: bool) -> rusqlite::Result<()> {
    let defaults = default_templates();
    if refresh_builtin {
        prune_stale_builtin(db, &defaults)?;
    }
    for item in defaults {
        refresh_row(db, item, refresh_builtin)?;
    }
    Ok(())
}
fn rebuild_agents(tx: &Connection) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE agents_v9(             data TEXT NOT NULL, id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,
            name TEXT AS (json_extract(data,'$.name')) STORED NOT NULL,
            retired_at TEXT AS (json_extract(data,'$.retired_at')) STORED,
            counter TEXT NOT NULL DEFAULT '0',
            UNIQUE(id,group_id),
            FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE
        );
        INSERT INTO agents_v9(rowid,data,counter) SELECT rowid,data,counter FROM agents ORDER BY rowid;
        DROP TABLE agents;
        ALTER TABLE agents_v9 RENAME TO agents;",
    )
}
pub fn migrate(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch("PRAGMA journal_mode=WAL;")?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let needs_rebuild = (5..9).contains(&version);
    let target_version = 23;
    if version > 0 && version < 9 {
        db.execute_batch("PRAGMA foreign_keys=OFF;")?;
    } else {
        db.execute_batch("PRAGMA foreign_keys=ON;")?;
    }
    let tx = db.unchecked_transaction()?;
    if version < 20 {
        tx.execute_batch(crate::channel::draft::SCHEMA)?;
    }
    if version > 0 && version < 5 {
        tx.execute_batch(
            "PRAGMA foreign_keys=OFF;
             DROP TABLE IF EXISTS checkouts;
             DROP TABLE IF EXISTS items;
             DROP TABLE IF EXISTS projects;
             DROP TABLE IF EXISTS turns;
             DROP TABLE IF EXISTS events;
             DROP TABLE IF EXISTS tasks;
             DROP TABLE IF EXISTS materials;
             DROP TABLE IF EXISTS cursors;
             DROP TABLE IF EXISTS posts;
             DROP TABLE IF EXISTS leases;
             DROP TABLE IF EXISTS agents;
             DROP TABLE IF EXISTS templates;
             DROP TABLE IF EXISTS groups;
             DROP TABLE IF EXISTS approvals;
             DROP TABLE IF EXISTS obligations;
             DROP TABLE IF EXISTS bindings;
             DROP TABLE IF EXISTS seats;
             DROP TABLE IF EXISTS formations;
             DROP TABLE IF EXISTS sessions;
             PRAGMA foreign_keys=ON;",
        )?;
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS groups(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE
        );
        CREATE TABLE IF NOT EXISTS telemetry_events(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            ts TEXT NOT NULL,
            component TEXT NOT NULL,
            action TEXT NOT NULL,
            label TEXT,
            track TEXT,
            surface TEXT,
            group_id TEXT,
            duration_ms INTEGER
        );
        CREATE INDEX IF NOT EXISTS telemetry_events_ts ON telemetry_events(ts DESC);
        CREATE INDEX IF NOT EXISTS telemetry_events_surface_ts ON telemetry_events(surface, ts DESC);
        CREATE TABLE IF NOT EXISTS templates(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            name TEXT AS (json_extract(data,'$.name')) STORED NOT NULL UNIQUE
        );
        CREATE TABLE IF NOT EXISTS providers(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            name TEXT AS (json_extract(data,'$.name')) STORED NOT NULL UNIQUE
        );
        CREATE TABLE IF NOT EXISTS agents(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,
            name TEXT AS (json_extract(data,'$.name')) STORED NOT NULL,
            retired_at TEXT AS (json_extract(data,'$.retired_at')) STORED,
            counter TEXT NOT NULL DEFAULT '0',
            UNIQUE(id,group_id),
            FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS leases(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,
            agent_id TEXT AS (json_extract(data,'$.agent_id')) STORED NOT NULL,
            generation INTEGER AS (json_extract(data,'$.generation')) STORED NOT NULL,
            active INTEGER AS (json_extract(data,'$.active')) STORED NOT NULL,
            UNIQUE(agent_id,generation),
            UNIQUE(id,agent_id,group_id),
            FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE,
            FOREIGN KEY(agent_id,group_id) REFERENCES agents(id,group_id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS tasks(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,
            assignee_agent_id TEXT AS (json_extract(data,'$.assignee_agent_id')) STORED NOT NULL,
            issuer_agent_id TEXT AS (json_extract(data,'$.issuer_agent_id')) STORED,
            FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE,
            FOREIGN KEY(assignee_agent_id,group_id) REFERENCES agents(id,group_id),
            FOREIGN KEY(issuer_agent_id,group_id) REFERENCES agents(id,group_id)
        );
        CREATE TABLE IF NOT EXISTS posts(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,
            author_agent_id TEXT AS (json_extract(data,'$.author_agent_id')) STORED,
            seq INTEGER AS (json_extract(data,'$.seq')) STORED NOT NULL,
            UNIQUE(group_id,seq),
            FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE,
            FOREIGN KEY(author_agent_id,group_id) REFERENCES agents(id,group_id)
        );
        CREATE TABLE IF NOT EXISTS cursors(
            data TEXT NOT NULL,
            agent_id TEXT AS (json_extract(data,'$.agent_id')) STORED NOT NULL UNIQUE,
            FOREIGN KEY(agent_id) REFERENCES agents(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS materials(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,
            author_agent_id TEXT AS (json_extract(data,'$.author_agent_id')) STORED,
            name TEXT AS (json_extract(data,'$.name')) STORED NOT NULL,
            version INTEGER AS (json_extract(data,'$.version')) STORED NOT NULL,
            UNIQUE(group_id,name,version),
            FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE,
            FOREIGN KEY(author_agent_id,group_id) REFERENCES agents(id,group_id)
        );
        CREATE TABLE IF NOT EXISTS turns(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,
            agent_id TEXT AS (json_extract(data,'$.agent_id')) STORED NOT NULL,
            lease_id TEXT AS (json_extract(data,'$.lease_id')) STORED NOT NULL,
            ended_at TEXT AS (json_extract(data,'$.ended_at')) STORED,
            FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE,
            FOREIGN KEY(agent_id,group_id) REFERENCES agents(id,group_id) ON DELETE CASCADE,
            FOREIGN KEY(lease_id,agent_id,group_id) REFERENCES leases(id,agent_id,group_id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS projects(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL UNIQUE,
            seq INTEGER NOT NULL DEFAULT 0,
            FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS items(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            project_id TEXT AS (json_extract(data,'$.project_id')) STORED NOT NULL,
            group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,
            key TEXT AS (json_extract(data,'$.key')) STORED NOT NULL,
            UNIQUE(project_id,key),
            UNIQUE(id,group_id),
            FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,
            FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS checkouts(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,
            item_id TEXT AS (json_extract(data,'$.item_id')) STORED,
            FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE,
            FOREIGN KEY(item_id,group_id) REFERENCES items(id,group_id)
        );
        CREATE UNIQUE INDEX IF NOT EXISTS current ON leases(agent_id) WHERE active=1;CREATE INDEX IF NOT EXISTS idx_tasks_group ON tasks(group_id);CREATE INDEX IF NOT EXISTS idx_turns_group ON turns(group_id);CREATE INDEX IF NOT EXISTS idx_turns_lease ON turns(lease_id);CREATE INDEX IF NOT EXISTS idx_items_group ON items(group_id);CREATE INDEX IF NOT EXISTS idx_checkouts_group ON checkouts(group_id);CREATE INDEX IF NOT EXISTS idx_checkouts_item ON checkouts(item_id);
        CREATE TABLE IF NOT EXISTS events(
            seq INTEGER PRIMARY KEY AUTOINCREMENT,
            group_id TEXT REFERENCES groups(id) ON DELETE CASCADE,
            at TEXT NOT NULL,
            payload TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS stream ON events(group_id,seq);
        CREATE INDEX IF NOT EXISTS idx_events_type_group_seq ON events(json_extract(payload,'$.type'),group_id,seq);
        CREATE TABLE IF NOT EXISTS handoff(
            id INTEGER PRIMARY KEY CHECK(id=1),
            data TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS settings(
            key TEXT PRIMARY KEY,
            data TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS signals(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            status TEXT AS (json_extract(data,'$.status')) STORED NOT NULL,
            kind TEXT AS (json_extract(data,'$.kind')) STORED NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_signals_status ON signals(status);
        CREATE TABLE IF NOT EXISTS dispatches(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            target_group_id TEXT AS (json_extract(data,'$.target_group_id')) STORED NOT NULL,
            status TEXT AS (json_extract(data,'$.status')) STORED NOT NULL,
            FOREIGN KEY(target_group_id) REFERENCES groups(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_dispatches_status_target ON dispatches(status,target_group_id);
        CREATE TABLE IF NOT EXISTS wake_alarms(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            group_id TEXT AS (json_extract(data,'$.group_id')) STORED NOT NULL,
            status TEXT AS (json_extract(data,'$.status')) STORED NOT NULL,
            FOREIGN KEY(group_id) REFERENCES groups(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_wake_alarms_status_group ON wake_alarms(status,group_id);
        CREATE TABLE IF NOT EXISTS interactions(
            data TEXT NOT NULL,
            id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
            source_group_id TEXT AS (json_extract(data,'$.source_group_id')) STORED NOT NULL,
            status TEXT AS (json_extract(data,'$.status')) STORED NOT NULL,
            target TEXT AS (json_extract(data,'$.target')) STORED NOT NULL,
            material_id TEXT AS (json_extract(data,'$.material_id')) VIRTUAL,
            FOREIGN KEY(source_group_id) REFERENCES groups(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_interactions_status_target_group ON interactions(status,target,source_group_id);
        CREATE TABLE IF NOT EXISTS interaction_secrets(
            interaction_id TEXT PRIMARY KEY,
            ciphertext TEXT NOT NULL,
            nonce TEXT NOT NULL,
            expires_at TEXT NOT NULL,
            FOREIGN KEY(interaction_id) REFERENCES interactions(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_interaction_secrets_expires ON interaction_secrets(expires_at);
        CREATE TABLE IF NOT EXISTS channels(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,name TEXT AS (json_extract(data,'$.name')) STORED NOT NULL,retired_at TEXT AS (json_extract(data,'$.retired_at')) STORED);
        CREATE TABLE IF NOT EXISTS channel_routes(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,channel_id TEXT AS (json_extract(data,'$.channel_id')) STORED NOT NULL,target_group_id TEXT AS (json_extract(data,'$.target_group_id')) STORED NOT NULL,FOREIGN KEY(channel_id) REFERENCES channels(id) ON DELETE CASCADE);
        CREATE TABLE IF NOT EXISTS channel_ingress(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,channel_id TEXT AS (json_extract(data,'$.channel_id')) STORED NOT NULL,external_id TEXT AS (json_extract(data,'$.external_id')) STORED NOT NULL,created_at TEXT AS (json_extract(data,'$.created_at')) STORED NOT NULL,UNIQUE(channel_id,external_id),FOREIGN KEY(channel_id) REFERENCES channels(id) ON DELETE CASCADE);
        CREATE TABLE IF NOT EXISTS channel_deliveries(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,channel_id TEXT AS (json_extract(data,'$.channel_id')) STORED NOT NULL,idempotency_key TEXT AS (json_extract(data,'$.idempotency_key')) STORED NOT NULL,status TEXT AS (json_extract(data,'$.status')) STORED NOT NULL,UNIQUE(channel_id,idempotency_key),FOREIGN KEY(channel_id) REFERENCES channels(id) ON DELETE CASCADE);
        CREATE TABLE IF NOT EXISTS channel_projections(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,channel_id TEXT AS (json_extract(data,'$.channel_id')) STORED NOT NULL,FOREIGN KEY(channel_id) REFERENCES channels(id) ON DELETE CASCADE);
        CREATE TABLE IF NOT EXISTS channel_secrets(channel_id TEXT PRIMARY KEY,ciphertext TEXT NOT NULL,nonce TEXT NOT NULL,updated_at TEXT NOT NULL,FOREIGN KEY(channel_id) REFERENCES channels(id) ON DELETE CASCADE);
        CREATE TABLE IF NOT EXISTS channel_rules(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,channel_id TEXT AS (json_extract(data,'$.channel_id')) STORED NOT NULL,priority INTEGER AS (json_extract(data,'$.priority')) STORED NOT NULL,enabled INTEGER AS (json_extract(data,'$.enabled')) STORED NOT NULL,FOREIGN KEY(channel_id) REFERENCES channels(id) ON DELETE CASCADE);
        CREATE TABLE IF NOT EXISTS channel_breakers(channel_id TEXT PRIMARY KEY,data TEXT NOT NULL,FOREIGN KEY(channel_id) REFERENCES channels(id) ON DELETE CASCADE);
        CREATE INDEX IF NOT EXISTS idx_channel_routes_channel ON channel_routes(channel_id);
        CREATE INDEX IF NOT EXISTS idx_channel_routes_group ON channel_routes(target_group_id);
        CREATE INDEX IF NOT EXISTS idx_channel_ingress_channel_created ON channel_ingress(channel_id,created_at DESC);
        CREATE INDEX IF NOT EXISTS idx_channel_ingress_channel_status ON channel_ingress(channel_id,json_extract(data,'$.status'),created_at DESC);
        CREATE INDEX IF NOT EXISTS idx_channel_deliveries_channel_status ON channel_deliveries(channel_id,status);CREATE INDEX IF NOT EXISTS idx_channel_rules_channel_priority ON channel_rules(channel_id,priority);
        CREATE TABLE IF NOT EXISTS group_inspections(id TEXT PRIMARY KEY,group_id TEXT NOT NULL,trigger TEXT NOT NULL,status TEXT NOT NULL,inspector_agent_id TEXT,material_id TEXT,summary TEXT,started_at TEXT NOT NULL,ended_at TEXT);CREATE INDEX IF NOT EXISTS idx_group_inspections_group_started ON group_inspections(group_id,started_at DESC);",
    )?;
    if needs_rebuild {
        rebuild_agents(&tx)?;
    }
    if version > 0 && version < 21 {
        let present: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_xinfo('interactions') WHERE name='material_id')", [], |row| row.get(0))?;
        if !present {
            tx.execute_batch("ALTER TABLE interactions ADD COLUMN material_id TEXT AS (json_extract(data,'$.material_id')) VIRTUAL;")?;
        }
    }
    if version < 22 {
        crate::channel::security::migrate(&tx)?;
    }
    if version < 23 {
        crate::channel::identity::migrate(&tx)?;
    }
    crate::channel::broker::migrate(&tx)?;
    crate::channel::identity::ensure_chat_tags(&tx)?;
    crate::group::intake::migrate(&tx)?;
    crate::dashboard::migrate_turns(&tx)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS people(id TEXT PRIMARY KEY,handle TEXT NOT NULL UNIQUE,name TEXT NOT NULL,pronoun TEXT,role TEXT,domains_json TEXT NOT NULL DEFAULT '[]',collaboration_scope TEXT,feishu_open_id TEXT,feishu_p2p_chat_id TEXT,forgejo_login TEXT,github_login TEXT,email TEXT,created_at TEXT NOT NULL,updated_at TEXT NOT NULL);CREATE INDEX IF NOT EXISTS idx_people_feishu_open_id ON people(feishu_open_id);CREATE INDEX IF NOT EXISTS idx_people_feishu_p2p_chat_id ON people(feishu_p2p_chat_id);CREATE INDEX IF NOT EXISTS idx_people_forgejo_login ON people(forgejo_login);CREATE INDEX IF NOT EXISTS idx_people_github_login ON people(github_login);CREATE INDEX IF NOT EXISTS idx_people_email ON people(email);")?;
    tx.execute_batch(&format!(
        "CREATE INDEX IF NOT EXISTS idx_interactions_material ON interactions(material_id);
         CREATE UNIQUE INDEX IF NOT EXISTS idx_agents_active_name ON agents(group_id,name) WHERE retired_at IS NULL;
         CREATE INDEX IF NOT EXISTS idx_groups_parent ON groups(json_extract(data,'$.parent_group_id'));
         PRAGMA user_version={target_version};",
    ))?;
    seed_templates(&tx, true)?;
    tx.execute(
        "INSERT OR IGNORE INTO settings(key,data) VALUES ('charter',?)",
        [serde_json::to_string(&Charter::default()).expect("serialize default charter")],
    )?;
    if needs_rebuild {
        let mut stmt = tx.prepare("PRAGMA foreign_key_check")?;
        if stmt.exists([])? {
            return Err(rusqlite::Error::InvalidQuery);
        }
    }
    tx.commit()?;
    db.execute_batch("PRAGMA foreign_keys=ON;")?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    #[test]
    fn v15_builtin_refresh_preserves_identity_and_custom_templates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state");
        let db = Store::open(&path).unwrap();
        let stale = db
            .list_templates()
            .unwrap()
            .into_iter()
            .find(|t| t.name == "agy-standard")
            .unwrap();
        let custom = Template {
            id: TemplateId::new(),
            name: "custom-stable".into(),
            harness: HarnessKind::Codex,
            tier: Tier::Light,
            model: "custom-model".into(),
            effort: Effort::Low,
            description: "custom".into(),
            context: String::new(),
            builtin: false,
            provider_id: None,
            created_at: stale.created_at,
            updated_at: stale.updated_at,
        };
        db.create_template(&custom).unwrap();
        drop(db);
        let sql = Connection::open(&path).unwrap();
        let stale_model = serde_json::to_string(&Template {
            model: "gemini-4-hydrogen-high".into(),
            ..stale.clone()
        })
        .unwrap();
        sql.execute(
            "UPDATE templates SET data=? WHERE name='agy-standard'",
            [stale_model],
        )
        .unwrap();
        sql.execute_batch("PRAGMA user_version=16;").unwrap();
        drop(sql);
        let db = Store::open(&path).unwrap();
        let refreshed = db
            .list_templates()
            .unwrap()
            .into_iter()
            .find(|t| t.name == "agy-standard")
            .unwrap();
        assert_eq!(refreshed.model, "gemini-helium-high");
        assert_eq!(refreshed.id, stale.id);
        assert_eq!(refreshed.created_at, stale.created_at);
        let kept = db
            .list_templates()
            .unwrap()
            .into_iter()
            .find(|t| t.name == "custom-stable")
            .unwrap();
        assert_eq!(kept, custom);
    }
}
