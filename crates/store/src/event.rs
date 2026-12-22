use crate::store::*;
use rusqlite::params;
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};
use workshop_core::*;

const PRUNE_STREAM_SQL: &str = "DELETE FROM events
 WHERE seq IN (
     SELECT seq FROM events
     WHERE seq < ?1
       AND json_extract(payload,'$.type') IN ('turn_delta','turn_changed','usage_updated')
       AND unixepoch(json_extract(at,'$'),'subsec') < unixepoch(?2,'subsec')
     LIMIT ?3
 )";

const PRUNE_TOOL_SQL: &str = "DELETE FROM events
 WHERE seq IN (
     SELECT seq FROM events
     WHERE seq < ?1
       AND json_extract(payload,'$.type') = 'tool_activity'
       AND unixepoch(json_extract(at,'$'),'subsec') < unixepoch(?2,'subsec')
       AND NOT EXISTS (
           SELECT 1 FROM turns
           WHERE lease_id = json_extract(events.payload,'$.data.lease_id')
             AND json_extract(data,'$.ops_summary') IS NULL
       )
     LIMIT ?3
 )";

const PRUNE_DOMAIN_SQL: &str = "DELETE FROM events
 WHERE seq IN (
   SELECT seq FROM events
   WHERE seq < ?1
     AND json_extract(payload,'$.type') NOT IN ('turn_delta','turn_changed','usage_updated','tool_activity')
     AND unixepoch(json_extract(at,'$'),'subsec') < unixepoch(?2,'subsec')
     AND NOT (
       json_extract(payload,'$.type') = 'task_changed'
       AND EXISTS (
         SELECT 1 FROM tasks
         WHERE id = json_extract(events.payload,'$.data.id')
           AND json_extract(data,'$.status') != 'cancelled'
           AND (json_extract(data,'$.submitted_at') IS NULL OR json_extract(data,'$.settled_at') IS NULL)
       )
     )
   LIMIT ?3
 )";

const DEFAULT_PRUNE_BATCH: usize = 5000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EventRetentionReport {
    pub stream_deleted: usize,
    pub tool_deleted: usize,
    pub domain_deleted: usize,
}

impl EventRetentionReport {
    pub fn total(&self) -> usize {
        self.stream_deleted + self.tool_deleted + self.domain_deleted
    }
}

fn stamp(at: OffsetDateTime) -> String {
    at.to_offset(UtcOffset::UTC)
        .format(&Rfc3339)
        .unwrap_or_default()
}

impl Store {
    pub fn append_event(
        &self,
        group_id: Option<GroupId>,
        mut payload: EventPayload,
    ) -> Result<EventEnvelope> {
        if let EventPayload::LeaseChanged(item) = &mut payload {
            item.token_hash.clear();
        }
        let at = OffsetDateTime::now_utc();
        let formatted = stamp(at);
        let seq = self.0.query_row(
            "INSERT INTO events(group_id,at,payload) VALUES (?,?,?) RETURNING seq",
            params![
                group_id.map(|id| id.to_string()),
                json(&formatted)?,
                json(&payload)?
            ],
            |r| r.get(0),
        )?;
        Ok(EventEnvelope {
            seq,
            group_id,
            at,
            payload,
        })
    }

    pub fn events_since(&self, seq: i64, limit: u32) -> Result<Vec<EventEnvelope>> {
        many(
            &self.0,
            "SELECT json_object('seq',seq,'group_id',group_id,'at',json(at),'payload',json(payload))
             FROM events WHERE seq>? ORDER BY seq LIMIT ?",
            params![seq, limit],
        )
    }

    pub fn latest_event_seq(&self) -> Result<i64> {
        self.0
            .query_row("SELECT COALESCE(MAX(seq), 0) FROM events", [], |r| r.get(0))
            .map_err(Into::into)
    }

    pub fn prune_events_batch(
        &self,
        stream_cutoff: OffsetDateTime,
        domain_cutoff: OffsetDateTime,
        limit: usize,
    ) -> Result<EventRetentionReport> {
        let max_seq = self.latest_event_seq()?;
        if max_seq == 0 || limit == 0 {
            return Ok(EventRetentionReport::default());
        }
        let batch = i64::try_from(limit).unwrap_or(i64::MAX);
        let stream_stamp = stamp(stream_cutoff);
        let domain_stamp = stamp(domain_cutoff);
        let stream_deleted = self
            .0
            .execute(PRUNE_STREAM_SQL, params![max_seq, stream_stamp, batch])?;
        let tool_deleted = self
            .0
            .execute(PRUNE_TOOL_SQL, params![max_seq, stream_stamp, batch])?;
        let domain_deleted = self
            .0
            .execute(PRUNE_DOMAIN_SQL, params![max_seq, domain_stamp, batch])?;
        Ok(EventRetentionReport {
            stream_deleted,
            tool_deleted,
            domain_deleted,
        })
    }

    pub fn checkpoint_wal_passive(&self) -> Result<()> {
        let _ = self.0.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        Ok(())
    }

    pub fn prune_events(
        &self,
        stream_cutoff: OffsetDateTime,
        domain_cutoff: OffsetDateTime,
    ) -> Result<EventRetentionReport> {
        let mut total = EventRetentionReport::default();
        loop {
            let step =
                self.prune_events_batch(stream_cutoff, domain_cutoff, DEFAULT_PRUNE_BATCH)?;
            if step.total() == 0 {
                break;
            }
            total.stream_deleted += step.stream_deleted;
            total.tool_deleted += step.tool_deleted;
            total.domain_deleted += step.domain_deleted;
        }
        if total.total() > 0 {
            let _ = self.checkpoint_wal_passive();
        }
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json as jval;
    use time::Duration;

    struct Fixture {
        _dir: tempfile::TempDir,
        store: Store,
        group: Group,
        agent: Agent,
        now: OffsetDateTime,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::open(dir.path().join("workshop.db")).unwrap();
            let now = OffsetDateTime::now_utc();
            let created = stamp(now - Duration::days(60));
            let group: Group = serde_json::from_value(jval!({
                "id": GroupId::new(), "title": "Retention", "status": "active",
                "created_at": created, "updated_at": created
            }))
            .unwrap();
            store.create_group(&group).unwrap();
            let agent: Agent = serde_json::from_value(jval!({
                "id": AgentId::new(), "group_id": group.id, "name": "Worker",
                "tags": [SYSTEM_WORKER], "harness": "codex", "tier": "standard",
                "model": "test", "effort": "medium", "turn_state": "completed",
                "created_at": created
            }))
            .unwrap();
            store.create_agent(&agent).unwrap();
            Self {
                _dir: dir,
                store,
                group,
                agent,
                now,
            }
        }

        fn issue_lease(&mut self, gen_num: u64) -> LeaseId {
            let lid = LeaseId::new();
            let started = stamp(self.now - Duration::days(50));
            let ended = stamp(self.now - Duration::days(1));
            let lease: Lease = serde_json::from_value(jval!({
                "id": lid, "agent_id": self.agent.id, "group_id": self.group.id,
                "generation": gen_num, "harness": "codex", "model": "test",
                "token_hash": format!("h-{gen_num}"), "active": false,
                "started_at": started, "ended_at": ended
            }))
            .unwrap();
            self.store.issue_lease(lease).unwrap();
            lid
        }

        fn create_turn(
            &self,
            lid: LeaseId,
            started_at: OffsetDateTime,
            ended_at: Option<OffsetDateTime>,
            ops_summary: Option<TurnOpsSummary>,
        ) -> Turn {
            let state = if ended_at.is_some() {
                "completed"
            } else {
                "streaming"
            };
            let turn: Turn = serde_json::from_value(jval!({
                "id": TurnId::new(), "group_id": self.group.id, "agent_id": self.agent.id,
                "lease_id": lid, "harness": "codex", "model": "test", "state": state,
                "usage": TokenUsage::default(),
                "started_at": stamp(started_at), "ended_at": ended_at.map(stamp),
                "ops_summary": ops_summary, "error": null
            }))
            .unwrap();
            self.store.create_turn(&turn).unwrap();
            turn
        }

        fn insert_at(&self, at: OffsetDateTime, payload: EventPayload) -> i64 {
            let gid = self.group.id.to_string();
            let ts = json(&stamp(at)).unwrap();
            let body = json(&payload).unwrap();
            let sql = "INSERT INTO events(group_id,at,payload) VALUES (?,?,?) RETURNING seq";
            let mut stmt = self.store.0.prepare(sql).unwrap();
            stmt.query_row(params![gid, ts, body], |r| r.get(0))
                .unwrap()
        }

        fn make_task(
            &self,
            status: TaskStatus,
            created_at: OffsetDateTime,
            submitted_at: Option<OffsetDateTime>,
            settled_at: Option<OffsetDateTime>,
            updated_at: OffsetDateTime,
        ) -> Task {
            serde_json::from_value(jval!({
                "id": TaskId::new(), "group_id": self.group.id, "kind": "implement",
                "assignee_agent_id": self.agent.id, "status": status,
                "repair_budget": 1, "repair_count": 0, "title": "Task",
                "material_ids": [], "submitted_at": submitted_at.map(stamp),
                "settled_at": settled_at.map(stamp),
                "created_at": stamp(created_at), "updated_at": stamp(updated_at)
            }))
            .unwrap()
        }

        fn seqs(&self) -> Vec<i64> {
            self.store
                .events_since(0, 100)
                .unwrap()
                .into_iter()
                .map(|e| e.seq)
                .collect()
        }

        fn prune_default(&self) -> EventRetentionReport {
            self.store
                .prune_events(self.now - Duration::days(7), self.now - Duration::days(30))
                .unwrap()
        }
    }

    #[test]
    fn prunes_old_streaming_events_and_keeps_recent() {
        let mut f = Fixture::new();
        let lid = f.issue_lease(1);
        let turn = f.create_turn(
            lid,
            f.now - Duration::days(10),
            Some(f.now - Duration::days(9)),
            Some(TurnOpsSummary::default()),
        );
        let old = f.now - Duration::days(8);
        let recent = f.now - Duration::days(6);
        let usage = EventPayload::UsageUpdated {
            agent_id: f.agent.id,
            lease_id: lid,
            usage: TokenUsage::default(),
        };
        let delta = |s: &str| EventPayload::TurnDelta {
            lease_id: lid,
            delta: s.into(),
        };
        let old_seqs = [
            f.insert_at(old, delta("old")),
            f.insert_at(old, EventPayload::TurnChanged(turn.clone())),
            f.insert_at(old, usage.clone()),
        ];
        let keep_seqs = vec![
            f.insert_at(recent, delta("new")),
            f.insert_at(recent, EventPayload::TurnChanged(turn)),
            f.insert_at(recent, usage),
        ];
        let report = f.prune_default();
        assert_eq!(report.stream_deleted, 3);
        assert_eq!(report.tool_deleted, 0);
        assert_eq!(report.domain_deleted, 0);
        let remaining = f.seqs();
        for seq in old_seqs {
            assert!(!remaining.contains(&seq));
        }
        assert_eq!(remaining, keep_seqs);
    }

    #[test]
    fn prunes_tool_activity_unless_unsummarized_turn_exists() {
        let mut f = Fixture::new();
        let lid_sum = f.issue_lease(1);
        let lid_open = f.issue_lease(2);
        let lid_legacy = f.issue_lease(3);
        let lid_orphan = f.issue_lease(4);
        let t10 = f.now - Duration::days(10);
        let t7 = f.now - Duration::days(7) - Duration::hours(12);
        f.create_turn(lid_sum, t10, Some(t7), Some(TurnOpsSummary::default()));
        f.create_turn(lid_open, f.now - Duration::days(40), None, None);
        f.create_turn(lid_legacy, t10, Some(t7), None);

        let tool_ev = |lid, detail: &str| EventPayload::ToolActivity {
            lease_id: lid,
            tool: "edit_file".into(),
            detail: detail.into(),
        };
        let old = f.now - Duration::days(8);
        let seq_sum_old = f.insert_at(old, tool_ev(lid_sum, "a.rs"));
        let seq_orphan_old = f.insert_at(old, tool_ev(lid_orphan, "b.rs"));
        let seq_open_old = f.insert_at(f.now - Duration::days(39), tool_ev(lid_open, "c.rs"));
        let seq_legacy_old = f.insert_at(old, tool_ev(lid_legacy, "d.rs"));
        let seq_sum_new = f.insert_at(f.now - Duration::days(6), tool_ev(lid_sum, "e.rs"));
        let g_ev = EventPayload::GroupChanged(f.group.clone());
        let sentinel = f.store.append_event(Some(f.group.id), g_ev).unwrap().seq;

        let report = f.prune_default();
        assert_eq!(report.tool_deleted, 2);
        assert_eq!(report.stream_deleted, 0);
        assert_eq!(report.domain_deleted, 0);
        let remaining = f.seqs();
        assert!(!remaining.contains(&seq_sum_old));
        assert!(!remaining.contains(&seq_orphan_old));
        assert_eq!(
            remaining,
            vec![seq_open_old, seq_legacy_old, seq_sum_new, sentinel]
        );
        assert_eq!(
            f.store
                .dashboard(Some(f.group.id))
                .unwrap()
                .operations
                .total_ops,
            2
        );
    }

    #[test]
    fn prunes_old_domain_events_and_preserves_legacy_task_traces() {
        let f = Fixture::new();
        let created = f.now - Duration::days(40);
        let submitted = f.now - Duration::days(39);
        let settled = f.now - Duration::days(38);

        let mut legacy = f.make_task(TaskStatus::Open, created, None, None, created);
        f.store.create_task(&legacy).unwrap();
        legacy.status = TaskStatus::Settled;
        legacy.updated_at = settled;
        f.store.overwrite_task(&legacy).unwrap();
        let mut legacy_sub = legacy.clone();
        legacy_sub.status = TaskStatus::Submitted;
        legacy_sub.updated_at = submitted;
        let s_sub = f.insert_at(submitted, EventPayload::TaskChanged(legacy_sub));
        let s_set = f.insert_at(settled, EventPayload::TaskChanged(legacy));

        let mut modern = f.make_task(TaskStatus::Open, created, None, None, created);
        f.store.create_task(&modern).unwrap();
        modern.status = TaskStatus::Settled;
        modern.submitted_at = Some(submitted);
        modern.settled_at = Some(settled);
        modern.updated_at = settled;
        f.store.overwrite_task(&modern).unwrap();
        let s_mod = f.insert_at(settled, EventPayload::TaskChanged(modern));

        let mut open_legacy = f.make_task(TaskStatus::Open, created, None, None, created);
        f.store.create_task(&open_legacy).unwrap();
        open_legacy.status = TaskStatus::Submitted;
        open_legacy.updated_at = submitted;
        f.store.overwrite_task(&open_legacy).unwrap();
        let s_open_legacy = f.insert_at(submitted, EventPayload::TaskChanged(open_legacy));

        let g_ev = EventPayload::GroupChanged(f.group.clone());
        let old_dom = f.insert_at(f.now - Duration::days(35), g_ev.clone());
        let mid_dom = f.insert_at(f.now - Duration::days(15), g_ev.clone());
        let sentinel = f.store.append_event(Some(f.group.id), g_ev).unwrap().seq;

        let report = f.prune_default();
        assert_eq!(report.domain_deleted, 2);
        let remaining = f.seqs();
        assert!(!remaining.contains(&s_mod));
        assert!(!remaining.contains(&old_dom));
        assert_eq!(
            remaining,
            vec![s_sub, s_set, s_open_legacy, mid_dom, sentinel]
        );
        let dash = f.store.dashboard(Some(f.group.id)).unwrap();
        assert_eq!(dash.efficiency.avg_task_cycle_ms, 2 * 86_400_000);
        assert_eq!(dash.efficiency.avg_exec_ms, 86_400_000);
        assert_eq!(dash.efficiency.avg_settle_lag_ms, 86_400_000);
    }

    #[test]
    fn preserves_max_seq_even_when_older_than_cutoff_and_prunes_append_event_rows() {
        let mut f = Fixture::new();
        let lid = f.issue_lease(1);
        let delta = |s: &str| EventPayload::TurnDelta {
            lease_id: lid,
            delta: s.into(),
        };
        let sole = f.insert_at(f.now - Duration::days(90), delta("sole"));
        assert_eq!(f.prune_default().total(), 0);
        assert_eq!(f.store.latest_event_seq().unwrap(), sole);

        let first = f.store.append_event(Some(f.group.id), delta("r1")).unwrap();
        let second = f.store.append_event(Some(f.group.id), delta("r2")).unwrap();
        let future = f.now + Duration::days(1);
        let report = f.store.prune_events(future, future).unwrap();
        assert_eq!(report.stream_deleted, 2);
        assert_eq!(f.store.latest_event_seq().unwrap(), second.seq);
        assert!(!f.seqs().contains(&first.seq));
        assert_eq!(f.seqs(), vec![second.seq]);
    }
}
