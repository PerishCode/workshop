pub(crate) mod schema;

use crate::store::*;
use rusqlite::{OptionalExtension, params, params_from_iter, types::Value};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::{AlertId, AlertKind, AlertState, InternalAlert};

fn stamp(at: OffsetDateTime) -> String {
    at.to_offset(time::UtcOffset::UTC)
        .format(&Rfc3339)
        .unwrap_or_default()
}

fn escape_like(prefix: &str) -> String {
    let mut out = String::with_capacity(prefix.len() + 1);
    for ch in prefix.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('%');
    out
}

impl Store {
    pub fn put_alert(&self, alert: &InternalAlert) -> Result<()> {
        let data = json(alert)?;
        self.0.execute(
            "INSERT OR REPLACE INTO internal_alerts(id,fingerprint,kind,severity,state,last_fired_at,source_group_id,routed_agent_id,data) VALUES (?,?,?,?,?,?,?,?,?)",
            params![
                alert.id.to_string(),
                alert.fingerprint,
                alert.kind.as_str(),
                alert.severity.as_str(),
                alert.state.as_str(),
                stamp(alert.last_fired_at),
                alert.source_group_id.map(|id| id.to_string()),
                alert.routed_agent_id.map(|id| id.to_string()),
                data,
            ],
        )?;
        Ok(())
    }

    pub fn get_alert(&self, id: AlertId) -> Result<Option<InternalAlert>> {
        one(
            &self.0,
            "SELECT data FROM internal_alerts WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn get_firing_by_fingerprint(&self, fingerprint: &str) -> Result<Option<InternalAlert>> {
        one(
            &self.0,
            "SELECT data FROM internal_alerts WHERE fingerprint=? AND state='firing' ORDER BY id DESC LIMIT 1",
            [fingerprint],
        )
    }

    pub fn has_resolved_by_fingerprint(&self, fingerprint: &str) -> Result<bool> {
        let hit: Option<i64> = self
            .0
            .query_row(
                "SELECT 1 FROM internal_alerts WHERE fingerprint=? AND state='resolved' LIMIT 1",
                [fingerprint],
                |row| row.get(0),
            )
            .optional()?;
        Ok(hit.is_some())
    }

    pub fn get_latest_by_fingerprint(&self, fingerprint: &str) -> Result<Option<InternalAlert>> {
        one(
            &self.0,
            "SELECT data FROM internal_alerts WHERE fingerprint=? ORDER BY json_extract(data,'$.last_notified_at') DESC, id DESC LIMIT 1",
            [fingerprint],
        )
    }

    pub fn upsert_firing_alert(&self, candidate: &InternalAlert) -> Result<(InternalAlert, bool)> {
        if let Some(mut existing) = self.get_firing_by_fingerprint(&candidate.fingerprint)? {
            let escalated = candidate.severity > existing.severity;
            existing.occurrences = existing.occurrences.saturating_add(1);
            existing.last_fired_at = candidate.last_fired_at;
            existing.evidence_json = candidate.evidence_json.clone();
            existing.summary = candidate.summary.clone();
            existing.suggested_action = candidate.suggested_action.clone();
            existing.source_group_id = candidate.source_group_id.or(existing.source_group_id);
            existing.source_agent_id = candidate.source_agent_id.or(existing.source_agent_id);
            existing.subject_id = candidate.subject_id.clone().or(existing.subject_id);
            if escalated {
                existing.severity = candidate.severity;
            }
            self.put_alert(&existing)?;
            return Ok((existing, escalated));
        }
        let mut fresh = candidate.clone();
        if fresh.last_notified_at.is_none()
            && let Some(prev) = self.get_latest_by_fingerprint(&fresh.fingerprint)?
        {
            fresh.last_notified_at = prev.last_notified_at;
        }
        self.put_alert(&fresh)?;
        Ok((fresh, false))
    }

    pub fn resolve_alert_by_id(
        &self,
        id: AlertId,
        now: OffsetDateTime,
        reason: Option<&str>,
    ) -> Result<Option<InternalAlert>> {
        let Some(mut alert) = self.get_alert(id)? else {
            return Ok(None);
        };
        if alert.state != AlertState::Firing {
            return Ok(None);
        }
        alert.state = AlertState::Resolved;
        alert.resolved_at = Some(now);
        alert.resolve_reason = reason.map(str::to_string);
        self.put_alert(&alert)?;
        Ok(Some(alert))
    }

    pub fn resolve_alert_by_fingerprint(
        &self,
        fingerprint: &str,
        now: OffsetDateTime,
        reason: Option<&str>,
    ) -> Result<Option<InternalAlert>> {
        let Some(mut alert) = self.get_firing_by_fingerprint(fingerprint)? else {
            return Ok(None);
        };
        alert.state = AlertState::Resolved;
        alert.resolved_at = Some(now);
        alert.resolve_reason = reason.map(str::to_string);
        self.put_alert(&alert)?;
        Ok(Some(alert))
    }

    pub fn resolve_alerts_by_prefix(
        &self,
        prefix: &str,
        now: OffsetDateTime,
        reason: Option<&str>,
    ) -> Result<usize> {
        let pattern = escape_like(prefix);
        let rows: Vec<InternalAlert> = many(
            &self.0,
            "SELECT data FROM internal_alerts WHERE state='firing' AND fingerprint LIKE ? ESCAPE '\\'",
            [pattern],
        )?;
        let mut count = 0usize;
        for mut alert in rows {
            alert.state = AlertState::Resolved;
            alert.resolved_at = Some(now);
            alert.resolve_reason = reason.map(str::to_string);
            self.put_alert(&alert)?;
            count += 1;
        }
        Ok(count)
    }

    pub fn list_firing_alerts_by_prefix(&self, prefix: &str) -> Result<Vec<InternalAlert>> {
        let pattern = escape_like(prefix);
        many(
            &self.0,
            "SELECT data FROM internal_alerts WHERE state='firing' AND fingerprint LIKE ? ESCAPE '\\' ORDER BY id DESC",
            [pattern],
        )
    }

    pub fn list_alerts(
        &self,
        state: Option<AlertState>,
        kind: Option<AlertKind>,
        limit: usize,
        cursor: Option<AlertId>,
    ) -> Result<(Vec<InternalAlert>, Option<AlertId>, bool)> {
        let cap = limit.clamp(1, 100);
        let mut sql = String::from("SELECT data FROM internal_alerts WHERE 1=1");
        let mut args: Vec<Value> = Vec::new();
        if let Some(st) = state {
            sql.push_str(" AND state=?");
            args.push(Value::from(st.as_str().to_string()));
        }
        if let Some(k) = kind {
            sql.push_str(" AND kind=?");
            args.push(Value::from(k.as_str().to_string()));
        }
        if let Some(id) = cursor {
            sql.push_str(" AND id < ?");
            args.push(Value::from(id.to_string()));
        }
        sql.push_str(" ORDER BY id DESC LIMIT ?");
        args.push(Value::from((cap + 1) as i64));
        let mut rows: Vec<InternalAlert> = many(&self.0, &sql, params_from_iter(args))?;
        let has_more = rows.len() > cap;
        if has_more {
            rows.truncate(cap);
        }
        let next_cursor = if has_more {
            rows.last().map(|a| a.id)
        } else {
            None
        };
        Ok((rows, next_cursor, has_more))
    }
}

#[cfg(test)]
mod tests;
