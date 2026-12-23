mod admission;
pub mod buffer;
pub mod draft;
pub mod live;
mod metrics;
pub mod security;
pub mod thread;

use crate::{Error, Result, Store, changed, json, many, one};
use rusqlite::{OptionalExtension, params_from_iter, types::Value};
use workshop_core::*;

impl Store {
    pub fn save_channel(&self, value: &Channel) -> Result<()> {
        let data = json(value)?;
        let updated = self.0.execute(
            "UPDATE channels SET data=? WHERE id=?",
            (&data, value.id.to_string()),
        )?;
        if updated == 0 {
            self.0
                .execute("INSERT INTO channels(data) VALUES (?)", [&data])?;
        }
        Ok(())
    }
    pub fn get_channel(&self, id: ChannelId) -> Result<Option<Channel>> {
        one(
            &self.0,
            "SELECT data FROM channels WHERE id=?",
            [id.to_string()],
        )
    }
    pub fn list_channels(&self) -> Result<Vec<Channel>> {
        many(&self.0, "SELECT data FROM channels ORDER BY rowid", [])
    }
    pub fn delete_channel(&self, id: ChannelId) -> Result<()> {
        changed(
            self.0
                .execute("DELETE FROM channels WHERE id=?", [id.to_string()])?,
        )
    }
    pub fn save_channel_route(&self, value: &ChannelRoute) -> Result<()> {
        let data = json(value)?;
        let updated = self.0.execute(
            "UPDATE channel_routes SET data=? WHERE id=?",
            (&data, value.id.to_string()),
        )?;
        if updated == 0 {
            self.0
                .execute("INSERT INTO channel_routes(data) VALUES (?)", [&data])?;
        }
        Ok(())
    }
    pub fn get_channel_route(&self, id: RouteId) -> Result<Option<ChannelRoute>> {
        one(
            &self.0,
            "SELECT data FROM channel_routes WHERE id=?",
            [id.to_string()],
        )
    }
    pub fn list_channel_routes(&self, channel: Option<ChannelId>) -> Result<Vec<ChannelRoute>> {
        match channel {
            Some(v) => many(
                &self.0,
                "SELECT data FROM channel_routes WHERE channel_id=? ORDER BY rowid",
                [v.to_string()],
            ),
            None => many(
                &self.0,
                "SELECT data FROM channel_routes ORDER BY rowid",
                [],
            ),
        }
    }
    pub fn delete_channel_route(&self, id: RouteId) -> Result<()> {
        changed(
            self.0
                .execute("DELETE FROM channel_routes WHERE id=?", [id.to_string()])?,
        )
    }
    pub fn record_ingress(&self, value: &IngressEvent) -> Result<bool> {
        match self.0.execute(
            "INSERT INTO channel_ingress(data) VALUES (?)",
            [json(value)?],
        ) {
            Ok(_) => Ok(true),
            Err(rusqlite::Error::SqliteFailure(e, _))
                if e.extended_code == 2067 || e.extended_code == 1555 =>
            {
                Ok(false)
            }
            Err(e) => Err(e.into()),
        }
    }
    pub fn update_ingress(&self, value: &IngressEvent) -> Result<()> {
        changed(self.0.execute(
            "UPDATE channel_ingress SET data=? WHERE id=?",
            [json(value)?, value.id.to_string()],
        )?)
    }
    pub fn get_ingress(&self, id: IngressId) -> Result<Option<IngressEvent>> {
        one(
            &self.0,
            "SELECT data FROM channel_ingress WHERE id=?",
            [id.to_string()],
        )
    }
    pub fn list_ingress(
        &self,
        channel: Option<ChannelId>,
        target: Option<GroupId>,
        limit: u32,
    ) -> Result<Vec<IngressEvent>> {
        let mut sql = "SELECT data FROM channel_ingress WHERE 1=1".to_string();
        let mut args: Vec<String> = Vec::new();
        if let Some(v) = channel {
            sql.push_str(" AND channel_id=?");
            args.push(v.to_string());
        }
        if let Some(v) = target {
            sql.push_str(" AND EXISTS (SELECT 1 FROM json_each(channel_ingress.data,'$.posted_group_ids') WHERE value=?)");
            args.push(v.to_string());
        }
        sql.push_str(" ORDER BY created_at DESC LIMIT ?");
        args.push(limit.to_string());
        many(
            &self.0,
            &sql,
            params_from_iter(args.into_iter().map(Value::from)),
        )
    }
    pub fn put_channel_secret(
        &self,
        channel: ChannelId,
        ciphertext: String,
        nonce: String,
        updated_at: String,
    ) -> Result<()> {
        changed(self.0.execute("INSERT OR REPLACE INTO channel_secrets(channel_id,ciphertext,nonce,updated_at) VALUES (?,?,?,?)",(channel.to_string(),ciphertext,nonce,updated_at))?)
    }
    pub fn get_channel_secret(
        &self,
        channel: ChannelId,
    ) -> Result<Option<(String, String, String)>> {
        self.0
            .query_row(
                "SELECT ciphertext,nonce,updated_at FROM channel_secrets WHERE channel_id=?",
                [channel.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(Into::into)
    }
    pub fn delete_channel_secret(&self, channel: ChannelId) -> Result<()> {
        changed(self.0.execute(
            "DELETE FROM channel_secrets WHERE channel_id=?",
            [channel.to_string()],
        )?)
    }
    pub fn create_channel_delivery(&self, value: &ChannelDelivery) -> Result<bool> {
        match self.0.execute(
            "INSERT INTO channel_deliveries(data) VALUES (?)",
            [json(value)?],
        ) {
            Ok(_) => Ok(true),
            Err(rusqlite::Error::SqliteFailure(e, _))
                if e.extended_code == 2067 || e.extended_code == 1555 =>
            {
                Ok(false)
            }
            Err(e) => Err(e.into()),
        }
    }
    pub fn get_channel_delivery(&self, id: DeliveryId) -> Result<Option<ChannelDelivery>> {
        one(
            &self.0,
            "SELECT data FROM channel_deliveries WHERE id=?",
            [id.to_string()],
        )
    }
    pub fn update_channel_delivery(&self, value: &ChannelDelivery) -> Result<()> {
        changed(self.0.execute(
            "UPDATE channel_deliveries SET data=? WHERE id=?",
            [json(value)?, value.id.to_string()],
        )?)
    }
    pub fn list_channel_deliveries(
        &self,
        channel: Option<ChannelId>,
    ) -> Result<Vec<ChannelDelivery>> {
        match channel {
            Some(v) => many(
                &self.0,
                "SELECT data FROM channel_deliveries WHERE channel_id=? ORDER BY rowid",
                [v.to_string()],
            ),
            None => many(
                &self.0,
                "SELECT data FROM channel_deliveries ORDER BY rowid",
                [],
            ),
        }
    }
    pub fn upsert_channel_projection(&self, value: &ChannelProjection) -> Result<()> {
        let data = json(value)?;
        let updated = self.0.execute(
            "UPDATE channel_projections SET data=? WHERE id=?",
            (&data, value.id.to_string()),
        )?;
        if updated == 0 {
            self.0
                .execute("INSERT INTO channel_projections(data) VALUES (?)", [&data])?;
        }
        Ok(())
    }
    pub fn get_channel_projection(&self, id: ProjectionId) -> Result<Option<ChannelProjection>> {
        one(
            &self.0,
            "SELECT data FROM channel_projections WHERE id=?",
            [id.to_string()],
        )
    }
    pub fn list_channel_projections(&self, channel: ChannelId) -> Result<Vec<ChannelProjection>> {
        many(
            &self.0,
            "SELECT data FROM channel_projections WHERE channel_id=? ORDER BY rowid",
            [channel.to_string()],
        )
    }
    pub fn group_has_channel_route(&self, group: GroupId, channel: ChannelId) -> Result<bool> {
        self.0.query_row("SELECT EXISTS(SELECT 1 FROM channel_routes WHERE target_group_id=? AND channel_id=? AND enabled=1)",(group.to_string(),channel.to_string()),|r|r.get(0)).map_err(Into::into)
    }
    pub fn group_routed_channel_ids(&self, group: GroupId) -> Result<Vec<ChannelId>> {
        let mut stmt = self.0.prepare(
            "SELECT channel_id FROM channel_routes WHERE target_group_id=? AND enabled=1",
        )?;
        let rows = stmt.query_map([group.to_string()], |r| r.get::<_, String>(0))?;
        rows.map(|r| {
            r.map_err(Error::from)
                .and_then(|v| v.parse().map_err(|_| Error::Conflict))
        })
        .collect()
    }
}
