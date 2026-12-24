use crate::store::*;
use rusqlite::params;
use time::{OffsetDateTime, UtcOffset, format_description::FormatItem, macros::format_description};
use workshop_core::{AgentId, GroupId, Timer, TimerId, TimerStatus};

pub(crate) mod schema;

const SORT_RFC3339: &[FormatItem<'_>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:9]Z");

fn format_fire_at(at: OffsetDateTime) -> String {
    at.to_offset(UtcOffset::UTC)
        .format(SORT_RFC3339)
        .unwrap_or_default()
}

fn expire_rows(
    db: &rusqlite::Connection,
    sql: &str,
    key: &str,
    now: OffsetDateTime,
) -> Result<usize> {
    let rows: Vec<Timer> = many(db, sql, [key])?;
    let mut updated = 0usize;
    for mut timer in rows {
        if !timer.status.is_active() {
            continue;
        }
        timer.status = TimerStatus::Expired;
        timer.updated_at = now;
        changed(db.execute(
            "UPDATE timers SET status=?, next_fire_at=?, data=? WHERE id=?",
            params![
                timer.status.slug(),
                format_fire_at(timer.next_fire_at),
                json(&timer)?,
                timer.id.to_string(),
            ],
        )?)?;
        updated += 1;
    }
    Ok(updated)
}

impl Store {
    pub fn create_timer(&self, timer: &Timer) -> Result<()> {
        changed(self.0.execute(
            "INSERT INTO timers(id, group_id, target_agent_id, status, next_fire_at, data) VALUES (?, ?, ?, ?, ?, ?)",
            params![
                timer.id.to_string(),
                timer.group_id.to_string(),
                timer.target_agent_id.to_string(),
                timer.status.slug(),
                format_fire_at(timer.next_fire_at),
                json(timer)?,
            ],
        )?)
    }

    pub fn update_timer(&self, timer: &Timer) -> Result<()> {
        changed(self.0.execute(
            "UPDATE timers SET status=?, next_fire_at=?, data=? WHERE id=?",
            params![
                timer.status.slug(),
                format_fire_at(timer.next_fire_at),
                json(timer)?,
                timer.id.to_string(),
            ],
        )?)
    }

    pub fn get_timer(&self, id: TimerId) -> Result<Option<Timer>> {
        one(
            &self.0,
            "SELECT data FROM timers WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn count_active_timers(&self, group_id: GroupId) -> Result<usize> {
        let count: i64 = self.0.query_row(
            "SELECT COUNT(*) FROM timers WHERE group_id=? AND status='active'",
            [group_id.to_string()],
            |r| r.get(0),
        )?;
        Ok(count.max(0) as usize)
    }

    pub fn list_timers(
        &self,
        group_id: Option<GroupId>,
        include_inactive: bool,
        limit: usize,
    ) -> Result<Vec<Timer>> {
        let lim = limit.clamp(1, 500) as i64;
        match (group_id, include_inactive) {
            (Some(gid), true) => many(
                &self.0,
                "SELECT data FROM timers WHERE group_id=? ORDER BY next_fire_at ASC LIMIT ?",
                params![gid.to_string(), lim],
            ),
            (Some(gid), false) => many(
                &self.0,
                "SELECT data FROM timers WHERE group_id=? AND status='active' ORDER BY next_fire_at ASC LIMIT ?",
                params![gid.to_string(), lim],
            ),
            (None, true) => many(
                &self.0,
                "SELECT data FROM timers ORDER BY next_fire_at ASC LIMIT ?",
                [lim],
            ),
            (None, false) => many(
                &self.0,
                "SELECT data FROM timers WHERE status='active' ORDER BY next_fire_at ASC LIMIT ?",
                [lim],
            ),
        }
    }

    pub fn list_due_timers(&self, now: OffsetDateTime, limit: usize) -> Result<Vec<Timer>> {
        let lim = limit.clamp(1, 500) as i64;
        let cutoff = format_fire_at(now);
        many(
            &self.0,
            "SELECT data FROM timers WHERE status='active' AND next_fire_at<=? ORDER BY next_fire_at ASC LIMIT ?",
            params![cutoff, lim],
        )
    }

    pub fn expire_timers_for_group(&self, group_id: GroupId, now: OffsetDateTime) -> Result<usize> {
        expire_rows(
            &self.0,
            "SELECT data FROM timers WHERE group_id=? AND status='active'",
            &group_id.to_string(),
            now,
        )
    }

    pub fn expire_timers_for_agent(&self, agent_id: AgentId, now: OffsetDateTime) -> Result<usize> {
        expire_rows(
            &self.0,
            "SELECT data FROM timers WHERE target_agent_id=? AND status='active'",
            &agent_id.to_string(),
            now,
        )
    }
}

#[cfg(test)]
mod tests;
