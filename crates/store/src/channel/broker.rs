use crate::{Result, Store, json, many};
use rusqlite::{Connection, params};
use workshop_core::{BrokerAudit, ChannelId, redact_channel_text};

pub const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS channel_broker_audits(id TEXT PRIMARY KEY,channel_id TEXT NOT NULL,actor_kind TEXT NOT NULL,delegated_by TEXT,method TEXT NOT NULL,path TEXT NOT NULL,domain TEXT NOT NULL,scope TEXT NOT NULL,is_write INTEGER NOT NULL,allowed INTEGER NOT NULL,status_code INTEGER,error_code TEXT,duration_ms INTEGER NOT NULL,created_at TEXT NOT NULL,data TEXT NOT NULL,FOREIGN KEY(channel_id) REFERENCES channels(id) ON DELETE CASCADE);CREATE INDEX IF NOT EXISTS idx_channel_broker_audits_channel_created ON channel_broker_audits(channel_id,created_at DESC);";

pub fn migrate(tx: &Connection) -> rusqlite::Result<()> {
    tx.execute_batch(SCHEMA)
}

impl Store {
    pub fn record_broker_audit(&self, audit: &BrokerAudit) -> Result<()> {
        let mut clean = audit.clone();
        clean.path = redact_channel_text(&clean.path, &[]);
        clean.error = clean.error.as_deref().map(|s| redact_channel_text(s, &[]));
        clean.error_code = clean
            .error_code
            .as_deref()
            .map(|s| redact_channel_text(s, &[]));
        let created_at = clean
            .at
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default();
        self.0.execute(
            "INSERT OR REPLACE INTO channel_broker_audits(id,channel_id,actor_kind,delegated_by,method,path,domain,scope,is_write,allowed,status_code,error_code,duration_ms,created_at,data) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            params![
                clean.receipt_id,
                clean.channel_id.to_string(),
                clean.actor_kind.as_str(),
                clean.delegated_by,
                clean.method.as_str(),
                clean.path,
                clean.domain,
                clean.scope,
                i64::from(clean.is_write),
                i64::from(clean.allowed),
                clean.status.map(i64::from),
                clean.error_code,
                clean.duration_ms as i64,
                created_at,
                json(&clean)?,
            ],
        )?;
        Ok(())
    }

    pub fn list_broker_audits(&self, channel: ChannelId, limit: u32) -> Result<Vec<BrokerAudit>> {
        let cap = i64::from(limit.clamp(1, 500));
        many(
            &self.0,
            "SELECT data FROM channel_broker_audits WHERE channel_id=? ORDER BY created_at DESC, rowid DESC LIMIT ?",
            params![channel.to_string(), cap],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::OffsetDateTime;
    use workshop_core::{
        ActorKind, BrokerMethod, Channel, ChannelKind, ChannelMode, ChannelStatus, DeliveryPolicy,
        FooterMode,
    };

    fn channel() -> Channel {
        let now = OffsetDateTime::now_utc();
        Channel {
            id: ChannelId::new(),
            name: "ops".into(),
            kind: ChannelKind::Feishu,
            mode: ChannelMode::IngressAndDelivery,
            status: ChannelStatus::Connected,
            delivery_policy: DeliveryPolicy::SecretaryOnly,
            preserve_periods: false,
            footer_mode: FooterMode::CardOnly,
            app_id: None,
            bot_open_id: None,
            admin_open_id: None,
            has_credentials: false,
            credential_hint: None,
            last_event_at: None,
            last_error: None,
            created_at: now,
            updated_at: now,
            retired_at: None,
            alert_agent_id: None,
        }
    }

    #[test]
    fn broker_audits_persist_list_and_redact_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path().join("state")).unwrap();
        let ch = channel();
        db.save_channel(&ch).unwrap();
        let a1 = BrokerAudit {
            receipt_id: "brk_1".into(),
            channel_id: ch.id,
            actor_kind: ActorKind::Bot,
            delegated_by: None,
            method: BrokerMethod::Get,
            path: "/open-apis/calendar/v4/calendars".into(),
            domain: "calendar".into(),
            scope: "calendar:calendar:readonly".into(),
            is_write: false,
            allowed: true,
            status: Some(200),
            error: None,
            error_code: None,
            duration_ms: 14,
            at: OffsetDateTime::now_utc(),
        };
        let a2 = BrokerAudit {
            receipt_id: "brk_2".into(),
            channel_id: ch.id,
            actor_kind: ActorKind::User,
            delegated_by: Some("Operator".into()),
            method: BrokerMethod::Post,
            path: "/open-apis/auth/v3/token".into(),
            domain: "denied".into(),
            scope: "".into(),
            is_write: true,
            allowed: false,
            status: None,
            error: Some("Authorization Bearer tok_secret_abc".into()),
            error_code: Some("hard_blocked".into()),
            duration_ms: 2,
            at: OffsetDateTime::now_utc(),
        };
        db.record_broker_audit(&a1).unwrap();
        db.record_broker_audit(&a2).unwrap();
        let rows = db.list_broker_audits(ch.id, 10).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].receipt_id, "brk_2");
        assert_eq!(rows[0].actor_kind, ActorKind::User);
        assert_eq!(rows[0].delegated_by.as_deref(), Some("Operator"));
        assert!(!rows[0].allowed);
        assert_eq!(rows[0].error_code.as_deref(), Some("hard_blocked"));
        assert_eq!(rows[0].duration_ms, 2);
        assert!(!rows[0].error.as_deref().unwrap().contains("tok_secret_abc"));
        assert_eq!(rows[1].receipt_id, "brk_1");
        assert!(rows[1].allowed);
        assert_eq!(rows[1].status, Some(200));
        assert_eq!(db.list_broker_audits(ch.id, 1).unwrap().len(), 1);
    }
}
