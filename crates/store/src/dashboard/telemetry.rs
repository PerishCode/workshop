use crate::{Result, Store};
use rusqlite::params;
use std::collections::BTreeMap;
use workshop_core::{
    TelemetryControlStat, TelemetryDurationStat, TelemetryEvent, TelemetryRepeat, TelemetrySummary,
};

fn clean(value: Option<String>, limit: usize) -> Option<String> {
    value
        .map(|v| {
            v.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(limit)
                .collect()
        })
        .filter(|v: &String| !v.is_empty())
}
fn stat(item: (String, String, Option<String>, Option<String>, u64)) -> TelemetryControlStat {
    let (component, action, label, track, events) = item;
    TelemetryControlStat {
        component,
        action,
        label,
        track,
        events,
    }
}
fn repeats(rows: &[(String, String)]) -> Vec<TelemetryRepeat> {
    let mut grouped: BTreeMap<(String, String), u64> = BTreeMap::new();
    let mut prev: Option<(&str, &str)> = None;
    let mut run = 0u64;
    for (c, a) in rows {
        let cur = (c.as_str(), a.as_str());
        if prev == Some(cur) {
            run += 1;
        } else {
            if let Some((pc, pa)) = prev.filter(|_| run >= 3) {
                *grouped.entry((pc.into(), pa.into())).or_insert(0) += run;
            }
            prev = Some(cur);
            run = 1;
        }
    }
    if let Some((pc, pa)) = prev.filter(|_| run >= 3) {
        *grouped.entry((pc.into(), pa.into())).or_insert(0) += run;
    }
    let mut out: Vec<_> = grouped
        .into_iter()
        .map(|((component, action), events)| TelemetryRepeat {
            component,
            action,
            events,
        })
        .collect();
    out.sort_by(|a, b| b.events.cmp(&a.events));
    out.truncate(10);
    out
}

fn token(raw: &str, limit: usize) -> String {
    raw.chars()
        .filter(|c| !c.is_whitespace())
        .take(limit)
        .collect()
}
fn save_one(db: &rusqlite::Connection, event: &TelemetryEvent) -> rusqlite::Result<bool> {
    let component = token(&event.component, 40);
    let action = token(&event.action, 40);
    if component.is_empty() || action.is_empty() {
        return Ok(false);
    }
    let duration = event.duration_ms.map(|v| v.min(i64::MAX as u64) as i64);
    db.execute(
        "INSERT INTO telemetry_events(ts,component,action,label,track,surface,group_id,duration_ms) VALUES(?,?,?,?,?,?,?,?)",
        params![
            event.ts,
            component,
            action,
            clean(event.label.clone(), 80),
            clean(event.track.clone(), 80),
            clean(event.surface.clone(), 60),
            clean(event.group_id.clone(), 64),
            duration
        ],
    )?;
    Ok(true)
}

impl Store {
    pub fn insert_telemetry(&mut self, events: &[TelemetryEvent]) -> Result<usize> {
        self.atomic(|db| {
            let mut inserted = 0usize;
            for event in events.iter().take(200) {
                inserted += usize::from(save_one(db, event)?);
            }
            db.execute(
                "DELETE FROM telemetry_events WHERE id <= (SELECT id FROM telemetry_events ORDER BY id DESC LIMIT 1 OFFSET 50000)",
                [],
            )?;
            Ok(inserted)
        })
    }

    pub fn telemetry_summary(
        &self,
        window: Option<&str>,
        surface: Option<&str>,
        group_id: Option<&str>,
    ) -> Result<TelemetrySummary> {
        let window = window.unwrap_or("7d");
        let cutoff = match window {
            "24h" => "strftime('%Y-%m-%dT%H:%M:%fZ','now','-24 hours')",
            "30d" => "strftime('%Y-%m-%dT%H:%M:%fZ','now','-30 days')",
            "all" => "'0000-01-01'",
            _ => "strftime('%Y-%m-%dT%H:%M:%fZ','now','-7 days')",
        };
        let mut sql = format!(
            "SELECT component,action,label,track,duration_ms FROM telemetry_events WHERE ts >= {cutoff}"
        );
        if surface.is_some() {
            sql.push_str(" AND surface=?");
        }
        if group_id.is_some() {
            sql.push_str(" AND group_id=?");
        }
        sql.push_str(" ORDER BY ts ASC, id ASC");
        let mut stmt = self.0.prepare(&sql)?;
        let map = |r: &rusqlite::Row<'_>| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<i64>>(4)?,
            ))
        };
        let rows = match (surface, group_id) {
            (Some(s), Some(g)) => stmt
                .query_map(params![s, g], map)?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            (Some(s), None) => stmt
                .query_map(params![s], map)?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            (None, Some(g)) => stmt
                .query_map(params![g], map)?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            (None, None) => stmt
                .query_map([], map)?
                .collect::<rusqlite::Result<Vec<_>>>()?,
        };
        let mut components = BTreeMap::new();
        let mut actions = BTreeMap::new();
        let mut controls: BTreeMap<String, (String, String, Option<String>, Option<String>, u64)> =
            BTreeMap::new();
        let mut seq = Vec::with_capacity(rows.len());
        let mut durations = Vec::new();
        let mut events = 0;
        for row in rows {
            let (c, a, l, t, d) = row;
            events += 1;
            seq.push((c.clone(), a.clone()));
            *components.entry(c.clone()).or_insert(0) += 1;
            *actions.entry(a.clone()).or_insert(0) += 1;
            let key = format!(
                "{c}|{a}|{}|{}",
                l.as_deref().unwrap_or(""),
                t.as_deref().unwrap_or("")
            );
            let x = controls.entry(key).or_insert((c, a, l, t, 0));
            x.4 += 1;
            if x.1.eq_ignore_ascii_case("approval") || x.0.eq_ignore_ascii_case("interact") {
                d.map(|v| durations.push(v.max(0) as u64));
            }
        }
        let mut stats: Vec<_> = controls.into_values().map(stat).collect();
        stats.sort_by(|a, b| b.events.cmp(&a.events));
        let low = stats.iter().filter(|s| s.events <= 1).cloned().collect();
        let top = stats.into_iter().take(10).collect();
        durations.sort_unstable();
        let approval_duration_ms = (!durations.is_empty()).then(|| TelemetryDurationStat {
            count: durations.len() as u64,
            avg_ms: durations.iter().sum::<u64>() / durations.len() as u64,
            p90_ms: durations[(durations.len() * 9 / 10).min(durations.len() - 1)],
        });
        Ok(TelemetrySummary {
            window: window.into(),
            surface: surface.map(str::to_owned),
            group_id: group_id.map(str::to_owned),
            events,
            components,
            actions,
            top_controls: top,
            low_freq_controls: low,
            repeat_sequences: repeats(&seq),
            approval_duration_ms,
        })
    }
}
