use crate::{Result, Store};
use time::OffsetDateTime as Clock;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PruneStats {
    pub ingress: usize,
    pub deliveries: usize,
    pub live_status: usize,
    pub security_events: usize,
    pub drafts: usize,
}

impl PruneStats {
    pub fn total(self) -> usize {
        self.ingress + self.deliveries + self.live_status + self.security_events + self.drafts
    }
}

impl Store {
    pub fn prune_expired_channel_history(
        &mut self,
        now: Clock,
        retention_days: u32,
    ) -> Result<PruneStats> {
        let cutoff = (now - time::Duration::days(retention_days as i64))
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default();
        self.atomic(|db| {
            let ingress = db.execute(
                "DELETE FROM channel_ingress WHERE created_at < ?",
                [&cutoff],
            )?;
            let deliveries = db.execute(
                "DELETE FROM channel_deliveries WHERE json_extract(data,'$.created_at') < ?",
                [&cutoff],
            )?;
            let live_status = db.execute(
                "DELETE FROM channel_live_status WHERE updated_at < ?",
                [&cutoff],
            )?;
            let security_events = db.execute(
                "DELETE FROM channel_security_events WHERE created_at < ?",
                [&cutoff],
            )?;
            let drafts = db.execute(
                "DELETE FROM channel_drafts WHERE created_at < ? AND status != 'pending'",
                [&cutoff],
            )?;
            Ok(PruneStats {
                ingress,
                deliveries,
                live_status,
                security_events,
                drafts,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;
    use time::Duration;

    fn insert_draft(store: &Store, id: &str, channel: &str, status: &str, at: &str) {
        let draft = format!(
            r#"{{"id":"{id}","channel_id":"{channel}","status":"{status}","created_at":"{at}","updated_at":"{at}"}}"#
        );
        store
            .0
            .execute("INSERT INTO channel_drafts(data) VALUES (?)", [draft])
            .unwrap();
    }

    fn prune_at(store: &mut Store, at: &str) -> PruneStats {
        let now = time::OffsetDateTime::parse(at, &time::format_description::well_known::Rfc3339)
            .unwrap()
            + Duration::days(14);
        store.prune_expired_channel_history(now, 14).unwrap()
    }

    fn count(store: &Store, sql: &str, id: &str) -> i64 {
        store.0.query_row(sql, [id], |row| row.get(0)).unwrap()
    }

    fn total(store: &Store, table: &str) -> i64 {
        store
            .0
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    }

    #[test]
    fn prune_targets_history_tables_and_keeps_pending_drafts() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path().join("state")).unwrap();
        let channel = "00000000-0000-0000-0000-000000000001";
        let old = "2020-01-01T00:00:00Z";
        let fresh = "2026-12-23T00:00:00Z";
        store
            .0
            .execute(
                "INSERT INTO channels(data) VALUES (?)",
                [format!(r#"{{"id":"{channel}","name":"test"}}"#)],
            )
            .unwrap();
        store
            .0
            .execute(
                "INSERT INTO channel_ingress(data) VALUES (?)",
                [format!(r#"{{"id":"i-old","channel_id":"{channel}","external_id":"e-old","created_at":"{old}"}}"#)],
            )
            .unwrap();
        store
            .0
            .execute(
                "INSERT INTO channel_deliveries(data) VALUES (?)",
                [format!(r#"{{"id":"d-old","channel_id":"{channel}","idempotency_key":"k-old","status":"applied","created_at":"{old}"}}"#)],
            )
            .unwrap();
        store
            .0
            .execute(
                "INSERT INTO channel_security_events(data) VALUES (?)",
                [format!(r#"{{"id":"s-old","channel_id":"{channel}","severity":"low","created_at":"{old}"}}"#)],
            )
            .unwrap();
        store
            .0
            .execute(
                "INSERT INTO channel_live_status(ingress_id,channel_id,chat_id,message_id,stages_json,updated_at) VALUES (?,?,?,?,?,?)",
                params!["i-live", channel, "chat", "message", "[]", old],
            )
            .unwrap();
        for (id, status) in [("draft-old", "applied"), ("draft-pending", "pending")] {
            insert_draft(&store, id, channel, status, old);
        }
        let stats = prune_at(&mut store, fresh);
        assert_eq!(stats.total(), 5);
        for (table, id) in [
            ("channel_ingress", "i-old"),
            ("channel_deliveries", "d-old"),
            ("channel_security_events", "s-old"),
        ] {
            let rows = count(
                &store,
                &format!("SELECT COUNT(*) FROM {table} WHERE id=?"),
                id,
            );
            assert_eq!(rows, 0);
        }
        assert_eq!(total(&store, "channel_live_status"), 0);
        assert_eq!(
            count(
                &store,
                "SELECT COUNT(*) FROM channel_drafts WHERE id=?",
                "draft-old"
            ),
            0
        );
        assert_eq!(
            count(
                &store,
                "SELECT COUNT(*) FROM channel_drafts WHERE id=?",
                "draft-pending"
            ),
            1
        );
    }
}
