use crate::{Result, json};
use rusqlite::{Connection, params};
use serde_json::Value;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;
use workshop_core::QuotaSnapshot;

pub fn init(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS quota_snapshots(id TEXT PRIMARY KEY,captured_at TEXT NOT NULL,data TEXT NOT NULL);CREATE INDEX IF NOT EXISTS idx_quota_snapshots_captured_at ON quota_snapshots(captured_at);")?;
    Ok(())
}
pub fn record(db: &Connection, snapshot: &QuotaSnapshot) -> Result<()> {
    let at = snapshot.refreshed_at.clone().unwrap_or_else(|| {
        OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_default()
    });
    db.execute(
        "INSERT OR REPLACE INTO quota_snapshots(id,captured_at,data) VALUES(?,?,?)",
        params![Uuid::now_v7().to_string(), at, json(snapshot)?],
    )?;
    db.execute(
        "DELETE FROM quota_snapshots WHERE captured_at < ?",
        [(OffsetDateTime::now_utc() - Duration::days(14))
            .format(&Rfc3339)
            .unwrap_or_default()],
    )?;
    Ok(())
}
pub fn list(db: &Connection, limit: usize, since: Option<&str>) -> Result<Vec<Value>> {
    let mut stmt = db.prepare("SELECT captured_at,data FROM quota_snapshots WHERE (?1 IS NULL OR captured_at >= ?1) ORDER BY captured_at DESC LIMIT ?2")?;
    let rows = stmt.query_map(params![since, limit.clamp(1, 500) as i64], |row| {
        let at: String = row.get(0)?;
        let data: String = row.get(1)?;
        let mut value: Value = serde_json::from_str(&data).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?;
        value["captured_at"] = Value::String(at);
        Ok(value)
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn creates_and_lists() {
        let db = Connection::open_in_memory().unwrap();
        init(&db).unwrap();
        let mut snapshot = QuotaSnapshot::default();
        snapshot.refreshed_at = Some("2026-12-22T00:00:00Z".into());
        snapshot.providers.push(workshop_core::QuotaProvider {
            credits_balance: Some(53642.75),
            ..Default::default()
        });
        record(&db, &snapshot).unwrap();
        let rows = list(&db, 1, Some("2026-12-21T00:00:00Z")).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["providers"][0]["credits_balance"], 53642.75);
        db.execute("INSERT INTO quota_snapshots(id,captured_at,data) VALUES('old','2020-01-01T00:00:00Z','{}')", []).unwrap();
        record(&db, &snapshot).unwrap();
        assert_eq!(list(&db, 50, None).unwrap().len(), 2);
    }
}
