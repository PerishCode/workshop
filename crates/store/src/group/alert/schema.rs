use rusqlite::Connection;

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS internal_alerts(
    id TEXT PRIMARY KEY,
    fingerprint TEXT NOT NULL,
    kind TEXT NOT NULL,
    severity TEXT NOT NULL,
    state TEXT NOT NULL,
    last_fired_at TEXT NOT NULL,
    source_group_id TEXT,
    routed_agent_id TEXT,
    data TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_internal_alerts_fp_state ON internal_alerts(fingerprint, state);
CREATE INDEX IF NOT EXISTS idx_internal_alerts_state_fired ON internal_alerts(state, last_fired_at DESC);
CREATE INDEX IF NOT EXISTS idx_internal_alerts_kind_fired ON internal_alerts(kind, last_fired_at DESC);
";

pub(crate) fn migrate(tx: &Connection) -> rusqlite::Result<()> {
    tx.execute_batch(SCHEMA)
}
