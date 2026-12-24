use crate::store::*;
use rusqlite::{Connection, params};
use time::OffsetDateTime;
use workshop_core::*;

fn active(db: &Connection, id: LeaseId) -> Result<Lease> {
    one(
        db,
        "SELECT data FROM leases WHERE id=? AND active=1",
        [id.to_string()],
    )?
    .ok_or(CoreError::Stale.into())
}

fn reorder_list(mut existing: Vec<Group>, ids: &[GroupId]) -> Vec<Group> {
    let mut ordered = Vec::with_capacity(existing.len());
    for id in ids {
        let Some(pos) = existing.iter().position(|g| g.id == *id) else {
            continue;
        };
        ordered.push(existing.remove(pos));
    }
    ordered.append(&mut existing);
    ordered
}

fn retire(db: &Connection, id: LeaseId) -> Result<()> {
    let mut item = active(db, id)?;
    item.active = false;
    item.ended_at = Some(OffsetDateTime::now_utc());
    db.execute(
        "UPDATE leases SET data=? WHERE id=?",
        params![json(&item)?, id.to_string()],
    )?;
    db.execute(
        "UPDATE agents SET data=json_set(data,'$.active_lease',null) WHERE id=?",
        [item.agent_id.to_string()],
    )?;
    Ok(())
}

impl Store {
    pub fn get_group(&self, id: GroupId) -> Result<Option<Group>> {
        one(
            &self.0,
            "SELECT data FROM groups WHERE id=?",
            [id.to_string()],
        )
    }
    pub fn list_groups(&self) -> Result<Vec<Group>> {
        many(
            &self.0,
            "SELECT data FROM groups ORDER BY COALESCE(json_extract(data,'$.sort_order'), 9223372036854775807) ASC, rowid ASC",
            [],
        )
    }
    pub fn list_child_groups(&self, parent_id: GroupId) -> Result<Vec<Group>> {
        many(
            &self.0,
            "SELECT data FROM groups WHERE json_extract(data,'$.parent_group_id')=? ORDER BY rowid",
            [parent_id.to_string()],
        )
    }
    pub fn has_child_groups(&self, parent_id: GroupId) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM groups WHERE json_extract(data,'$.parent_group_id')=?)",
            [parent_id.to_string()],
            |row| row.get::<_, i64>(0),
        )? != 0)
    }
    pub fn has_active_child_groups(&self, parent_id: GroupId) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM groups WHERE json_extract(data,'$.parent_group_id')=? AND json_extract(data,'$.status') IN ('active','paused','completed'))",
            [parent_id.to_string()],
            |row| row.get::<_, i64>(0),
        )? != 0)
    }
    pub fn reorder_groups(&mut self, ids: &[GroupId]) -> Result<Vec<Group>> {
        self.atomic(|db| {
            let existing: Vec<Group> = many(
                db,
                "SELECT data FROM groups ORDER BY COALESCE(json_extract(data,'$.sort_order'), 9223372036854775807) ASC, rowid ASC",
                [],
            )?;
            let mut ordered = reorder_list(existing, ids);
            for (idx, group) in ordered.iter_mut().enumerate() {
                group.sort_order = Some(idx as i64);
                let id = group.id.to_string();
                db.execute("UPDATE groups SET data=? WHERE id=?", params![json(group)?, id])?;
            }
            Ok(ordered)
        })
    }
    pub fn get_hint_config(&self) -> Result<HintConfig> {
        Ok(one(&self.0, "SELECT data FROM settings WHERE key='hint'", [])?.unwrap_or_default())
    }
    pub fn save_hint_config(&self, cfg: &HintConfig) -> Result<()> {
        changed(self.0.execute(
            "INSERT OR REPLACE INTO settings(key,data) VALUES ('hint',?)",
            [json(cfg)?],
        )?)
    }

    pub fn group_has_open_work(&self, group_id: GroupId) -> Result<bool> {
        let secretary_open = self.get_secretary_config()?.group_id == Some(group_id);
        let queued = !self
            .list_dispatches(Some(DispatchStatus::Queued), Some(group_id), 1)?
            .is_empty();
        let pending = !self
            .list_wake_alarms(Some(group_id), Some(WakeStatus::Pending), 1)?
            .is_empty();
        if secretary_open && (queued || pending) {
            return Ok(true);
        }
        if self.has_active_child_groups(group_id)? {
            return Ok(true);
        }
        let open_task: i64 = self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE group_id=? AND json_extract(data,'$.status') IN ('open','submitted','rejected','repairing'))",
            [group_id.to_string()],
            |r| r.get(0),
        )?;
        if open_task != 0 {
            return Ok(true);
        }
        let open_item: i64 = self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM items WHERE group_id=? AND json_extract(data,'$.lane') IN ('ready','in_progress','in_review'))",
            [group_id.to_string()],
            |r| r.get(0),
        )?;
        if open_item != 0 {
            return Ok(true);
        }
        if self.get_feedback_config()?.group_id == Some(group_id) {
            return self.has_open_signals();
        }
        Ok(false)
    }

    pub fn group_last_activity(&self, group: &Group) -> Result<OffsetDateTime> {
        let mut best = group.created_at;
        if let Some(last) = group.last_hint_at {
            best = best.max(last);
        }
        for turn in self.list_turns(Some(group.id))? {
            best = best.max(turn.started_at);
            if let Some(ended) = turn.ended_at {
                best = best.max(ended);
            }
        }
        for post in self.list_posts(group.id, 0)? {
            best = best.max(post.created_at);
        }
        Ok(best)
    }

    pub fn delete_group(&self, id: GroupId) -> Result<()> {
        changed(
            self.0
                .execute("DELETE FROM groups WHERE id=?", [id.to_string()])?,
        )
    }
    pub fn create_group(&self, item: &Group) -> Result<()> {
        changed(
            self.0
                .execute("INSERT INTO groups(data) VALUES (?)", [json(item)?])?,
        )
    }
    pub fn update_group(&self, item: &Group) -> Result<()> {
        changed(self.0.execute(
            "UPDATE groups SET data=? WHERE id=?",
            params![json(item)?, item.id.to_string()],
        )?)
    }
    pub fn get_template(&self, id: TemplateId) -> Result<Option<Template>> {
        one(
            &self.0,
            "SELECT data FROM templates WHERE id=?",
            [id.to_string()],
        )
    }
    pub fn find_template(&self, name: &str) -> Result<Option<Template>> {
        one(&self.0, "SELECT data FROM templates WHERE name=?", [name])
    }
    pub fn list_templates(&self) -> Result<Vec<Template>> {
        many(&self.0, "SELECT data FROM templates ORDER BY rowid", [])
    }
    pub fn create_template(&self, item: &Template) -> Result<()> {
        changed(
            self.0
                .execute("INSERT INTO templates(data) VALUES (?)", [json(item)?])?,
        )
    }
    pub fn update_template(&self, item: &Template) -> Result<()> {
        changed(self.0.execute(
            "UPDATE templates SET data=? WHERE id=?",
            params![json(item)?, item.id.to_string()],
        )?)
    }
    pub fn delete_template(&self, id: TemplateId) -> Result<()> {
        changed(
            self.0
                .execute("DELETE FROM templates WHERE id=?", [id.to_string()])?,
        )
    }

    pub fn get_provider(&self, id: ProviderId) -> Result<Option<Provider>> {
        one(
            &self.0,
            "SELECT data FROM providers WHERE id=?",
            [id.to_string()],
        )
    }
    pub fn find_provider(&self, name: &str) -> Result<Option<Provider>> {
        one(&self.0, "SELECT data FROM providers WHERE name=?", [name])
    }
    pub fn list_providers(&self) -> Result<Vec<Provider>> {
        many(&self.0, "SELECT data FROM providers ORDER BY rowid", [])
    }
    pub fn create_provider(&self, item: &Provider) -> Result<()> {
        changed(
            self.0
                .execute("INSERT INTO providers(data) VALUES (?)", [json(item)?])?,
        )
    }
    pub fn update_provider(&self, item: &Provider) -> Result<()> {
        changed(self.0.execute(
            "UPDATE providers SET data=? WHERE id=?",
            params![json(item)?, item.id.to_string()],
        )?)
    }
    pub fn delete_provider(&self, id: ProviderId) -> Result<()> {
        changed(
            self.0
                .execute("DELETE FROM providers WHERE id=?", [id.to_string()])?,
        )
    }

    pub fn templates_using_provider(&self, id: ProviderId) -> Result<Vec<Template>> {
        many(
            &self.0,
            "SELECT data FROM templates WHERE json_extract(data,'$.provider_id')=? ORDER BY rowid",
            [id.to_string()],
        )
    }

    pub fn get_agent(&self, id: AgentId) -> Result<Option<Agent>> {
        one(
            &self.0,
            "SELECT data FROM agents WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn list_agents(&self, id: GroupId) -> Result<Vec<Agent>> {
        many(
            &self.0,
            "SELECT data FROM agents WHERE group_id=? ORDER BY rowid",
            [id.to_string()],
        )
    }

    pub fn all_agents(&self) -> Result<Vec<Agent>> {
        many(&self.0, "SELECT data FROM agents ORDER BY rowid", [])
    }

    pub fn delete_agent(&self, id: AgentId) -> Result<()> {
        changed(
            self.0
                .execute("DELETE FROM agents WHERE id=?", [id.to_string()])?,
        )
    }

    pub fn create_agent(&self, item: &Agent) -> Result<()> {
        if item.active_lease.is_some() {
            return Err(Error::Conflict);
        }
        changed(
            self.0
                .execute("INSERT INTO agents(data) VALUES (?)", [json(item)?])?,
        )
    }

    pub fn update_agent(&self, item: &Agent) -> Result<()> {
        changed(self.0.execute(
            "UPDATE agents SET data=?1 WHERE id=?2 AND group_id=?3
             AND json_extract(data,'$.active_lease') IS json_extract(?1,'$.active_lease')",
            params![json(item)?, item.id.to_string(), item.group_id.to_string()],
        )?)
    }

    pub fn get_lease(&self, id: LeaseId) -> Result<Option<Lease>> {
        one(
            &self.0,
            "SELECT data FROM leases WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn list_leases(&self, id: GroupId) -> Result<Vec<Lease>> {
        many(
            &self.0,
            "SELECT data FROM leases WHERE group_id=? ORDER BY rowid",
            [id.to_string()],
        )
    }

    pub fn issue_lease(&mut self, mut item: Lease) -> Result<Lease> {
        self.atomic(|db| {
            if item.token_hash.is_empty() {
                return Err(Error::Conflict);
            }
            let agent = item.agent_id.to_string();
            let counter: String = read_counter(db, &agent)?;
            item.generation = counter
                .parse::<u64>()
                .ok()
                .and_then(|v| v.checked_add(1))
                .ok_or(CoreError::Overflow)?;
            if let Some(old) = one::<Lease>(
                db,
                "SELECT data FROM leases WHERE agent_id=? AND active=1",
                [&agent],
            )? {
                retire(db, old.id)?;
            }
            item.active = true;
            item.started_at = OffsetDateTime::now_utc();
            item.ended_at = None;
            db.execute("INSERT INTO leases(data) VALUES (?)", [json(&item)?])?;
            db.execute(
                "UPDATE agents SET data=json_set(data,'$.active_lease',?),counter=? WHERE id=?",
                params![item.id.to_string(), item.generation.to_string(), agent],
            )?;
            Ok(item)
        })
    }

    pub fn verify_lease_token(&self, id: LeaseId, hash: &str) -> Result<Lease> {
        let item = active(&self.0, id)?;
        if item.token_hash != hash || hash.is_empty() {
            return Err(CoreError::Stale.into());
        }
        Ok(item)
    }

    pub fn update_lease(&mut self, item: &Lease) -> Result<()> {
        self.atomic(|db| {
            let mut old = active(db, item.id)?;
            old.thread_ref = item.thread_ref.clone();
            if old != *item {
                return Err(Error::Conflict);
            }
            changed(db.execute(
                "UPDATE leases SET data=? WHERE id=?",
                params![json(item)?, item.id.to_string()],
            )?)
        })
    }

    pub fn deactivate_lease(&mut self, id: LeaseId) -> Result<()> {
        self.atomic(|db| retire(db, id))
    }

    pub fn delete_lease(&mut self, id: LeaseId) -> Result<()> {
        self.atomic(|db| {
            let item: Lease = one(db, "SELECT data FROM leases WHERE id=?", [id.to_string()])?
                .ok_or(Error::Conflict)?;
            if item.active {
                retire(db, id)?;
            }
            changed(db.execute("DELETE FROM leases WHERE id=?", [id.to_string()])?)
        })
    }

    pub fn get_task(&self, id: TaskId) -> Result<Option<Task>> {
        one(
            &self.0,
            "SELECT data FROM tasks WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn list_tasks(&self, id: GroupId) -> Result<Vec<Task>> {
        many(
            &self.0,
            "SELECT data FROM tasks WHERE group_id=? ORDER BY rowid",
            [id.to_string()],
        )
    }

    pub fn all_tasks(&self) -> Result<Vec<Task>> {
        many(&self.0, "SELECT data FROM tasks ORDER BY rowid", [])
    }

    pub fn delete_task(&self, id: TaskId) -> Result<()> {
        changed(
            self.0
                .execute("DELETE FROM tasks WHERE id=?", [id.to_string()])?,
        )
    }

    pub fn create_task(&self, item: &Task) -> Result<()> {
        if item.status != TaskStatus::Open || item.repair_count != 0 {
            return Err(Error::Conflict);
        }
        changed(
            self.0
                .execute("INSERT INTO tasks(data) VALUES (?)", [json(item)?])?,
        )
    }

    pub fn update_task(&self, item: &Task) -> Result<()> {
        changed(self.0.execute(
            "UPDATE tasks SET data=?1 WHERE id=?2 AND group_id=?3
             AND json_extract(data,'$.status')=json_extract(?1,'$.status')
             AND json_extract(data,'$.repair_count')=json_extract(?1,'$.repair_count')
             AND json_extract(data,'$.repair_budget')=json_extract(?1,'$.repair_budget')
             AND json_extract(data,'$.updated_at')=json_extract(?1,'$.updated_at')",
            params![json(item)?, item.id.to_string(), item.group_id.to_string()],
        )?)
    }

    pub fn progress_task(&self, item: &Task, expected: OffsetDateTime) -> Result<()> {
        #[derive(serde::Serialize)]
        struct Stamp(#[serde(with = "time::serde::rfc3339")] OffsetDateTime);
        let prev = serde_json::to_value(Stamp(expected))?;
        changed(self.0.execute(
            "UPDATE tasks SET data=?1 WHERE id=?2 AND group_id=?3
             AND json_extract(data,'$.status')=json_extract(?1,'$.status')
             AND json_extract(data,'$.repair_count')=json_extract(?1,'$.repair_count')
             AND json_extract(data,'$.repair_budget')=json_extract(?1,'$.repair_budget')
             AND json_extract(data,'$.updated_at')=?4",
            params![
                json(item)?,
                item.id.to_string(),
                item.group_id.to_string(),
                prev.as_str().unwrap_or_default(),
            ],
        )?)
    }

    pub fn reopen_task(&self, task: &Task) -> Result<()> {
        let sql = "UPDATE tasks SET data=?1 WHERE id=?2 AND group_id=?3 AND json_extract(data,'$.status') IN ('verified','settled') AND json_extract(?1,'$.status')='open'";
        changed(self.0.execute(
            sql,
            params![json(task)?, task.id.to_string(), task.group_id.to_string()],
        )?)
    }

    pub fn transition_task(
        &mut self,
        id: TaskId,
        next: TaskStatus,
        lease_id: LeaseId,
        generation: u64,
    ) -> Result<Task> {
        self.atomic(|db| {
            let mut item: Task = one(db, "SELECT data FROM tasks WHERE id=?", [id.to_string()])?
                .ok_or(Error::Conflict)?;
            item.transition(next, &active(db, lease_id)?, generation)?;
            db.execute(
                "UPDATE tasks SET data=? WHERE id=?",
                params![json(&item)?, id.to_string()],
            )?;
            Ok(item)
        })
    }
}

fn read_counter(db: &rusqlite::Connection, agent: &str) -> Result<String> {
    Ok(
        db.query_row("SELECT counter FROM agents WHERE id=?", [agent], |r| {
            r.get(0)
        })?,
    )
}

pub(crate) fn migrate(tx: &Connection) -> rusqlite::Result<()> {
    intake::migrate(tx)?;
    timer::schema::migrate(tx)?;
    alert::schema::migrate(tx)
}

pub mod alert;
mod charter;
mod inspect;
pub mod intake;
mod interact;
pub(crate) mod people;
pub(crate) mod secretary;
pub(crate) mod template;
pub(crate) mod timer;
