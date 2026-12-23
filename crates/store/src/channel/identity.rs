use crate::{Result, Store};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, HashSet};
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::{ChannelChat, ChannelId, ChannelIdentity};

pub const POSITIVE_TTL: Duration = Duration::hours(24);
pub const NEGATIVE_TTL: Duration = Duration::minutes(20);

const LIVE_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS channel_live_status (ingress_id TEXT PRIMARY KEY, channel_id TEXT NOT NULL, group_id TEXT, chat_id TEXT NOT NULL, message_id TEXT NOT NULL, stages_json TEXT NOT NULL, closed INTEGER NOT NULL DEFAULT 0, updated_at TEXT NOT NULL)";

const CACHE_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS channel_identities (channel_id TEXT NOT NULL, open_id TEXT NOT NULL, display_name TEXT, fetched_at TEXT, negative_until TEXT, PRIMARY KEY (channel_id, open_id), FOREIGN KEY (channel_id) REFERENCES channels(id) ON DELETE CASCADE);
CREATE TABLE IF NOT EXISTS channel_chats (channel_id TEXT NOT NULL, chat_id TEXT NOT NULL, chat_name TEXT, chat_type TEXT, peer_open_id TEXT, peer_name TEXT, fetched_at TEXT, negative_until TEXT, PRIMARY KEY (channel_id, chat_id), FOREIGN KEY (channel_id) REFERENCES channels(id) ON DELETE CASCADE);";

const BACKFILL_SQL: &str = "UPDATE channel_deliveries
SET delivery_kind = 'ephemeral_status',
    data = json_set(data, '$.delivery_kind', 'ephemeral_status')
WHERE delivery_kind != 'ephemeral_status'
  AND (
    idempotency_key LIKE 'live:%'
    OR json_extract(data, '$.delivery_kind') = 'ephemeral_status'
    OR (
      json_extract(data, '$.data.kind') IN ('send_message', 'reply_message', 'patch_card')
      AND (
        (
          json_extract(data, '$.data.raw_payload_json') LIKE '%**Current stage**%'
          AND json_extract(data, '$.data.raw_payload_json') LIKE '%\"Live status\"%'
        )
        OR (
          json_extract(data, '$.data.raw_payload_json') LIKE '%**当前进度**%'
          AND json_extract(data, '$.data.raw_payload_json') LIKE '%\"处理进度\"%'
        )
      )
    )
    OR (
      json_extract(data, '$.data.kind') IN ('send_message', 'reply_message', 'patch_card')
      AND EXISTS (
        SELECT 1 FROM channel_live_status ls
        WHERE ls.channel_id = channel_deliveries.channel_id
          AND (
            ls.message_id = json_extract(channel_deliveries.data, '$.data.external_message_id')
            OR ls.message_id = json_extract(channel_deliveries.data, '$.data.reply_to')
          )
      )
      AND (
        json_extract(data, '$.data.rendered_text') LIKE '%Received · Routing%'
        OR json_extract(data, '$.data.rendered_text') LIKE '%已收到，正在读取上下文%'
        OR json_extract(data, '$.data.raw_payload_json') LIKE '%**Current stage**%'
        OR json_extract(data, '$.data.raw_payload_json') LIKE '%**当前进度**%'
      )
    )
  )
  AND NOT (
    idempotency_key LIKE 'draft:%'
    AND COALESCE(json_extract(data, '$.data.raw_payload_json'), '') NOT LIKE '%**Current stage**%'
    AND COALESCE(json_extract(data, '$.data.raw_payload_json'), '') NOT LIKE '%**当前进度**%'
  );";

fn has_column(tx: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    let mut stmt = tx.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        if row.get::<_, String>(1)? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn ensure_chat_tags(tx: &Connection) -> rusqlite::Result<()> {
    if has_column(tx, "channel_chats", "tags_json")? {
        return Ok(());
    }
    tx.execute_batch("ALTER TABLE channel_chats ADD COLUMN tags_json TEXT NOT NULL DEFAULT '[]';")
}

pub fn migrate(tx: &Connection) -> rusqlite::Result<()> {
    tx.execute_batch(LIVE_SCHEMA)?;
    if !has_column(tx, "channel_deliveries", "delivery_kind")? {
        tx.execute_batch(
            "ALTER TABLE channel_deliveries ADD COLUMN delivery_kind TEXT NOT NULL DEFAULT 'message';",
        )?;
    }
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_channel_deliveries_channel_kind ON channel_deliveries(channel_id, delivery_kind);",
    )?;
    tx.execute_batch(CACHE_SCHEMA)?;
    tx.execute_batch(BACKFILL_SQL)?;
    Ok(())
}

pub fn is_fresh(
    fetched_at: Option<&str>,
    negative_until: Option<&str>,
    now: OffsetDateTime,
) -> bool {
    if let Some(until) = negative_until
        && let Ok(ts) = OffsetDateTime::parse(until, &Rfc3339)
        && ts > now
    {
        return true;
    }
    if let Some(at) = fetched_at
        && let Ok(ts) = OffsetDateTime::parse(at, &Rfc3339)
        && now - ts < POSITIVE_TTL
    {
        return true;
    }
    false
}

pub fn has_positive_fresh(fetched_at: Option<&str>, now: OffsetDateTime) -> bool {
    fetched_at
        .and_then(|at| OffsetDateTime::parse(at, &Rfc3339).ok())
        .is_some_and(|ts| now - ts < POSITIVE_TTL)
}

fn decode_identity(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChannelIdentity> {
    let channel_id: ChannelId = row
        .get::<_, String>(0)?
        .parse()
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    Ok(ChannelIdentity {
        channel_id,
        open_id: row.get(1)?,
        display_name: row.get(2)?,
        fetched_at: row.get(3)?,
        negative_until: row.get(4)?,
    })
}

fn decode_chat(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChannelChat> {
    let channel_id: ChannelId = row
        .get::<_, String>(0)?
        .parse()
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    Ok(ChannelChat {
        channel_id,
        chat_id: row.get(1)?,
        chat_name: row.get(2)?,
        chat_type: row.get(3)?,
        peer_open_id: row.get(4)?,
        peer_name: row.get(5)?,
        fetched_at: row.get(6)?,
        negative_until: row.get(7)?,
        tags: serde_json::from_str(&row.get::<_, String>(8)?).unwrap_or_default(),
    })
}

impl Store {
    pub fn get_channel_identity(
        &self,
        channel_id: ChannelId,
        open_id: &str,
    ) -> Result<Option<ChannelIdentity>> {
        self.0
            .query_row(
                "SELECT channel_id,open_id,display_name,fetched_at,negative_until FROM channel_identities WHERE channel_id=? AND open_id=?",
                params![channel_id.to_string(), open_id],
                decode_identity,
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn list_channel_identities(&self, channel_id: ChannelId) -> Result<Vec<ChannelIdentity>> {
        let mut stmt = self.0.prepare(
            "SELECT channel_id,open_id,display_name,fetched_at,negative_until FROM channel_identities WHERE channel_id=?",
        )?;
        let rows = stmt.query_map([channel_id.to_string()], decode_identity)?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    pub fn upsert_channel_identity(&self, value: &ChannelIdentity) -> Result<()> {
        self.0.execute(
            "INSERT INTO channel_identities(channel_id,open_id,display_name,fetched_at,negative_until) VALUES(?,?,?,?,?)
             ON CONFLICT(channel_id,open_id) DO UPDATE SET
               display_name=COALESCE(excluded.display_name, channel_identities.display_name),
               fetched_at=COALESCE(excluded.fetched_at, channel_identities.fetched_at),
               negative_until=excluded.negative_until",
            params![
                value.channel_id.to_string(),
                value.open_id,
                value.display_name,
                value.fetched_at,
                value.negative_until,
            ],
        )?;
        Ok(())
    }

    pub fn get_channel_chat(
        &self,
        channel_id: ChannelId,
        chat_id: &str,
    ) -> Result<Option<ChannelChat>> {
        self.0
            .query_row(
                "SELECT channel_id,chat_id,chat_name,chat_type,peer_open_id,peer_name,fetched_at,negative_until,tags_json FROM channel_chats WHERE channel_id=? AND chat_id=?",
                params![channel_id.to_string(), chat_id],
                decode_chat,
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn list_channel_chats(&self, channel_id: ChannelId) -> Result<Vec<ChannelChat>> {
        let mut stmt = self.0.prepare(
            "SELECT channel_id,chat_id,chat_name,chat_type,peer_open_id,peer_name,fetched_at,negative_until,tags_json FROM channel_chats WHERE channel_id=?",
        )?;
        let rows = stmt.query_map([channel_id.to_string()], decode_chat)?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    pub fn upsert_channel_chat(&self, value: &ChannelChat) -> Result<()> {
        self.0.execute(
            "INSERT INTO channel_chats(channel_id,chat_id,chat_name,chat_type,peer_open_id,peer_name,fetched_at,negative_until) VALUES(?,?,?,?,?,?,?,?)
             ON CONFLICT(channel_id,chat_id) DO UPDATE SET
               chat_name=COALESCE(excluded.chat_name, channel_chats.chat_name),
               chat_type=COALESCE(excluded.chat_type, channel_chats.chat_type),
               peer_open_id=COALESCE(excluded.peer_open_id, channel_chats.peer_open_id),
               peer_name=COALESCE(excluded.peer_name, channel_chats.peer_name),
               fetched_at=COALESCE(excluded.fetched_at, channel_chats.fetched_at),
               negative_until=excluded.negative_until",
            params![
                value.channel_id.to_string(),
                value.chat_id,
                value.chat_name,
                value.chat_type,
                value.peer_open_id,
                value.peer_name,
                value.fetched_at,
                value.negative_until,
            ],
        )?;
        Ok(())
    }

    pub fn backfill_ingress_sender_names(
        &self,
        channel_id: ChannelId,
        open_id: &str,
        display_name: &str,
    ) -> Result<usize> {
        let updated = self.0.execute(
            "UPDATE channel_ingress
             SET data = json_set(data, '$.sender_name', ?)
             WHERE channel_id = ?
               AND json_extract(data, '$.sender_id') = ?
               AND (json_extract(data, '$.sender_name') IS NULL OR json_extract(data, '$.sender_name') = '')",
            params![display_name, channel_id.to_string(), open_id],
        )?;
        Ok(updated)
    }

    pub fn pending_identity_backfill(
        &self,
        channel_id: ChannelId,
        now: OffsetDateTime,
    ) -> Result<Vec<(String, Vec<String>)>> {
        let chats: BTreeMap<String, ChannelChat> = self
            .list_channel_chats(channel_id)?
            .into_iter()
            .map(|c| (c.chat_id.clone(), c))
            .collect();
        let identities: BTreeMap<String, ChannelIdentity> = self
            .list_channel_identities(channel_id)?
            .into_iter()
            .map(|i| (i.open_id.clone(), i))
            .collect();
        let mut stmt = self.0.prepare(
            "SELECT DISTINCT
               json_extract(data, '$.chat_id'),
               json_extract(data, '$.sender_id'),
               COALESCE(json_extract(data, '$.sender_name'), '')
             FROM channel_ingress
             WHERE channel_id = ?
               AND json_extract(data, '$.chat_id') IS NOT NULL
               AND json_extract(data, '$.chat_id') != ''",
        )?;
        let rows = stmt.query_map([channel_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut pending: BTreeMap<String, HashSet<String>> = BTreeMap::new();
        for item in rows {
            let (chat_id, sender_id, sender_name) = item?;
            let chat_fresh = chats.get(&chat_id).is_some_and(|c| {
                is_fresh(c.fetched_at.as_deref(), c.negative_until.as_deref(), now)
            });
            let sender_missing = sender_name.trim().is_empty() && !sender_id.trim().is_empty();
            let id_fresh = identities.get(&sender_id).is_some_and(|i| {
                is_fresh(i.fetched_at.as_deref(), i.negative_until.as_deref(), now)
            });
            let need_sender = sender_missing && !id_fresh;
            if !chat_fresh {
                pending.entry(chat_id.clone()).or_default();
            }
            if need_sender {
                pending.entry(chat_id).or_default().insert(sender_id);
            }
        }
        Ok(pending
            .into_iter()
            .map(|(chat, ids)| (chat, ids.into_iter().collect()))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use workshop_core::*;

    fn mk_channel() -> Channel {
        let ts = OffsetDateTime::now_utc().format(&Rfc3339).unwrap();
        serde_json::from_value(serde_json::json!({
            "id": ChannelId::new(), "name": "alpha", "kind": "feishu",
            "mode": "ingress_and_delivery", "status": "connected",
            "delivery_policy": "secretary_only", "app_id": "app_mock",
            "bot_open_id": "ou_mock_bot", "has_credentials": false,
            "last_event_at": null, "retired_at": null,
            "created_at": ts, "updated_at": ts
        }))
        .unwrap()
    }

    fn mk_ingress(
        cid: ChannelId,
        ext: &str,
        chat: &str,
        sender: &str,
        name: Option<&str>,
    ) -> IngressEvent {
        let ts = OffsetDateTime::now_utc().format(&Rfc3339).unwrap();
        serde_json::from_value(serde_json::json!({
            "id": IngressId::new(), "channel_id": cid, "external_id": ext,
            "chat_id": chat, "chat_type": "group", "root_id": null, "parent_id": null,
            "anchor_key": format!("thread:{chat}/{ext}"), "sender_id": sender,
            "sender_name": name, "sender_type": "user", "mentions": [],
            "mentioned_bot": true, "direct_bot_reply": false, "matched_route_ids": [], "posted_group_ids": [],
            "text": "hello team", "raw_event_type": "im.message.receive_v1",
            "msg_type": "text", "status": "recorded", "created_at": ts
        }))
        .unwrap()
    }

    #[test]
    fn v22_to_v23_backfills_ephemeral_and_preserves_messages() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state");
        let db = Store::open(&path).unwrap();
        let ch = mk_channel();
        db.save_channel(&ch).unwrap();
        let ev = mk_ingress(ch.id, "om_mock_in", "oc_mock_1", "ou_mock_1", None);
        db.record_ingress(&ev).unwrap();
        let now = OffsetDateTime::now_utc();
        let ts = now.format(&Rfc3339).unwrap();
        let mk_dlv = |key: &str, data: serde_json::Value| {
            serde_json::json!({
                "id": DeliveryId::new(), "channel_id": ch.id, "idempotency_key": key,
                "status": "applied", "created_at": ts, "updated_at": ts, "data": data
            })
        };
        let d_live = mk_dlv(
            "live:1:open",
            serde_json::json!({"kind": "reply_message", "chat_id": "oc_mock_1", "external_message_id": "om_live_1", "rendered_text": "Live status"}),
        );
        let d_legacy_card = mk_dlv(
            "legacy-proc-1",
            serde_json::json!({"kind": "patch_card", "chat_id": "oc_mock_1", "reply_to": "om_live_1", "raw_payload_json": "{\"header\":{\"title\":{\"content\":\"Live status\"}},\"body\":{\"elements\":[{\"content\":\"**Current stage**\\nReviewing\"}]}}"}),
        );
        let d_final = mk_dlv(
            "final-reply-1",
            serde_json::json!({"kind": "patch_card", "chat_id": "oc_mock_1", "reply_to": "om_live_1", "external_message_id": "om_live_1", "rendered_text": "Final answer"}),
        );
        drop(db);
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "DROP TABLE IF EXISTS channel_identities;
             DROP TABLE IF EXISTS channel_chats;
             DROP INDEX IF EXISTS idx_channel_deliveries_channel_kind;
             CREATE TABLE dlv_v22(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,channel_id TEXT AS (json_extract(data,'$.channel_id')) STORED NOT NULL,idempotency_key TEXT AS (json_extract(data,'$.idempotency_key')) STORED NOT NULL,status TEXT AS (json_extract(data,'$.status')) STORED NOT NULL,UNIQUE(channel_id,idempotency_key),FOREIGN KEY(channel_id) REFERENCES channels(id) ON DELETE CASCADE);
             DROP TABLE channel_deliveries;
             ALTER TABLE dlv_v22 RENAME TO channel_deliveries;
             PRAGMA user_version=22;",
        ).unwrap();
        for row in [&d_live, &d_legacy_card, &d_final] {
            raw.execute(
                "INSERT INTO channel_deliveries(data) VALUES (?)",
                [row.to_string()],
            )
            .unwrap();
        }
        drop(raw);
        let db = Store::open(&path).unwrap();
        let default_rows = db.list_channel_deliveries(Some(ch.id)).unwrap();
        assert_eq!(default_rows.len(), 1);
        assert_eq!(default_rows[0].idempotency_key, "final-reply-1");
        assert_eq!(default_rows[0].delivery_kind, DeliveryKind::Message);
        let all_rows = db
            .list_channel_deliveries_including_ephemeral(Some(ch.id))
            .unwrap();
        assert_eq!(all_rows.len(), 3);
        let ephem = |r: &ChannelDelivery| r.delivery_kind == DeliveryKind::EphemeralStatus;
        assert_eq!(all_rows.iter().filter(|r| ephem(r)).count(), 2);
        let page = db.list_channel_threads(ch.id, None, 20, None).unwrap();
        assert_eq!(
            (
                page.threads[0].outbound_count,
                page.threads[0].message_count
            ),
            (1, 2)
        );
        let tl_def = db
            .get_channel_thread_timeline(ch.id, "oc_mock_1", None, 50, None, false, false)
            .unwrap();
        let tl_all = db
            .get_channel_thread_timeline(ch.id, "oc_mock_1", None, 50, None, false, true)
            .unwrap();
        let out = |items: &[ThreadItem]| {
            items
                .iter()
                .filter(|i| matches!(i, ThreadItem::Outbound { .. }))
                .count()
        };
        assert_eq!((out(&tl_def.items), out(&tl_all.items)), (1, 3));
        let ver: i64 = Connection::open(&path)
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, 23);
    }

    #[test]
    fn identity_chat_cache_and_negative_ttl_work() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path().join("state")).unwrap();
        let ch = mk_channel();
        db.save_channel(&ch).unwrap();
        let ev = mk_ingress(ch.id, "om_mock_2", "oc_mock_g", "ou_mock_1", None);
        db.record_ingress(&ev).unwrap();
        let now = OffsetDateTime::now_utc();
        let pending = db.pending_identity_backfill(ch.id, now).unwrap();
        assert_eq!(
            pending,
            vec![("oc_mock_g".to_string(), vec!["ou_mock_1".to_string()])]
        );
        let neg_ts = (now + NEGATIVE_TTL).format(&Rfc3339).unwrap();
        let now_ts = now.format(&Rfc3339).unwrap();
        let neg: ChannelIdentity = serde_json::from_value(serde_json::json!({
            "channel_id": ch.id, "open_id": "ou_mock_1", "negative_until": neg_ts
        }))
        .unwrap();
        db.upsert_channel_identity(&neg).unwrap();
        assert!(is_fresh(None, neg.negative_until.as_deref(), now));
        assert!(!has_positive_fresh(None, now));
        let chat: ChannelChat = serde_json::from_value(serde_json::json!({
            "channel_id": ch.id, "chat_id": "oc_mock_g", "chat_name": "Project Alpha",
            "chat_type": "group", "fetched_at": now_ts
        }))
        .unwrap();
        db.upsert_channel_chat(&chat).unwrap();
        assert!(db.pending_identity_backfill(ch.id, now).unwrap().is_empty());
        let pos: ChannelIdentity = serde_json::from_value(serde_json::json!({
            "channel_id": ch.id, "open_id": "ou_mock_1", "display_name": "Alice Chen", "fetched_at": now_ts
        })).unwrap();
        db.upsert_channel_identity(&pos).unwrap();
        let count = db
            .backfill_ingress_sender_names(ch.id, "ou_mock_1", "Alice Chen")
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(
            db.get_ingress(ev.id)
                .unwrap()
                .unwrap()
                .sender_name
                .as_deref(),
            Some("Alice Chen")
        );
        let t = &db
            .list_channel_threads(ch.id, None, 10, None)
            .unwrap()
            .threads[0];
        assert_eq!(
            (
                t.chat_type.as_deref(),
                t.chat_name.as_deref(),
                t.display_name.as_deref()
            ),
            (Some("group"), Some("Project Alpha"), Some("Project Alpha"))
        );
    }
}
