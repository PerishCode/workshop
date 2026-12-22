use crate::store::*;
use rusqlite::params;
use time::OffsetDateTime;
use workshop_core::*;

impl Store {
    pub fn get_secretary_config(&self) -> Result<SecretaryConfig> {
        Ok(one(
            &self.0,
            "SELECT data FROM settings WHERE key='secretary_config'",
            [],
        )?
        .unwrap_or_default())
    }

    pub fn save_secretary_config(&self, config: &SecretaryConfig) -> Result<()> {
        changed(self.0.execute(
            "INSERT OR REPLACE INTO settings(key,data) VALUES ('secretary_config',?)",
            [json(config)?],
        )?)
    }

    pub fn create_dispatch(&self, item: &Dispatch) -> Result<()> {
        changed(
            self.0
                .execute("INSERT INTO dispatches(data) VALUES (?)", [json(item)?])?,
        )
    }

    pub fn get_dispatch(&self, id: DispatchId) -> Result<Option<Dispatch>> {
        one(
            &self.0,
            "SELECT data FROM dispatches WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn update_dispatch(&self, item: &Dispatch) -> Result<()> {
        changed(self.0.execute(
            "UPDATE dispatches SET data=? WHERE id=?",
            params![json(item)?, item.id.to_string()],
        )?)
    }

    pub fn list_dispatches(
        &self,
        status: Option<DispatchStatus>,
        target_group_id: Option<GroupId>,
        limit: usize,
    ) -> Result<Vec<Dispatch>> {
        let cap = limit.clamp(1, 200) as i64;
        let mut sql = String::from("SELECT data FROM dispatches WHERE 1=1");
        if status.is_some() {
            sql.push_str(" AND status=?");
        }
        if target_group_id.is_some() {
            sql.push_str(" AND target_group_id=?");
        }
        sql.push_str(" ORDER BY rowid DESC LIMIT ?");
        let mut values: Vec<String> = Vec::new();
        if let Some(value) = status {
            values.push(serde_json::to_value(value)?.as_str().unwrap().to_string());
        }
        if let Some(value) = target_group_id {
            values.push(value.to_string());
        }
        values.push(cap.to_string());
        many(&self.0, &sql, rusqlite::params_from_iter(values))
    }

    pub fn create_wake_alarm(&self, item: &WakeAlarm) -> Result<()> {
        changed(
            self.0
                .execute("INSERT INTO wake_alarms(data) VALUES (?)", [json(item)?])?,
        )
    }

    pub fn get_wake_alarm(&self, id: WakeId) -> Result<Option<WakeAlarm>> {
        one(
            &self.0,
            "SELECT data FROM wake_alarms WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn update_wake_alarm(&self, item: &WakeAlarm) -> Result<()> {
        changed(self.0.execute(
            "UPDATE wake_alarms SET data=? WHERE id=?",
            params![json(item)?, item.id.to_string()],
        )?)
    }

    pub fn list_wake_alarms(
        &self,
        group_id: Option<GroupId>,
        status: Option<WakeStatus>,
        limit: usize,
    ) -> Result<Vec<WakeAlarm>> {
        let cap = limit.clamp(1, 200) as i64;
        let mut sql = String::from("SELECT data FROM wake_alarms WHERE 1=1");
        if group_id.is_some() {
            sql.push_str(" AND group_id=?");
        }
        if status.is_some() {
            sql.push_str(" AND status=?");
        }
        sql.push_str(" ORDER BY json_extract(data,'$.wake_at') ASC LIMIT ?");
        let mut values: Vec<String> = Vec::new();
        if let Some(value) = group_id {
            values.push(value.to_string());
        }
        if let Some(value) = status {
            values.push(serde_json::to_value(value)?.as_str().unwrap().to_string());
        }
        values.push(cap.to_string());
        many(&self.0, &sql, rusqlite::params_from_iter(values))
    }

    pub fn group_last_human_at(&self, group_id: GroupId) -> Result<Option<OffsetDateTime>> {
        let turns: Option<String> = self.0.query_row("SELECT max(json_extract(data,'$.started_at')) FROM turns WHERE group_id=? AND json_extract(data,'$.origin')='human'", [group_id.to_string()], |r| r.get(0))?;
        let posts: Option<String> = self.0.query_row("SELECT max(json_extract(data,'$.created_at')) FROM posts WHERE group_id=? AND json_extract(data,'$.origin')='human'", [group_id.to_string()], |r| r.get(0))?;
        Ok([turns, posts]
            .into_iter()
            .flatten()
            .filter_map(|v| {
                time::OffsetDateTime::parse(&v, &time::format_description::well_known::Rfc3339).ok()
            })
            .max())
    }
}
