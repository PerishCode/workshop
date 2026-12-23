use crate::{Result, Store, changed, json, many, one};
use rusqlite::{params_from_iter, types::Value};
use time::OffsetDateTime;
use workshop_core::*;

fn utc_day_start(now: OffsetDateTime) -> String {
    let date = now.date();
    format!(
        "{:04}-{:02}-{:02}T00:00:00Z",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

fn row_counts(r: &rusqlite::Row<'_>) -> rusqlite::Result<AdmissionCounts> {
    Ok(AdmissionCounts {
        handled_0token: r.get::<_, i64>(0)?.max(0) as u64,
        blocked: r.get::<_, i64>(1)?.max(0) as u64,
        wakes: r.get::<_, i64>(2)?.max(0) as u64,
    })
}

impl Store {
    pub fn save_channel_rule(&self, value: &StaticRule) -> Result<()> {
        let data = json(value)?;
        let updated = self.0.execute(
            "UPDATE channel_rules SET data=? WHERE id=?",
            (&data, value.id.to_string()),
        )?;
        if updated == 0 {
            self.0
                .execute("INSERT INTO channel_rules(data) VALUES (?)", [&data])?;
        }
        Ok(())
    }

    pub fn get_channel_rule(&self, id: RuleId) -> Result<Option<StaticRule>> {
        one(
            &self.0,
            "SELECT data FROM channel_rules WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn list_channel_rules(&self, channel: ChannelId) -> Result<Vec<StaticRule>> {
        many(
            &self.0,
            "SELECT data FROM channel_rules WHERE channel_id=? ORDER BY priority ASC, rowid ASC",
            [channel.to_string()],
        )
    }

    pub fn delete_channel_rule(&self, id: RuleId) -> Result<()> {
        changed(
            self.0
                .execute("DELETE FROM channel_rules WHERE id=?", [id.to_string()])?,
        )
    }

    pub fn save_channel_breaker(&self, value: &BreakerConfig) -> Result<()> {
        self.0
            .execute(
                "INSERT INTO channel_breakers(channel_id,data) VALUES (?,?) ON CONFLICT(channel_id) DO UPDATE SET data=excluded.data",
                (value.channel_id.to_string(), json(value)?),
            )
            .map(|_| ())
            .map_err(Into::into)
    }

    pub fn get_channel_breaker(&self, channel: ChannelId) -> Result<Option<BreakerConfig>> {
        one(
            &self.0,
            "SELECT data FROM channel_breakers WHERE channel_id=?",
            [channel.to_string()],
        )
    }

    pub fn channel_breaker_or_default(&self, channel: ChannelId) -> Result<BreakerConfig> {
        Ok(self
            .get_channel_breaker(channel)?
            .unwrap_or_else(|| BreakerConfig::default_for(channel, OffsetDateTime::now_utc())))
    }

    pub fn channel_admission_counts_today(
        &self,
        channel: ChannelId,
        now: OffsetDateTime,
    ) -> Result<AdmissionCounts> {
        let since = utc_day_start(now);
        self.channel_admission_counts_since(channel, &since)
    }

    pub fn channel_admission_counts_since(
        &self,
        channel: ChannelId,
        since_rfc3339: &str,
    ) -> Result<AdmissionCounts> {
        let sql = "SELECT
            COALESCE(SUM(CASE WHEN json_extract(data,'$.status') IN ('handled_0token','dropped_silent') THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN json_extract(data,'$.status') IN ('quarantined','circuit_blocked','quota_shed') THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN json_extract(data,'$.status') = 'woke' THEN 1 ELSE 0 END), 0)
            FROM channel_ingress WHERE channel_id=? AND created_at>=?";
        self.0
            .query_row(sql, (channel.to_string(), since_rfc3339), row_counts)
            .map_err(Into::into)
    }

    pub fn list_channel_deliveries_audit(
        &self,
        channel: Option<ChannelId>,
        status: Option<DeliveryStatus>,
        limit: u32,
    ) -> Result<Vec<ChannelDelivery>> {
        let mut sql = "SELECT data,delivery_kind FROM channel_deliveries WHERE 1=1".to_string();
        let mut args: Vec<Value> = Vec::new();
        if let Some(v) = channel {
            sql.push_str(" AND channel_id=?");
            args.push(Value::from(v.to_string()));
        }
        if let Some(st) = status {
            let wire = serde_json::to_value(st)
                .ok()
                .and_then(|v| v.as_str().map(String::from))
                .unwrap_or_default();
            sql.push_str(" AND status=?");
            args.push(Value::from(wire));
        }
        sql.push_str(" ORDER BY rowid DESC LIMIT ?");
        args.push(Value::from(i64::from(limit)));
        let mut stmt = self.0.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(args), super::decode_delivery)?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }
}
