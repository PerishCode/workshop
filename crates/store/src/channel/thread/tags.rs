use crate::{Result, Store};
use rusqlite::params;
use std::collections::HashSet;
use workshop_core::{ChannelId, ThreadSummary};

pub const MAX_CHAT_TAGS: usize = 16;
pub const MAX_CHAT_TAG_CHARS: usize = 32;

pub fn normalize_chat_tags(tags: &[String]) -> std::result::Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in tags {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().count() > MAX_CHAT_TAG_CHARS {
            return Err(format!(
                "tag exceeds maximum length of {MAX_CHAT_TAG_CHARS} characters"
            ));
        }
        let key = trimmed.to_lowercase();
        if seen.insert(key) {
            if out.len() >= MAX_CHAT_TAGS {
                return Err(format!("maximum of {MAX_CHAT_TAGS} tags allowed"));
            }
            out.push(trimmed.to_string());
        }
    }
    Ok(out)
}

pub(super) fn matches_thread_filter(
    row: &ThreadSummary,
    q: Option<&str>,
    tag: Option<&str>,
) -> bool {
    if let Some(needle) = tag.map(str::trim).filter(|s| !s.is_empty()) {
        let needle = needle.to_lowercase();
        let in_tags = row.tags.iter().any(|t| t.to_lowercase() == needle);
        let in_domains = row
            .peer_profile
            .as_ref()
            .is_some_and(|p| p.domains.iter().any(|d| d.to_lowercase() == needle));
        if !in_tags && !in_domains {
            return false;
        }
    }
    if let Some(needle) = q.map(str::trim).filter(|s| !s.is_empty()) {
        let needle = needle.to_lowercase();
        let contains = |value: &str| value.to_lowercase().contains(&needle);
        let hit = contains(&row.chat_id)
            || row.chat_name.as_deref().is_some_and(contains)
            || row.peer_name.as_deref().is_some_and(contains)
            || row.tags.iter().any(|t| contains(t))
            || row.peer_profile.as_ref().is_some_and(|p| {
                contains(&p.name) || contains(&p.handle) || p.domains.iter().any(|d| contains(d))
            });
        if !hit {
            return false;
        }
    }
    true
}

impl Store {
    pub fn set_chat_tags(
        &self,
        channel_id: ChannelId,
        chat_id: &str,
        tags: &[String],
    ) -> Result<Vec<String>> {
        let chat = chat_id.trim();
        let normalized = normalize_chat_tags(tags).map_err(|_| crate::Error::Conflict)?;
        let encoded = serde_json::to_string(&normalized)?;
        self.0.execute(
            "INSERT INTO channel_chats(channel_id,chat_id,tags_json) VALUES(?,?,?)
             ON CONFLICT(channel_id,chat_id) DO UPDATE SET tags_json=excluded.tags_json",
            params![channel_id.to_string(), chat, encoded],
        )?;
        Ok(normalized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::identity::ensure_chat_tags;
    use rusqlite::Connection;
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};
    use workshop_core::{Channel, ChannelChat};

    fn mk_channel() -> Channel {
        let ts = OffsetDateTime::now_utc().format(&Rfc3339).unwrap();
        serde_json::from_value(serde_json::json!({
            "id": ChannelId::new(), "name": "tags-alpha", "kind": "feishu",
            "mode": "ingress_and_delivery", "status": "connected",
            "delivery_policy": "secretary_only", "app_id": "app_mock",
            "bot_open_id": "ou_mock_bot", "has_credentials": false,
            "last_event_at": null, "retired_at": null,
            "created_at": ts, "updated_at": ts
        }))
        .unwrap()
    }

    #[test]
    fn set_chat_tags_upserts_preserves_metadata_and_normalizes() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path().join("state")).unwrap();
        let ch = mk_channel();
        db.save_channel(&ch).unwrap();

        let raw = [
            "  Release ".into(),
            "".into(),
            "release".into(),
            "ONCALL".into(),
        ];
        let saved = db.set_chat_tags(ch.id, "oc_uncached", &raw).unwrap();
        assert_eq!(saved, vec!["Release", "ONCALL"]);
        let row = db.get_channel_chat(ch.id, "oc_uncached").unwrap().unwrap();
        assert_eq!(row.tags, vec!["Release", "ONCALL"]);

        let chat = ChannelChat {
            channel_id: ch.id,
            chat_id: "oc_existing".into(),
            chat_name: Some("Release Room".into()),
            chat_type: Some("group".into()),
            peer_open_id: None,
            peer_name: Some("Alex".into()),
            fetched_at: None,
            negative_until: None,
            tags: Vec::new(),
        };
        db.upsert_channel_chat(&chat).unwrap();
        let updated = db
            .set_chat_tags(ch.id, "oc_existing", &["oncall".into(), "qa".into()])
            .unwrap();
        assert_eq!(updated, vec!["oncall", "qa"]);
        let after = db.get_channel_chat(ch.id, "oc_existing").unwrap().unwrap();
        assert_eq!(after.chat_name.as_deref(), Some("Release Room"));
        assert_eq!(after.peer_name.as_deref(), Some("Alex"));
        assert_eq!(after.tags, vec!["oncall", "qa"]);

        let too_many: Vec<String> = (0..17).map(|i| format!("t{i}")).collect();
        assert!(normalize_chat_tags(&too_many).is_err());
        assert!(normalize_chat_tags(&["x".repeat(33)]).is_err());
    }

    #[test]
    fn ensure_chat_tags_is_idempotent_on_existing_v23_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy_v23.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "CREATE TABLE channels(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,name TEXT AS (json_extract(data,'$.name')) STORED NOT NULL,retired_at TEXT AS (json_extract(data,'$.retired_at')) STORED);
             CREATE TABLE channel_chats(channel_id TEXT NOT NULL,chat_id TEXT NOT NULL,chat_name TEXT,chat_type TEXT,peer_open_id TEXT,peer_name TEXT,fetched_at TEXT,negative_until TEXT,PRIMARY KEY(channel_id,chat_id));
             PRAGMA user_version=23;",
        )
        .unwrap();
        ensure_chat_tags(&raw).unwrap();
        ensure_chat_tags(&raw).unwrap();
        let has_col: bool = raw
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('channel_chats') WHERE name='tags_json')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(has_col);
    }
}
