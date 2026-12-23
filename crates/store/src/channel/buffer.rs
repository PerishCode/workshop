use crate::{Result, Store};
use rusqlite::{OptionalExtension, params};
use workshop_core::{ChannelId, IngressEvent};

fn init(db: &Store) -> Result<()> {
    db.0.execute_batch("CREATE TABLE IF NOT EXISTS channel_ring_buffer (channel_id TEXT NOT NULL, chat_id TEXT NOT NULL, root_id TEXT, external_id TEXT NOT NULL, sender_name TEXT NOT NULL, text TEXT NOT NULL, ts TEXT NOT NULL, UNIQUE(channel_id, external_id)); CREATE INDEX IF NOT EXISTS idx_channel_ring_buffer_chat ON channel_ring_buffer(channel_id, chat_id, ts); CREATE TABLE IF NOT EXISTS channel_ack_reactions (channel_id TEXT NOT NULL, message_id TEXT NOT NULL, reaction_id TEXT NOT NULL, chat_id TEXT NOT NULL, ingress_id TEXT NOT NULL, withdrawn INTEGER NOT NULL DEFAULT 0, UNIQUE(channel_id, message_id, reaction_id));")?;
    Ok(())
}

impl Store {
    pub fn save_ack_reaction(
        &self,
        channel: ChannelId,
        message: &str,
        reaction: &str,
        chat: &str,
        ingress: &str,
    ) -> Result<()> {
        init(self)?;
        self.0.execute("INSERT OR REPLACE INTO channel_ack_reactions(channel_id,message_id,reaction_id,chat_id,ingress_id,withdrawn) VALUES (?,?,?,?,?,0)", params![channel.to_string(), message, reaction, chat, ingress])?;
        Ok(())
    }
    pub fn withdraw_ack_reaction(&self, channel: ChannelId, message: &str) -> Result<()> {
        init(self)?;
        self.0.execute("UPDATE channel_ack_reactions SET withdrawn=1 WHERE channel_id=? AND message_id=? AND withdrawn=0", params![channel.to_string(), message])?;
        Ok(())
    }
    pub fn unwithdrawn_ack(&self, channel: ChannelId, message: &str) -> Result<Option<String>> {
        init(self)?;
        self.0.query_row("SELECT reaction_id FROM channel_ack_reactions WHERE channel_id=? AND message_id=? AND withdrawn=0 ORDER BY rowid DESC LIMIT 1", params![channel.to_string(), message], |row| row.get(0)).optional().map_err(Into::into)
    }
    pub fn unwithdrawn_acks_by_chat(
        &self,
        channel: ChannelId,
        chat: &str,
    ) -> Result<Vec<(String, String)>> {
        init(self)?;
        let mut stmt = self.0.prepare("SELECT message_id,reaction_id FROM channel_ack_reactions WHERE channel_id=? AND chat_id=? AND withdrawn=0 ORDER BY rowid DESC")?;
        Ok(stmt
            .query_map(params![channel.to_string(), chat], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn withdraw_ack_by_id(&self, channel: ChannelId, reaction: &str) -> Result<()> {
        init(self)?;
        self.0.execute(
            "UPDATE channel_ack_reactions SET withdrawn=1 WHERE channel_id=? AND reaction_id=?",
            params![channel.to_string(), reaction],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::OffsetDateTime;
    use workshop_core::{
        Channel, ChannelDelivery, ChannelKind, ChannelMode, ChannelStatus, DeliveryId,
        DeliveryKind, DeliveryPolicy, DeliveryStatus, IngressId, IngressStatus,
    };
    fn store() -> Store {
        Store::open(tempfile::tempdir().unwrap().path().join("db")).unwrap()
    }
    fn event(i: usize) -> IngressEvent {
        IngressEvent {
            id: IngressId::new(),
            channel_id: ChannelId::new(),
            external_id: format!("e{i}"),
            chat_id: "chat".into(),
            chat_type: "group".into(),
            parent_id: None,
            root_id: None,
            anchor_key: "a".into(),
            sender_id: "s".into(),
            sender_name: Some("Sender".into()),
            sender_type: "user".into(),
            mentions: Vec::new(),
            direct_bot_reply: false,
            mentioned_bot: false,
            text: format!("text{i}"),
            raw_event_type: "message".into(),
            msg_type: None,
            raw_payload_json: None,
            risk_flags: Vec::new(),
            matched_route_ids: Vec::new(),
            posted_group_ids: Vec::new(),
            status: IngressStatus::Recorded,
            disposition_reason: None,
            matched_rule_id: None,
            ack_reaction_id: None,
            live_message_id: None,
            live_stages: Vec::new(),
            created_at: OffsetDateTime::now_utc(),
        }
    }
    #[test]
    fn buffer_ring_cap_and_order() {
        let db = store();
        let channel = ChannelId::new();
        for i in 0..205 {
            let mut item = event(i);
            item.channel_id = channel;
            db.append_buffer(&item).unwrap();
        }
        let rows = db.recent_buffer(channel, "chat", None, 300).unwrap();
        assert_eq!(rows.len(), 200);
        assert_eq!(rows.first().unwrap().0, "e5");
        assert_eq!(rows.last().unwrap().0, "e204");
    }
    #[test]
    fn buffer_ack_reaction_lifecycle() {
        let db = store();
        let channel = ChannelId::new();
        db.save_ack_reaction(channel, "m", "r", "chat", "i")
            .unwrap();
        assert_eq!(
            db.unwithdrawn_ack(channel, "m").unwrap().as_deref(),
            Some("r")
        );
        assert_eq!(
            db.unwithdrawn_acks_by_chat(channel, "chat").unwrap().len(),
            1
        );
        db.withdraw_ack_reaction(channel, "m").unwrap();
        assert!(db.unwithdrawn_ack(channel, "m").unwrap().is_none());
    }
    #[test]
    fn outbound_message_lookup_uses_delivery_payload() {
        let db = store();
        let channel = ChannelId::new();
        let now = OffsetDateTime::now_utc();
        db.save_channel(&Channel {
            id: channel,
            name: "channel".into(),
            kind: ChannelKind::Feishu,
            mode: ChannelMode::IngressAndDelivery,
            status: ChannelStatus::Connected,
            delivery_policy: DeliveryPolicy::SecretaryOnly,
            preserve_periods: false,
            footer_mode: Default::default(),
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
        })
        .unwrap();
        let delivery = ChannelDelivery {
            id: DeliveryId::new(),
            channel_id: channel,
            idempotency_key: "key".into(),
            status: DeliveryStatus::Applied,
            delivery_kind: DeliveryKind::Message,
            data: serde_json::json!({"external_message_id": "om_bot"}),
            created_at: now,
            updated_at: now,
        };
        db.create_channel_delivery(&delivery).unwrap();
        assert!(db.has_outbound_message(channel, "om_bot").unwrap());
        assert!(!db.has_outbound_message(channel, "om_other").unwrap());
    }
}

impl Store {
    pub fn append_buffer(&self, event: &IngressEvent) -> Result<()> {
        init(self)?;
        let ts = event
            .created_at
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default();
        self.0.execute("INSERT OR IGNORE INTO channel_ring_buffer(channel_id,chat_id,root_id,external_id,sender_name,text,ts) VALUES (?,?,?,?,?,?,?)", params![event.channel_id.to_string(), event.chat_id, event.root_id, event.external_id, event.sender_name.as_deref().unwrap_or(&event.sender_id), event.text, ts])?;
        self.0.execute("DELETE FROM channel_ring_buffer WHERE rowid IN (SELECT rowid FROM channel_ring_buffer WHERE channel_id=? AND chat_id=? ORDER BY ts DESC LIMIT -1 OFFSET 200)", params![event.channel_id.to_string(), event.chat_id])?;
        Ok(())
    }
    pub fn recent_buffer(
        &self,
        channel: ChannelId,
        chat: &str,
        root: Option<&str>,
        limit: usize,
    ) -> Result<Vec<(String, String, String)>> {
        init(self)?;
        let rows = if let Some(root) = root {
            let mut stmt = self.0.prepare("SELECT external_id,sender_name,text FROM channel_ring_buffer WHERE channel_id=? AND chat_id=? AND root_id=? ORDER BY ts DESC LIMIT ?")?;
            stmt.query_map(
                params![channel.to_string(), chat, root, limit.min(200)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            let mut stmt = self.0.prepare("SELECT external_id,sender_name,text FROM channel_ring_buffer WHERE channel_id=? AND chat_id=? ORDER BY ts DESC LIMIT ?")?;
            stmt.query_map(params![channel.to_string(), chat, limit.min(200)], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut rows = rows;
        rows.reverse();
        Ok(rows)
    }
}
