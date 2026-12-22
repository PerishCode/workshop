use crate::store::*;
use rusqlite::{OptionalExtension, params};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::*;

fn name<T: serde::Serialize>(value: T) -> Result<String> {
    Ok(serde_json::to_value(value)?
        .as_str()
        .unwrap_or_default()
        .to_string())
}

fn stamp(at: OffsetDateTime) -> String {
    at.to_offset(time::UtcOffset::UTC)
        .format(&Rfc3339)
        .unwrap_or_default()
}

impl Store {
    pub fn overwrite_task(&self, item: &Task) -> Result<()> {
        changed(self.0.execute(
            "UPDATE tasks SET data=?1 WHERE id=?2 AND group_id=?3",
            params![json(item)?, item.id.to_string(), item.group_id.to_string()],
        )?)
    }

    pub fn create_interaction(&self, item: &Interaction) -> Result<()> {
        changed(
            self.0
                .execute("INSERT INTO interactions(data) VALUES (?)", [json(item)?])?,
        )
    }

    pub fn get_interaction(&self, id: InteractionId) -> Result<Option<Interaction>> {
        one(
            &self.0,
            "SELECT data FROM interactions WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn update_interaction(&self, item: &Interaction) -> Result<()> {
        changed(self.0.execute(
            "UPDATE interactions SET data=? WHERE id=?",
            params![json(item)?, item.id.to_string()],
        )?)
    }

    pub fn list_interactions(
        &self,
        status: Option<InteractionStatus>,
        target: Option<InteractionTarget>,
        group_id: Option<GroupId>,
        limit: usize,
    ) -> Result<Vec<Interaction>> {
        let cap = limit.clamp(1, 500) as i64;
        let mut sql = String::from("SELECT data FROM interactions WHERE 1=1");
        let mut values: Vec<String> = Vec::new();
        if let Some(value) = status {
            sql.push_str(" AND status=?");
            values.push(name(value)?);
        }
        match target {
            Some(InteractionTarget::Operator) => {
                sql.push_str(" AND target IN ('hanyuanxi#human','operator','hanyuanxi','human')");
            }
            Some(other) => {
                sql.push_str(" AND target=?");
                values.push(name(other)?);
            }
            None => {}
        }
        if let Some(value) = group_id {
            sql.push_str(" AND (source_group_id=? OR json_extract(data,'$.holder_group_id')=?)");
            values.push(value.to_string());
            values.push(value.to_string());
        }
        sql.push_str(" ORDER BY rowid DESC LIMIT ?");
        values.push(cap.to_string());
        many(&self.0, &sql, rusqlite::params_from_iter(values))
    }

    pub fn put_interaction_secret(
        &self,
        id: InteractionId,
        ciphertext: &str,
        nonce: &str,
        expires_at: OffsetDateTime,
    ) -> Result<()> {
        changed(self.0.execute(
            "INSERT OR REPLACE INTO interaction_secrets(interaction_id,ciphertext,nonce,expires_at) VALUES (?,?,?,?)",
            params![id.to_string(), ciphertext, nonce, stamp(expires_at)],
        )?)
    }

    pub fn get_interaction_secret(
        &self,
        id: InteractionId,
    ) -> Result<Option<(String, String, OffsetDateTime)>> {
        let row: Option<(String, String, String)> = self
            .0
            .query_row(
                "SELECT ciphertext,nonce,expires_at FROM interaction_secrets WHERE interaction_id=?",
                [id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((ciphertext, nonce, raw)) = row else {
            return Ok(None);
        };
        let at = OffsetDateTime::parse(&raw, &Rfc3339).map_err(|_| Error::Conflict)?;
        Ok(Some((ciphertext, nonce, at)))
    }

    pub fn delete_interaction_secret(&self, id: InteractionId) -> Result<bool> {
        let n = self.0.execute(
            "DELETE FROM interaction_secrets WHERE interaction_id=?",
            [id.to_string()],
        )?;
        Ok(n > 0)
    }

    pub fn purge_expired_interaction_secrets(
        &self,
        now: OffsetDateTime,
    ) -> Result<Vec<InteractionId>> {
        let mut stmt = self
            .0
            .prepare("SELECT interaction_id,expires_at FROM interaction_secrets")?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        drop(stmt);
        let mut purged = Vec::new();
        for (raw_id, raw_at) in rows {
            let due = OffsetDateTime::parse(&raw_at, &Rfc3339).map_or(true, |at| at <= now);
            let Ok(id) = raw_id.parse::<InteractionId>() else {
                continue;
            };
            if due && self.delete_interaction_secret(id)? {
                purged.push(id);
            }
        }
        Ok(purged)
    }
}
