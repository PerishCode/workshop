use rusqlite::Connection;

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS timers(
    id TEXT PRIMARY KEY,
    group_id TEXT NOT NULL,
    target_agent_id TEXT NOT NULL,
    status TEXT NOT NULL,
    next_fire_at TEXT NOT NULL,
    data TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_timers_status_next ON timers(status, next_fire_at ASC);
CREATE INDEX IF NOT EXISTS idx_timers_group_status ON timers(group_id, status);
";

pub(crate) fn migrate(tx: &Connection) -> rusqlite::Result<()> {
    tx.execute_batch(SCHEMA)
}
