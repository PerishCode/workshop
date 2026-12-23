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
        crate::group::secretary::migrate(&db)?;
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

#[cfg(test)]
mod tests {
    use super::Store;
    use time::OffsetDateTime;
    use workshop_core::{
        Agent, AgentId, Effort, Group, GroupId, GroupStatus, HarnessKind, Lease, LeaseId,
        SYSTEM_LEADER, TaskId, Tier, TokenUsage, Turn, TurnId, TurnOrigin, TurnState,
    };

    #[test]
    fn turn_trigger_task_id_migrates_and_persists_in_column() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Store::open(dir.path().join("state")).unwrap();
        let version: i64 =
            db.0.query_row("PRAGMA user_version", [], |r| r.get(0))
                .unwrap();
        assert_eq!(version, 23);
        let now = OffsetDateTime::now_utc();
        let group = Group {
            id: GroupId::new(),
            parent_group_id: None,
            title: "Trigger".into(),
            goal: None,
            scope: None,
            bylaws_rev: 0,
            labels: Vec::new(),
            leader_agent_id: None,
            status: GroupStatus::Active,
            sort_order: None,
            retired_at: None,
            retire_reason: None,
            hint_muted: false,
            hint_until_human: false,
            hint_snoozed_until: None,
            hint_interval_mins: None,
            hint_consecutive: 0,
            last_hint_at: None,
            created_at: now,
            updated_at: now,
        };
        db.create_group(&group).unwrap();
        let agent = Agent {
            id: AgentId::new(),
            group_id: group.id,
            template_id: None,
            provider_id: None,
            name: "Lead".into(),
            tags: vec![SYSTEM_LEADER.into()],
            harness: HarnessKind::Codex,
            tier: Tier::Heavy,
            model: "m".into(),
            effort: Effort::High,
            context: None,
            cwd: None,
            repo_root: None,
            base_branch: None,
            worktree_path: None,
            branch: None,
            active_lease: None,
            turn_state: TurnState::Completed,
            created_at: now,
            retired_at: None,
            retire_reason: None,
        };
        db.create_agent(&agent).unwrap();
        let lease = Lease {
            id: LeaseId::new(),
            agent_id: agent.id,
            group_id: group.id,
            generation: 1,
            harness: HarnessKind::Codex,
            model: "m".into(),
            token_hash: "h".into(),
            thread_ref: None,
            charter_rev: 0,
            bylaws_rev: 0,
            active: true,
            started_at: now,
            ended_at: None,
        };
        db.issue_lease(lease.clone()).unwrap();
        let tid = TaskId::new();
        let turn = Turn {
            id: TurnId::new(),
            group_id: group.id,
            agent_id: agent.id,
            lease_id: lease.id,
            template_id: None,
            harness: HarnessKind::Codex,
            model: "m".into(),
            state: TurnState::Completed,
            origin: TurnOrigin::Task,
            source_label: Some("task".into()),
            source_ref: Some(format!("task:{tid}")),
            trigger_task_id: Some(tid),
            prompt: String::new(),
            steers: Vec::new(),
            output: String::new(),
            tools: Vec::new(),
            tool_outputs: Vec::new(),
            tool_count: 0,
            stdout_bytes: 0,
            usage: TokenUsage::default(),
            started_at: now,
            ended_at: Some(now),
            ops_summary: None,
            error: None,
        };
        db.create_turn(&turn).unwrap();
        let col: Option<String> =
            db.0.query_row(
                "SELECT trigger_task_id FROM turns WHERE id=?",
                [turn.id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(col.as_deref(), Some(tid.to_string().as_str()));
        crate::dashboard::migrate_turns(&db.0).unwrap();
        assert_eq!(
            db.list_turns(Some(group.id)).unwrap()[0].trigger_task_id,
            Some(tid)
        );
    }
}
