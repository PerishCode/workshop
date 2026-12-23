use crate::store::*;
use rusqlite::{Connection, params};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::{ChannelId, ChannelIntake, IntakeId, IntakeStatus};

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

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS channel_intakes(
    data TEXT NOT NULL,
    id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,
    channel_id TEXT AS (json_extract(data,'$.channel_id')) STORED NOT NULL,
    interaction_id TEXT AS (json_extract(data,'$.interaction_id')) STORED NOT NULL,
    status TEXT AS (json_extract(data,'$.status')) STORED NOT NULL,
    expires_at TEXT AS (json_extract(data,'$.expires_at')) STORED NOT NULL,
    message_id TEXT AS (json_extract(data,'$.message_id')) STORED,
    FOREIGN KEY(channel_id) REFERENCES channels(id) ON DELETE CASCADE,
    FOREIGN KEY(interaction_id) REFERENCES interactions(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_channel_intakes_status_expires ON channel_intakes(status,expires_at);
CREATE INDEX IF NOT EXISTS idx_channel_intakes_message ON channel_intakes(channel_id,message_id);
";

pub fn migrate(tx: &Connection) -> rusqlite::Result<()> {
    tx.execute_batch(SCHEMA)?;
    if !has_column(tx, "channel_intakes", "consumer_group_id")? {
        tx.execute_batch("ALTER TABLE channel_intakes ADD COLUMN consumer_group_id TEXT;")?;
    }
    if !has_column(tx, "interactions", "consumer_group_id")? {
        tx.execute_batch("ALTER TABLE interactions ADD COLUMN consumer_group_id TEXT;")?;
    }
    Ok(())
}

impl Store {
    pub fn create_intake(&self, item: &ChannelIntake) -> Result<()> {
        changed(self.0.execute(
            "INSERT INTO channel_intakes(data) VALUES (?)",
            [json(item)?],
        )?)
    }

    pub fn get_intake(&self, id: IntakeId) -> Result<Option<ChannelIntake>> {
        one(
            &self.0,
            "SELECT data FROM channel_intakes WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn get_intake_by_interaction(
        &self,
        interaction_id: workshop_core::InteractionId,
    ) -> Result<Option<ChannelIntake>> {
        one(
            &self.0,
            "SELECT data FROM channel_intakes WHERE interaction_id=? LIMIT 1",
            [interaction_id.to_string()],
        )
    }

    pub fn get_intake_by_message(
        &self,
        channel_id: ChannelId,
        message_id: &str,
    ) -> Result<Option<ChannelIntake>> {
        one(
            &self.0,
            "SELECT data FROM channel_intakes WHERE channel_id=? AND message_id=? LIMIT 1",
            params![channel_id.to_string(), message_id],
        )
    }

    pub fn update_intake(&self, item: &ChannelIntake) -> Result<()> {
        changed(self.0.execute(
            "UPDATE channel_intakes SET data=? WHERE id=?",
            params![json(item)?, item.id.to_string()],
        )?)
    }

    pub fn list_intakes_for_channel(&self, channel_id: ChannelId) -> Result<Vec<ChannelIntake>> {
        many(
            &self.0,
            "SELECT data FROM channel_intakes WHERE channel_id=? ORDER BY rowid DESC",
            [channel_id.to_string()],
        )
    }

    pub fn list_expired_pending_intakes(&self, now: OffsetDateTime) -> Result<Vec<ChannelIntake>> {
        let rows: Vec<ChannelIntake> = many(
            &self.0,
            "SELECT data FROM channel_intakes WHERE status='pending' ORDER BY expires_at ASC",
            [],
        )?;
        Ok(rows
            .into_iter()
            .filter(|item| item.status == IntakeStatus::Pending && item.expires_at <= now)
            .collect())
    }

    pub fn format_intake_time(at: OffsetDateTime) -> String {
        at.to_offset(time::UtcOffset::UTC)
            .format(&Rfc3339)
            .unwrap_or_default()
    }
}
