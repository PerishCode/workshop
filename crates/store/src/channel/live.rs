use crate::{Result, Store};
use rusqlite::{OptionalExtension, params};
use time::OffsetDateTime;
use workshop_core::{ChannelId, GroupId, IngressId, LiveStageEntry};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveStatus {
    pub ingress_id: IngressId,
    pub channel_id: ChannelId,
    pub group_id: Option<GroupId>,
    pub chat_id: String,
    pub message_id: String,
    pub stages: Vec<LiveStageEntry>,
    pub closed: bool,
    pub updated_at: String,
}

const TABLE: &str = "CREATE TABLE IF NOT EXISTS channel_live_status (ingress_id TEXT PRIMARY KEY, channel_id TEXT NOT NULL, group_id TEXT, chat_id TEXT NOT NULL, message_id TEXT NOT NULL, stages_json TEXT NOT NULL, closed INTEGER NOT NULL DEFAULT 0, updated_at TEXT NOT NULL)";

fn ensure(store: &Store) -> Result<()> {
    store.0.execute_batch(TABLE)?;
    Ok(())
}

fn decode(row: &rusqlite::Row<'_>) -> rusqlite::Result<LiveStatus> {
    let parse_ingress = |value: String| value.parse().map_err(|_| rusqlite::Error::InvalidQuery);
    let parse_channel = |value: String| value.parse().map_err(|_| rusqlite::Error::InvalidQuery);
    Ok(LiveStatus {
        ingress_id: parse_ingress(row.get(0)?)?,
        channel_id: parse_channel(row.get(1)?)?,
        group_id: row
            .get::<_, Option<String>>(2)?
            .and_then(|value| value.parse().ok()),
        chat_id: row.get(3)?,
        message_id: row.get(4)?,
        stages: serde_json::from_str(&row.get::<_, String>(5)?)
            .map_err(|_| rusqlite::Error::InvalidQuery)?,
        closed: row.get::<_, i64>(6)? != 0,
        updated_at: row.get(7)?,
    })
}

fn timestamp() -> String {
    OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

pub fn save_live_status(
    store: &Store,
    ingress_id: IngressId,
    channel_id: ChannelId,
    group_id: Option<GroupId>,
    chat_id: &str,
    message_id: &str,
    stages: &[LiveStageEntry],
    closed: bool,
) -> Result<LiveStatus> {
    ensure(store)?;
    store.0.execute(
        "INSERT INTO channel_live_status(ingress_id,channel_id,group_id,chat_id,message_id,stages_json,closed,updated_at) VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(ingress_id) DO UPDATE SET channel_id=excluded.channel_id,group_id=excluded.group_id,chat_id=excluded.chat_id,message_id=excluded.message_id,stages_json=excluded.stages_json,closed=excluded.closed,updated_at=excluded.updated_at",
        params![ingress_id.to_string(), channel_id.to_string(), group_id.map(|value| value.to_string()), chat_id, message_id, serde_json::to_string(stages)?, i64::from(closed), timestamp()],
    )?;
    if let Some(mut event) = store.get_ingress(ingress_id)? {
        event.live_message_id = Some(message_id.into());
        event.live_stages = stages.into();
        store.update_ingress(&event)?;
    }
    get_live_status(store, ingress_id)?
        .ok_or(crate::Error::Sql(rusqlite::Error::QueryReturnedNoRows))
}

pub fn get_live_status(store: &Store, ingress_id: IngressId) -> Result<Option<LiveStatus>> {
    ensure(store)?;
    store.0.query_row("SELECT ingress_id,channel_id,group_id,chat_id,message_id,stages_json,closed,updated_at FROM channel_live_status WHERE ingress_id=?", [ingress_id.to_string()], decode).optional().map_err(Into::into)
}

pub fn append_live_stage(
    store: &Store,
    ingress_id: IngressId,
    label: &str,
    detail: Option<&str>,
    state: &str,
) -> Result<Option<LiveStatus>> {
    append_live_stage_with_eta(store, ingress_id, label, detail, None, state)
}

pub fn append_live_stage_with_eta(
    store: &Store,
    ingress_id: IngressId,
    label: &str,
    detail: Option<&str>,
    eta: Option<&str>,
    state: &str,
) -> Result<Option<LiveStatus>> {
    let Some(mut current) = get_live_status(store, ingress_id)? else {
        return Ok(None);
    };
    if current.closed
        || current
            .stages
            .last()
            .is_some_and(|stage| stage.state == "done")
    {
        return Ok(None);
    }
    let clean_eta = eta.map(str::trim).filter(|v| !v.is_empty());
    if current.stages.last().is_some_and(|stage| {
        stage.label == label
            && stage.detail.as_deref() == detail
            && stage.eta.as_deref() == clean_eta
    }) {
        return Ok(Some(current));
    }
    if let Some(stage) = current
        .stages
        .iter_mut()
        .find(|stage| stage.state == "active")
    {
        stage.state = "done".into();
    }
    current.stages.push(LiveStageEntry {
        label: label.into(),
        state: state.into(),
        at: timestamp(),
        detail: detail.map(String::from),
        eta: clean_eta.map(String::from),
    });
    Ok(Some(save_live_status(
        store,
        current.ingress_id,
        current.channel_id,
        current.group_id,
        &current.chat_id,
        &current.message_id,
        &current.stages,
        current.closed,
    )?))
}

pub fn latest_open_live_for_group(store: &Store, group_id: GroupId) -> Result<Option<LiveStatus>> {
    ensure(store)?;
    store.0.query_row("SELECT ingress_id,channel_id,group_id,chat_id,message_id,stages_json,closed,updated_at FROM channel_live_status WHERE group_id=? AND closed=0 ORDER BY updated_at DESC LIMIT 1", [group_id.to_string()], decode).optional().map_err(Into::into)
}

pub fn close_live_status(store: &Store, ingress_id: IngressId) -> Result<Option<LiveStatus>> {
    let Some(current) = get_live_status(store, ingress_id)? else {
        return Ok(None);
    };
    store.0.execute(
        "UPDATE channel_live_status SET closed=1,updated_at=? WHERE ingress_id=?",
        params![timestamp(), ingress_id.to_string()],
    )?;
    get_live_status(store, current.ingress_id)
}

pub fn list_live_statuses_for_channel(
    store: &Store,
    channel_id: ChannelId,
) -> Result<Vec<LiveStatus>> {
    ensure(store)?;
    let mut stmt = store.0.prepare(
        "SELECT ingress_id,channel_id,group_id,chat_id,message_id,stages_json,closed,updated_at FROM channel_live_status WHERE channel_id=? ORDER BY updated_at DESC",
    )?;
    let rows = stmt.query_map([channel_id.to_string()], decode)?;
    rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
}

pub fn find_live_status_by_message_id(
    store: &Store,
    channel_id: ChannelId,
    message_id: &str,
) -> Result<Option<LiveStatus>> {
    ensure(store)?;
    store
        .0
        .query_row(
            "SELECT ingress_id,channel_id,group_id,chat_id,message_id,stages_json,closed,updated_at FROM channel_live_status WHERE channel_id=? AND message_id=? LIMIT 1",
            params![channel_id.to_string(), message_id],
            decode,
        )
        .optional()
        .map_err(Into::into)
}

pub fn close_live_status_by_message_id(
    store: &Store,
    channel_id: ChannelId,
    message_id: &str,
) -> Result<Option<IngressId>> {
    ensure(store)?;
    let ingress: Option<IngressId> = store
        .0
        .query_row(
            "SELECT ingress_id FROM channel_live_status WHERE channel_id=? AND message_id=? AND closed=0",
            params![channel_id.to_string(), message_id],
            |row| row.get::<_, String>(0),
        )
        .optional()?
        .and_then(|value| value.parse().ok());
    let Some(ingress_id) = ingress else {
        return Ok(None);
    };
    store.0.execute(
        "UPDATE channel_live_status SET closed=1,updated_at=? WHERE ingress_id=? AND closed=0",
        params![timestamp(), ingress_id.to_string()],
    )?;
    Ok(Some(ingress_id))
}

pub fn list_open_live_statuses(store: &Store) -> Result<Vec<LiveStatus>> {
    ensure(store)?;
    let mut stmt = store.0.prepare(
        "SELECT ingress_id,channel_id,group_id,chat_id,message_id,stages_json,closed,updated_at FROM channel_live_status WHERE closed=0 ORDER BY updated_at ASC",
    )?;
    let rows = stmt.query_map([], decode)?;
    rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
}

pub fn append_live_stage_at(
    store: &Store,
    ingress_id: IngressId,
    label: &str,
    detail: Option<&str>,
    state: &str,
    at: &str,
) -> Result<Option<LiveStatus>> {
    let Some(mut current) = get_live_status(store, ingress_id)? else {
        return Ok(None);
    };
    if current.closed
        || current
            .stages
            .last()
            .is_some_and(|stage| stage.state == "done")
    {
        return Ok(None);
    }
    current.stages.push(LiveStageEntry {
        label: label.into(),
        state: state.into(),
        at: at.into(),
        detail: detail.map(String::from),
        eta: None,
    });
    let stages_json = serde_json::to_string(&current.stages)?;
    store.0.execute(
        "UPDATE channel_live_status SET stages_json=?,updated_at=? WHERE ingress_id=? AND closed=0",
        params![stages_json, at, ingress_id.to_string()],
    )?;
    if let Some(mut event) = store.get_ingress(ingress_id)? {
        event.live_message_id = Some(current.message_id.clone());
        event.live_stages = current.stages.clone();
        store.update_ingress(&event)?;
    }
    get_live_status(store, ingress_id)
}

pub fn set_live_updated_at(store: &Store, ingress_id: IngressId, at: &str) -> Result<()> {
    ensure(store)?;
    store.0.execute(
        "UPDATE channel_live_status SET updated_at=? WHERE ingress_id=?",
        params![at, ingress_id.to_string()],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn live_status_lifecycle_deduplicates_and_closes() {
        let dir = tempdir().unwrap();
        let store = Store::open(dir.path().join("db")).unwrap();
        let ingress = IngressId::new();
        let channel = ChannelId::new();
        let group = GroupId::new();
        let first = LiveStageEntry {
            label: "Received".into(),
            state: "active".into(),
            at: "now".into(),
            detail: None,
            eta: None,
        };
        save_live_status(
            &store,
            ingress,
            channel,
            Some(group),
            "chat",
            "message",
            &[first],
            false,
        )
        .unwrap();
        append_live_stage(&store, ingress, "Received", None, "active").unwrap();
        assert_eq!(
            get_live_status(&store, ingress)
                .unwrap()
                .unwrap()
                .stages
                .len(),
            1
        );
        append_live_stage_with_eta(
            &store,
            ingress,
            "Reviewing",
            Some("Context"),
            Some("2~3 分钟"),
            "active",
        )
        .unwrap();
        assert_eq!(
            get_live_status(&store, ingress)
                .unwrap()
                .unwrap()
                .stages
                .last()
                .and_then(|s| s.eta.as_deref()),
            Some("2~3 分钟")
        );
        assert_eq!(
            latest_open_live_for_group(&store, group)
                .unwrap()
                .unwrap()
                .message_id,
            "message"
        );
        assert!(close_live_status(&store, ingress).unwrap().unwrap().closed);
        assert!(get_live_status(&store, ingress).unwrap().unwrap().closed);
    }
}
