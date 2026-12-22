use crate::store::*;
use rusqlite::{OptionalExtension, Row, params};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::*;

fn fmt_time(value: OffsetDateTime) -> String {
    value.format(&Rfc3339).unwrap_or_default()
}

fn parse_time(raw: &str) -> rusqlite::Result<OffsetDateTime> {
    OffsetDateTime::parse(raw, &Rfc3339).map_err(|_| rusqlite::Error::InvalidQuery)
}

fn parse_opt_id<T: std::str::FromStr>(raw: Option<String>) -> rusqlite::Result<Option<T>> {
    raw.map(|s| s.parse::<T>().map_err(|_| rusqlite::Error::InvalidQuery))
        .transpose()
}

fn read_inspection(row: &Row<'_>) -> rusqlite::Result<GroupInspection> {
    let group_raw: String = row.get(1)?;
    let group_id = group_raw
        .parse::<GroupId>()
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    let started_raw: String = row.get(7)?;
    let ended_raw: Option<String> = row.get(8)?;
    Ok(GroupInspection {
        id: row.get(0)?,
        group_id,
        trigger: row.get(2)?,
        status: row.get(3)?,
        inspector_agent_id: parse_opt_id(row.get(4)?)?,
        material_id: parse_opt_id(row.get(5)?)?,
        summary: row.get(6)?,
        started_at: parse_time(&started_raw)?,
        ended_at: ended_raw.as_deref().map(parse_time).transpose()?,
    })
}

const COLS: &str =
    "id,group_id,trigger,status,inspector_agent_id,material_id,summary,started_at,ended_at";

impl Store {
    pub fn list_groups_by_label(&self, label: &str) -> Result<Vec<Group>> {
        let key = label.trim().to_ascii_lowercase();
        Ok(self
            .list_groups()?
            .into_iter()
            .filter(|g| g.has_label(&key))
            .collect())
    }

    pub fn create_inspection(&self, item: &GroupInspection) -> Result<()> {
        changed(self.0.execute(
            "INSERT INTO group_inspections(id,group_id,trigger,status,inspector_agent_id,material_id,summary,started_at,ended_at) VALUES (?,?,?,?,?,?,?,?,?)",
            params![
                item.id,
                item.group_id.to_string(),
                item.trigger,
                item.status,
                item.inspector_agent_id.map(|id| id.to_string()),
                item.material_id.map(|id| id.to_string()),
                item.summary,
                fmt_time(item.started_at),
                item.ended_at.map(fmt_time),
            ],
        )?)
    }

    pub fn update_inspection(&self, item: &GroupInspection) -> Result<()> {
        changed(self.0.execute(
            "UPDATE group_inspections SET status=?,inspector_agent_id=?,material_id=?,summary=?,ended_at=? WHERE id=?",
            params![
                item.status,
                item.inspector_agent_id.map(|id| id.to_string()),
                item.material_id.map(|id| id.to_string()),
                item.summary,
                item.ended_at.map(fmt_time),
                item.id,
            ],
        )?)
    }

    pub fn get_inspection(&self, id: &str) -> Result<Option<GroupInspection>> {
        let sql = format!("SELECT {COLS} FROM group_inspections WHERE id=?");
        Ok(self.0.query_row(&sql, [id], read_inspection).optional()?)
    }

    pub fn find_running_inspection_by_agent(
        &self,
        agent_id: AgentId,
    ) -> Result<Option<GroupInspection>> {
        let sql = format!(
            "SELECT {COLS} FROM group_inspections WHERE inspector_agent_id=? AND status='running' ORDER BY rowid DESC LIMIT 1"
        );
        Ok(self
            .0
            .query_row(&sql, [agent_id.to_string()], read_inspection)
            .optional()?)
    }

    pub fn list_running_inspections(&self) -> Result<Vec<GroupInspection>> {
        let sql = format!(
            "SELECT {COLS} FROM group_inspections WHERE status='running' ORDER BY started_at DESC, rowid DESC"
        );
        let mut stmt = self.0.prepare(&sql)?;
        let rows = stmt.query_map([], read_inspection)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn latest_inspection(&self, group_id: GroupId) -> Result<Option<GroupInspection>> {
        let sql = format!(
            "SELECT {COLS} FROM group_inspections WHERE group_id=? ORDER BY started_at DESC, rowid DESC LIMIT 1"
        );
        Ok(self
            .0
            .query_row(&sql, [group_id.to_string()], read_inspection)
            .optional()?)
    }

    pub fn list_recent_inspections(&self, limit: usize) -> Result<Vec<GroupInspection>> {
        let cap = limit.clamp(1, 200) as i64;
        let sql = format!(
            "SELECT {COLS} FROM group_inspections ORDER BY started_at DESC, rowid DESC LIMIT ?"
        );
        let mut stmt = self.0.prepare(&sql)?;
        let rows = stmt.query_map([cap], read_inspection)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn has_running_inspection(&self, group_id: GroupId) -> Result<bool> {
        let exists: i64 = self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM group_inspections WHERE group_id=? AND status='running')",
            [group_id.to_string()],
            |r| r.get(0),
        )?;
        Ok(exists != 0)
    }

    pub fn has_activity_since(&self, group_id: GroupId, since: OffsetDateTime) -> Result<bool> {
        let gid = group_id.to_string();
        let mut turn_stmt = self
            .0
            .prepare("SELECT ended_at FROM turns WHERE group_id=? AND ended_at IS NOT NULL")?;
        let turns = turn_stmt.query_map([&gid], |r| r.get::<_, String>(0))?;
        for row in turns {
            if let Ok(ts) = OffsetDateTime::parse(&row?, &Rfc3339)
                && ts > since
            {
                return Ok(true);
            }
        }
        let mut task_stmt = self
            .0
            .prepare("SELECT json_extract(data,'$.updated_at') FROM tasks WHERE group_id=?")?;
        let tasks = task_stmt.query_map([&gid], |r| r.get::<_, Option<String>>(0))?;
        for row in tasks {
            if let Some(raw) = row?
                && let Ok(ts) = OffsetDateTime::parse(&raw, &Rfc3339)
                && ts > since
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
