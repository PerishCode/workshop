use super::normalize_chat_tags;
use crate::{Error, Result, Store};
use rusqlite::{Connection, OptionalExtension, params};
use workshop_core::{
    ChannelChat, ChannelId, ChatKind, ChatProfilePatch, ChatProfileSummary, GroupId, ProfileTrust,
};

pub(crate) const CHAT_SELECT: &str = "SELECT channel_id,chat_id,chat_name,chat_type,peer_open_id,peer_name,fetched_at,negative_until,tags_json,chat_kind,purpose,linked_group_id,trust FROM channel_chats";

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

pub(crate) fn migrate_chat_profile(tx: &Connection) -> rusqlite::Result<()> {
    for (col, def) in [
        ("tags_json", "TEXT NOT NULL DEFAULT '[]'"),
        ("chat_kind", "TEXT"),
        ("purpose", "TEXT"),
        ("linked_group_id", "TEXT"),
        ("trust", "TEXT NOT NULL DEFAULT 'inferred'"),
    ] {
        if !has_column(tx, "channel_chats", col)? {
            tx.execute_batch(&format!(
                "ALTER TABLE channel_chats ADD COLUMN {col} {def};"
            ))?;
        }
    }
    Ok(())
}

pub(crate) fn decode_chat(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChannelChat> {
    let channel_id: ChannelId = row
        .get::<_, String>(0)?
        .parse()
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    let chat_kind = row
        .get::<_, Option<String>>(9)?
        .and_then(|s| ChatKind::parse(&s));
    let linked_group_id = row
        .get::<_, Option<String>>(11)?
        .and_then(|s| s.parse::<GroupId>().ok());
    let trust = row
        .get::<_, String>(12)
        .ok()
        .and_then(|s| ProfileTrust::parse(&s))
        .unwrap_or(ProfileTrust::Inferred);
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
        chat_kind,
        purpose: row.get(10)?,
        linked_group_id,
        trust,
    })
}

fn clean_opt(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

impl Store {
    pub fn set_chat_profile(
        &self,
        channel_id: ChannelId,
        chat_id: &str,
        patch: &ChatProfilePatch,
        default_trust: ProfileTrust,
    ) -> Result<ChatProfileSummary> {
        let chat = chat_id.trim();
        let next_tags = match patch.tags.as_deref() {
            Some(raw) => Some(normalize_chat_tags(raw).map_err(|_| Error::Conflict)?),
            None => None,
        };
        let existing: Option<ChannelChat> = self
            .0
            .query_row(
                &format!("{CHAT_SELECT} WHERE channel_id=? AND chat_id=?"),
                params![channel_id.to_string(), chat],
                decode_chat,
            )
            .optional()?;
        let incoming_trust = patch.trust.unwrap_or(default_trust);
        if let Some(current) = existing.as_ref()
            && current.trust.blocks(incoming_trust)
        {
            return Ok(ChatProfileSummary {
                kind: current.chat_kind,
                purpose: current.purpose.clone(),
                tags: current.tags.clone(),
                linked_group_id: current.linked_group_id,
                trust: current.trust,
            });
        }
        let kind = match patch.kind {
            Some(value) => value,
            None => existing.as_ref().and_then(|c| c.chat_kind),
        };
        let purpose = match &patch.purpose {
            Some(value) => clean_opt(value.clone()),
            None => existing.as_ref().and_then(|c| c.purpose.clone()),
        };
        let tags = match next_tags {
            Some(list) => list,
            None => existing
                .as_ref()
                .map(|c| c.tags.clone())
                .unwrap_or_default(),
        };
        let linked_group_id = match patch.linked_group_id {
            Some(value) => value,
            None => existing.as_ref().and_then(|c| c.linked_group_id),
        };
        let encoded_tags = serde_json::to_string(&tags)?;
        self.0.execute(
            "INSERT INTO channel_chats(channel_id,chat_id,tags_json,chat_kind,purpose,linked_group_id,trust) VALUES(?,?,?,?,?,?,?)
             ON CONFLICT(channel_id,chat_id) DO UPDATE SET
               tags_json=excluded.tags_json,
               chat_kind=excluded.chat_kind,
               purpose=excluded.purpose,
               linked_group_id=excluded.linked_group_id,
               trust=excluded.trust",
            params![
                channel_id.to_string(),
                chat,
                encoded_tags,
                kind.map(ChatKind::as_str),
                purpose,
                linked_group_id.map(|g| g.to_string()),
                incoming_trust.as_str(),
            ],
        )?;
        Ok(ChatProfileSummary {
            kind,
            purpose,
            tags,
            linked_group_id,
            trust: incoming_trust,
        })
    }

    pub fn set_chat_tags_with_trust(
        &self,
        channel_id: ChannelId,
        chat_id: &str,
        tags: &[String],
        trust: ProfileTrust,
    ) -> Result<Vec<String>> {
        let patch = ChatProfilePatch {
            tags: Some(tags.to_vec()),
            trust: Some(trust),
            ..Default::default()
        };
        Ok(self
            .set_chat_profile(channel_id, chat_id, &patch, trust)?
            .tags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};
    use workshop_core::Channel;

    fn mk_channel() -> Channel {
        let ts = OffsetDateTime::now_utc().format(&Rfc3339).unwrap();
        serde_json::from_value(serde_json::json!({
            "id": ChannelId::new(), "name": "profile-alpha", "kind": "feishu",
            "mode": "ingress_and_delivery", "status": "connected",
            "delivery_policy": "secretary_only", "app_id": "app_mock",
            "bot_open_id": "ou_mock_bot", "has_credentials": false,
            "last_event_at": null, "retired_at": null,
            "created_at": ts, "updated_at": ts
        }))
        .unwrap()
    }

    #[test]
    fn verified_lock_blocks_inferred_writes_on_chat_profile() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path().join("state")).unwrap();
        let ch = mk_channel();
        db.save_channel(&ch).unwrap();
        let gid = GroupId::new();
        let patch = ChatProfilePatch {
            kind: Some(Some(ChatKind::Project)),
            purpose: Some(Some("Release sync".into())),
            tags: Some(vec!["mobile".into(), "release".into()]),
            linked_group_id: Some(Some(gid)),
            trust: Some(ProfileTrust::Verified),
        };
        let verified = db
            .set_chat_profile(ch.id, "oc_proj_1", &patch, ProfileTrust::Verified)
            .unwrap();
        assert_eq!(verified.trust, ProfileTrust::Verified);
        assert_eq!(verified.kind, Some(ChatKind::Project));
        assert_eq!(
            verified.format_line().as_deref(),
            Some(format!("project | Release sync | group={gid} | verified").as_str())
        );

        let bad_patch = ChatProfilePatch {
            kind: Some(Some(ChatKind::Alert)),
            purpose: Some(Some("Overwritten".into())),
            tags: Some(vec!["noise".into()]),
            linked_group_id: Some(None),
            trust: Some(ProfileTrust::Inferred),
        };
        let blocked = db
            .set_chat_profile(ch.id, "oc_proj_1", &bad_patch, ProfileTrust::Inferred)
            .unwrap();
        assert_eq!(blocked, verified);

        let tags_blocked = db
            .set_chat_tags_with_trust(
                ch.id,
                "oc_proj_1",
                &["other".into()],
                ProfileTrust::Inferred,
            )
            .unwrap();
        assert_eq!(tags_blocked, vec!["mobile", "release"]);

        let next_patch = ChatProfilePatch {
            kind: Some(Some(ChatKind::Review)),
            purpose: Some(None),
            tags: None,
            linked_group_id: None,
            trust: Some(ProfileTrust::Verified),
        };
        let updated = db
            .set_chat_profile(ch.id, "oc_proj_1", &next_patch, ProfileTrust::Verified)
            .unwrap();
        assert_eq!(updated.kind, Some(ChatKind::Review));
        assert_eq!(updated.purpose, None);
        assert_eq!(updated.tags, vec!["mobile", "release"]);
        assert_eq!(updated.linked_group_id, Some(gid));
        assert_eq!(updated.trust, ProfileTrust::Verified);
    }
}
