use rusqlite::{Connection, OptionalExtension, Params, TransactionBehavior};
use serde::{Serialize, de::DeserializeOwned};
use std::path::Path;
use workshop_core::{Agent, Handoff, Lease, QuotaSnapshot, UpgradeNotice};
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Domain(#[from] workshop_core::CoreError),
    #[error("missing or conflicting record")]
    Conflict,
}
pub type Result<T> = std::result::Result<T, Error>;
pub struct Store(pub(crate) Connection);
impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let db = Connection::open(path)?;
        crate::schema::migrate(&db)?;
        crate::dashboard::quota::init(&db)?;
        crate::group::template::sync(&db)?;
        Ok(Self(db))
    }
    pub(crate) fn atomic<T>(&mut self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }
    pub fn active_leases(&self) -> Result<Vec<Lease>> {
        many(
            &self.0,
            "SELECT data FROM leases WHERE active=1 ORDER BY rowid",
            [],
        )
    }
    pub fn active_agents(&self) -> Result<Vec<Agent>> {
        many(
            &self.0,
            "SELECT a.data FROM agents a JOIN leases l ON l.agent_id=a.id
             JOIN groups g ON g.id=a.group_id
             WHERE l.active=1 AND a.retired_at IS NULL AND json_extract(g.data,'$.status')='active' ORDER BY a.rowid",
            [],
        )
    }
    pub fn save_handoff(&self, handoff: &Handoff) -> Result<()> {
        changed(self.0.execute(
            "INSERT OR REPLACE INTO handoff(id,data) VALUES(1,?)",
            [json(handoff)?],
        )?)
    }
    pub fn take_handoff(&mut self) -> Result<Option<Handoff>> {
        self.atomic(|db| one(db, "DELETE FROM handoff WHERE id=1 RETURNING data", []))
    }
    pub fn save_upgrade_notice(&self, notice: &UpgradeNotice) -> Result<()> {
        changed(self.0.execute(
            "INSERT OR REPLACE INTO settings(key,data) VALUES ('upgrade_notice',?)",
            [json(notice)?],
        )?)
    }
    pub fn take_upgrade_notice(&mut self) -> Result<Option<UpgradeNotice>> {
        self.atomic(|db| {
            one(
                db,
                "DELETE FROM settings WHERE key='upgrade_notice' RETURNING data",
                [],
            )
        })
    }
    pub fn clear_upgrade_notice(&self) -> Result<()> {
        self.0
            .execute("DELETE FROM settings WHERE key='upgrade_notice'", [])?;
        Ok(())
    }

    pub fn save_quota_snapshot(&self, at: &str, snapshot: &QuotaSnapshot) -> Result<()> {
        let mut snapshot = snapshot.clone();
        snapshot.refreshed_at = Some(at.into());
        crate::dashboard::quota::record(&self.0, &snapshot)
    }

    pub fn quota_snapshots(&self, since: Option<&str>, limit: usize) -> Result<Vec<QuotaSnapshot>> {
        crate::dashboard::quota::list(&self.0, limit, since)?
            .into_iter()
            .map(|v| Ok(serde_json::from_value(v)?))
            .collect()
    }
}
pub(crate) fn json(value: &impl Serialize) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}
pub(crate) fn one<T: DeserializeOwned>(
    db: &Connection,
    sql: &str,
    args: impl Params,
) -> Result<Option<T>> {
    let data: Option<String> = db.query_row(sql, args, |r| r.get(0)).optional()?;
    data.map(|s| Ok(serde_json::from_str(&s)?)).transpose()
}
pub(crate) fn many<T: DeserializeOwned>(
    db: &Connection,
    sql: &str,
    args: impl Params,
) -> Result<Vec<T>> {
    db.prepare(sql)?
        .query_map(args, |r| r.get::<_, String>(0))?
        .map(|s| Ok(serde_json::from_str(&s?)?))
        .collect()
}
pub(crate) fn changed(n: usize) -> Result<()> {
    if n == 1 { Ok(()) } else { Err(Error::Conflict) }
}
