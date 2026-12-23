use crate::store::*;
use rusqlite::{Connection, params_from_iter, types::Value};
use serde::de::DeserializeOwned;
use workshop_core::*;

struct Spec {
    table: &'static str,
    cursor: &'static str,
    filter: String,
    args: Vec<Value>,
}

fn has_match(db: &Connection, spec: &Spec, clause: &str, extra: Option<i64>) -> Result<bool> {
    let mut args = spec.args.clone();
    let sql = if let Some(val) = extra {
        args.push(Value::Integer(val));
        format!(
            "SELECT EXISTS(SELECT 1 FROM {} WHERE {} AND {})",
            spec.table, spec.filter, clause
        )
    } else {
        format!(
            "SELECT EXISTS(SELECT 1 FROM {} WHERE {})",
            spec.table, spec.filter
        )
    };
    Ok(db.query_row(&sql, params_from_iter(args.iter()), |r| r.get::<_, i64>(0))? != 0)
}

fn fetch_rows<T: DeserializeOwned>(
    db: &Connection,
    spec: &Spec,
    clause: Option<&str>,
    extra: Option<i64>,
    desc: bool,
    limit: usize,
) -> Result<Vec<(i64, T)>> {
    let mut args = spec.args.clone();
    if let Some(val) = extra {
        args.push(Value::Integer(val));
    }
    args.push(Value::Integer(limit as i64));
    let dir = if desc { "DESC" } else { "ASC" };
    let cond = match clause {
        Some(c) => format!("{} AND {}", spec.filter, c),
        None => spec.filter.clone(),
    };
    let sql = format!(
        "SELECT {}, data FROM {} WHERE {} ORDER BY {} {} LIMIT ?",
        spec.cursor, spec.table, cond, spec.cursor, dir
    );
    let mut stmt = db.prepare(&sql)?;
    let rows = stmt
        .query_map(params_from_iter(args.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?
        .map(|row| {
            let (cursor, raw) = row?;
            Ok((cursor, serde_json::from_str::<T>(&raw)?))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(rows)
}

fn paginate<T: DeserializeOwned>(
    db: &Connection,
    spec: Spec,
    before: Option<i64>,
    after: Option<i64>,
    limit: usize,
) -> Result<Page<T>> {
    let capped = limit.min(1000);
    if capped == 0 {
        let (has_older, has_newer) = match (before, after) {
            (Some(c), _) => (
                has_match(db, &spec, &format!("{}<?", spec.cursor), Some(c))?,
                has_match(db, &spec, &format!("{}>=?", spec.cursor), Some(c))?,
            ),
            (None, Some(c)) => (
                has_match(db, &spec, &format!("{}<=?", spec.cursor), Some(c))?,
                has_match(db, &spec, &format!("{}>?", spec.cursor), Some(c))?,
            ),
            (None, None) => (has_match(db, &spec, "", None)?, false),
        };
        return Ok(Page {
            items: Vec::new(),
            has_older,
            has_newer,
            oldest_cursor: None,
            newest_cursor: None,
        });
    }
    if let Some(c) = after {
        let mut rows = fetch_rows::<T>(
            db,
            &spec,
            Some(&format!("{}>?", spec.cursor)),
            Some(c),
            false,
            capped + 1,
        )?;
        let has_newer = rows.len() > capped;
        if has_newer {
            rows.truncate(capped);
        }
        let oldest_cursor = rows.first().map(|r| r.0);
        let newest_cursor = rows.last().map(|r| r.0);
        let has_older = match oldest_cursor {
            Some(first) => has_match(db, &spec, &format!("{}<?", spec.cursor), Some(first))?,
            None => has_match(db, &spec, &format!("{}<=?", spec.cursor), Some(c))?,
        };
        let items = rows.into_iter().map(|(_, item)| item).collect();
        return Ok(Page {
            items,
            has_older,
            has_newer,
            oldest_cursor,
            newest_cursor,
        });
    }
    let clause = before.map(|_| format!("{}<?", spec.cursor));
    let mut rows = fetch_rows::<T>(db, &spec, clause.as_deref(), before, true, capped + 1)?;
    let has_older = rows.len() > capped;
    if has_older {
        rows.truncate(capped);
    }
    rows.reverse();
    let oldest_cursor = rows.first().map(|r| r.0);
    let newest_cursor = rows.last().map(|r| r.0);
    let has_newer = match (before, newest_cursor) {
        (Some(_), Some(last)) => has_match(db, &spec, &format!("{}>?", spec.cursor), Some(last))?,
        (Some(c), None) => has_match(db, &spec, &format!("{}>=?", spec.cursor), Some(c))?,
        (None, _) => false,
    };
    let items = rows.into_iter().map(|(_, item)| item).collect();
    Ok(Page {
        items,
        has_older,
        has_newer,
        oldest_cursor,
        newest_cursor,
    })
}

impl Store {
    pub fn get_turn(&self, id: TurnId) -> Result<Option<Turn>> {
        one(
            &self.0,
            "SELECT data FROM turns WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn list_turns_page(
        &self,
        group_id: GroupId,
        agent_id: Option<AgentId>,
        before: Option<i64>,
        after: Option<i64>,
        limit: usize,
    ) -> Result<Page<Turn>> {
        let mut args = vec![Value::Text(group_id.to_string())];
        let filter = match agent_id {
            Some(aid) => {
                args.push(Value::Text(aid.to_string()));
                "group_id=? AND agent_id=?".into()
            }
            None => "group_id=?".into(),
        };
        let spec = Spec {
            table: "turns",
            cursor: "rowid",
            filter,
            args,
        };
        paginate(&self.0, spec, before, after, limit)
    }

    pub fn list_posts_page(
        &self,
        group_id: GroupId,
        before: Option<i64>,
        after: Option<i64>,
        limit: usize,
    ) -> Result<Page<Post>> {
        let spec = Spec {
            table: "posts",
            cursor: "seq",
            filter: "group_id=?".into(),
            args: vec![Value::Text(group_id.to_string())],
        };
        paginate(&self.0, spec, before, after, limit)
    }

    pub fn list_posts_search(
        &self,
        group_id: GroupId,
        before: Option<i64>,
        after: Option<i64>,
        needle: Option<&str>,
        limit: usize,
    ) -> Result<Page<Post>> {
        let mut args = vec![Value::Text(group_id.to_string())];
        let filter = match needle.map(str::trim).filter(|s| !s.is_empty()) {
            Some(term) => {
                let pattern = format!("%{}%", term.to_lowercase());
                args.push(Value::Text(pattern.clone()));
                args.push(Value::Text(pattern.clone()));
                args.push(Value::Text(pattern));
                "group_id=? AND (lower(coalesce(json_extract(data,'$.body'),'')) LIKE ? OR lower(coalesce(json_extract(data,'$.author_label'),'')) LIKE ? OR lower(coalesce(json_extract(data,'$.system_event'),'')) LIKE ?)".into()
            }
            None => "group_id=?".into(),
        };
        let spec = Spec {
            table: "posts",
            cursor: "seq",
            filter,
            args,
        };
        paginate(&self.0, spec, before, after, limit)
    }

    pub fn resolve_post_seq(&self, group_id: GroupId, post_id: PostId) -> Result<Option<i64>> {
        let mut stmt = self
            .0
            .prepare("SELECT seq FROM posts WHERE group_id=? AND id=?")?;
        let mut rows = stmt.query_map(
            rusqlite::params![group_id.to_string(), post_id.to_string()],
            |r| r.get::<_, i64>(0),
        )?;
        match rows.next() {
            Some(Ok(seq)) => Ok(Some(seq)),
            Some(Err(err)) => Err(err.into()),
            None => Ok(None),
        }
    }

    pub fn last_turn_times(
        &self,
        group_id: GroupId,
    ) -> Result<std::collections::HashMap<AgentId, time::OffsetDateTime>> {
        let mut stmt = self.0.prepare(
            "SELECT agent_id, MAX(coalesce(ended_at, json_extract(data,'$.started_at'))) FROM turns WHERE group_id=? GROUP BY agent_id",
        )?;
        let rows = stmt.query_map([group_id.to_string()], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        })?;
        let mut out = std::collections::HashMap::new();
        let fmt = &time::format_description::well_known::Rfc3339;
        for row in rows {
            let (raw_id, raw_ts) = row?;
            let Some(ts_str) = raw_ts else { continue };
            let (Ok(aid), Ok(ts)) = (
                raw_id.parse::<AgentId>(),
                time::OffsetDateTime::parse(&ts_str, fmt),
            ) else {
                continue;
            };
            out.insert(aid, ts);
        }
        Ok(out)
    }

    pub fn settle_verified_task(&self, id: TaskId, now: time::OffsetDateTime) -> Result<Task> {
        let mut stmt = self.0.prepare("SELECT data FROM tasks WHERE id=?")?;
        let raw: String = stmt
            .query_row([id.to_string()], |r| r.get(0))
            .map_err(|_| Error::Conflict)?;
        let mut task: Task = serde_json::from_str(&raw)?;
        if task.status != TaskStatus::Verified {
            return Err(Error::Conflict);
        }
        task.status = TaskStatus::Settled;
        task.phase = TaskPhase::Done;
        task.progress = Some(100);
        task.started_at.get_or_insert(now);
        task.settled_at.get_or_insert(now);
        task.updated_at = now;
        let payload = serde_json::to_string(&task)?;
        let updated = self.0.execute(
            "UPDATE tasks SET data=?1 WHERE id=?2 AND json_extract(data,'$.status')='verified'",
            rusqlite::params![payload, id.to_string()],
        )?;
        if updated != 1 {
            return Err(Error::Conflict);
        }
        Ok(task)
    }
}
