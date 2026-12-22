use crate::{Result, Store, changed, json, many, one};
use rusqlite::params_from_iter;
use workshop_core::{ChannelDraft, ChannelDraftId, ChannelId, DraftStatus};

pub const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS channel_drafts(data TEXT NOT NULL,id TEXT AS (json_extract(data,'$.id')) STORED NOT NULL UNIQUE,channel_id TEXT AS (json_extract(data,'$.channel_id')) STORED NOT NULL,status TEXT AS (json_extract(data,'$.status')) STORED NOT NULL,dedupe_key TEXT AS (json_extract(data,'$.dedupe_key')) STORED,created_at TEXT AS (json_extract(data,'$.created_at')) STORED NOT NULL,updated_at TEXT AS (json_extract(data,'$.updated_at')) STORED NOT NULL,FOREIGN KEY(channel_id) REFERENCES channels(id) ON DELETE CASCADE);CREATE INDEX IF NOT EXISTS idx_channel_drafts_channel_status_created ON channel_drafts(channel_id,status,created_at DESC);CREATE INDEX IF NOT EXISTS idx_channel_drafts_channel_dedupe_updated ON channel_drafts(channel_id,dedupe_key,updated_at DESC);";

impl Store {
    pub fn create_channel_draft(&self, value: &ChannelDraft) -> Result<()> {
        self.0.execute(
            "INSERT INTO channel_drafts(data) VALUES (?)",
            [json(value)?],
        )?;
        Ok(())
    }
    pub fn get_channel_draft(&self, id: ChannelDraftId) -> Result<Option<ChannelDraft>> {
        one(
            &self.0,
            "SELECT data FROM channel_drafts WHERE id=?",
            [id.to_string()],
        )
    }
    pub fn update_channel_draft(&self, value: &ChannelDraft) -> Result<()> {
        changed(self.0.execute(
            "UPDATE channel_drafts SET data=? WHERE id=?",
            [json(value)?, value.id.to_string()],
        )?)
    }
    pub fn list_channel_drafts(
        &self,
        channel: ChannelId,
        status: Option<DraftStatus>,
        limit: u32,
    ) -> Result<Vec<ChannelDraft>> {
        let mut sql = "SELECT data FROM channel_drafts WHERE channel_id=?".to_string();
        let mut args = vec![channel.to_string()];
        if let Some(value) = status {
            sql.push_str(" AND status=?");
            args.push(serde_json::to_value(value)?.as_str().unwrap().to_string());
        }
        sql.push_str(" ORDER BY created_at DESC LIMIT ?");
        args.push(limit.min(1000).to_string());
        many(&self.0, &sql, params_from_iter(args))
    }
    pub fn find_recent_draft_by_dedupe(
        &self,
        channel: ChannelId,
        key: &str,
        since: &str,
    ) -> Result<Option<ChannelDraft>> {
        one(
            &self.0,
            "SELECT data FROM channel_drafts WHERE channel_id=? AND dedupe_key=? AND updated_at>=? ORDER BY updated_at DESC LIMIT 1",
            (channel.to_string(), key, since),
        )
    }
}
