use crate::{Result, Store, json, many};
use rusqlite::{Connection, params_from_iter, types::Value};
use workshop_core::{ChannelId, ChannelSecurityEvent, GroupId, IngressEvent, IngressId};

pub const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS channel_security_events(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,channel_id TEXT AS (json_extract(data,'$.channel_id')) STORED NOT NULL,chat_id TEXT AS (json_extract(data,'$.chat_id')) STORED,severity TEXT AS (json_extract(data,'$.severity')) STORED NOT NULL,created_at TEXT AS (json_extract(data,'$.created_at')) STORED NOT NULL,FOREIGN KEY(channel_id) REFERENCES channels(id) ON DELETE CASCADE);CREATE INDEX IF NOT EXISTS idx_channel_security_channel_created ON channel_security_events(channel_id,created_at DESC);CREATE INDEX IF NOT EXISTS idx_channel_security_channel_chat_created ON channel_security_events(channel_id,chat_id,created_at DESC);CREATE INDEX IF NOT EXISTS idx_channel_ingress_channel_chat_created ON channel_ingress(channel_id,json_extract(data,'$.chat_id'),created_at DESC);";

pub fn migrate(tx: &Connection) -> rusqlite::Result<()> {
    tx.execute_batch(SCHEMA)?;
    let _ = has_ingress_column(tx, "data")?;
    Ok(())
}

pub fn has_ingress_column(tx: &Connection, column: &str) -> rusqlite::Result<bool> {
    let mut stmt = tx.prepare("PRAGMA table_info(channel_ingress)")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        if row.get::<_, String>(1)? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

impl Store {
    pub fn record_security_event(&self, event: &ChannelSecurityEvent) -> Result<()> {
        self.0.execute(
            "INSERT INTO channel_security_events(data) VALUES (?)",
            [json(event)?],
        )?;
        Ok(())
    }

    pub fn list_security_events(
        &self,
        channel: ChannelId,
        chat_id: Option<&str>,
        limit: u32,
    ) -> Result<Vec<ChannelSecurityEvent>> {
        let mut sql = "SELECT data FROM channel_security_events WHERE channel_id=?".to_string();
        let mut args = vec![Value::from(channel.to_string())];
        if let Some(chat) = chat_id.map(str::trim).filter(|s| !s.is_empty()) {
            sql.push_str(" AND chat_id=?");
            args.push(Value::from(chat.to_string()));
        }
        sql.push_str(" ORDER BY created_at DESC LIMIT ?");
        args.push(Value::from(i64::from(limit.min(1000))));
        many(&self.0, &sql, params_from_iter(args))
    }

    pub fn find_ingress_by_external_id(
        &self,
        channel: ChannelId,
        external_id: &str,
    ) -> Result<Option<IngressEvent>> {
        crate::one(
            &self.0,
            "SELECT data FROM channel_ingress WHERE channel_id=? AND external_id=? LIMIT 1",
            (channel.to_string(), external_id),
        )
    }

    pub fn list_ingress_filtered(
        &self,
        channel: Option<ChannelId>,
        target: Option<GroupId>,
        chat_id: Option<&str>,
        ingress_id: Option<IngressId>,
        limit: u32,
    ) -> Result<Vec<IngressEvent>> {
        let mut sql = "SELECT data FROM channel_ingress WHERE 1=1".to_string();
        let mut args: Vec<Value> = Vec::new();
        if let Some(v) = channel {
            sql.push_str(" AND channel_id=?");
            args.push(Value::from(v.to_string()));
        }
        if let Some(v) = target {
            sql.push_str(" AND EXISTS (SELECT 1 FROM json_each(channel_ingress.data,'$.posted_group_ids') WHERE value=?)");
            args.push(Value::from(v.to_string()));
        }
        if let Some(v) = chat_id.map(str::trim).filter(|s| !s.is_empty()) {
            sql.push_str(" AND json_extract(data,'$.chat_id')=?");
            args.push(Value::from(v.to_string()));
        }
        if let Some(v) = ingress_id {
            sql.push_str(" AND id=?");
            args.push(Value::from(v.to_string()));
        }
        sql.push_str(" ORDER BY created_at DESC LIMIT ?");
        args.push(Value::from(i64::from(limit.min(1000))));
        many(&self.0, &sql, params_from_iter(args))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::OffsetDateTime;
    use workshop_core::{
        Channel, ChannelKind, ChannelMode, ChannelSecurityEventId, ChannelSecurityKind,
        ChannelSecuritySeverity, ChannelStatus, DeliveryPolicy, FooterMode,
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
    fn security_events_persist_and_filter_by_chat() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path().join("state")).unwrap();
        let ch = channel();
        db.save_channel(&ch).unwrap();
        let ev1 = ChannelSecurityEvent {
            id: ChannelSecurityEventId::new(),
            channel_id: ch.id,
            chat_id: Some("oc_a".into()),
            thread_id: Some("om_1".into()),
            direction: "outbound".into(),
            severity: ChannelSecuritySeverity::Critical,
            kind: ChannelSecurityKind::IronCageBlock,
            code: "credential_leak".into(),
            summary: "blocked".into(),
            detail_json: Some(r#"{"code":"credential_leak"}"#.into()),
            risk_flags: vec!["credential_leak".into()],
            source_ref: Some("d1".into()),
            actor_label: None,
            created_at: OffsetDateTime::now_utc(),
        };
        let ev2 = ChannelSecurityEvent {
            id: ChannelSecurityEventId::new(),
            chat_id: Some("oc_b".into()),
            severity: ChannelSecuritySeverity::Warning,
            kind: ChannelSecurityKind::IsolationRejected,
            code: "envoy_unscoped".into(),
            summary: "denied".into(),
            ..ev1.clone()
        };
        db.record_security_event(&ev1).unwrap();
        db.record_security_event(&ev2).unwrap();
        assert_eq!(db.list_security_events(ch.id, None, 20).unwrap().len(), 2);
        let chat_a = db.list_security_events(ch.id, Some("oc_a"), 20).unwrap();
        assert_eq!(chat_a, vec![ev1]);
    }
}
