use crate::{auth::Mode, *};
use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde::Deserialize;

#[derive(Deserialize, Default)]
pub struct PeopleQuery {
    domain: Option<String>,
    q: Option<String>,
    limit: Option<usize>,
    full: Option<bool>,
    before: Option<String>,
    after: Option<String>,
}

pub async fn list(State(app): State<App>, _mode: Mode, Query(query): Query<PeopleQuery>) -> Api {
    let db = app.db.lock().await;
    let mut people = db.list_people(query.domain.as_deref(), query.q.as_deref(), 1001)?;
    people.sort_by_key(|person| person.id);
    if let Some(cursor) = query
        .after
        .as_deref()
        .and_then(|value| value.parse::<PersonId>().ok())
    {
        people.retain(|person| person.id > cursor);
    }
    if let Some(cursor) = query
        .before
        .as_deref()
        .and_then(|value| value.parse::<PersonId>().ok())
    {
        people.retain(|person| person.id < cursor);
    }
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    let has_more = people.len() > limit;
    people.truncate(limit);
    let next_cursor = people.last().map(|person| person.id.to_string());
    let prev_cursor = people.first().map(|person| person.id.to_string());
    let items: Vec<Value> = if query.full.unwrap_or(false) {
        people.into_iter().map(|person| json!(person)).collect()
    } else {
        people
            .iter()
            .map(|person| json!(PersonProfileSummary::from(person)))
            .collect()
    };
    Ok(Json(
        json!({"people": items, "has_more": has_more, "next_cursor": next_cursor, "prev_cursor": prev_cursor}),
    ))
}

pub async fn show(State(app): State<App>, _mode: Mode, Path(key): Path<String>) -> Api {
    let db = app.db.lock().await;
    Ok(Json(json!(
        db.get_person(&key)?.ok_or(StatusCode::NOT_FOUND)?
    )))
}

fn can_write(mode: &Mode, db: &Store) -> Api<()> {
    if matches!(mode, Mode::Operator)
        || mode.lease(db)?.is_some_and(|lease| {
            db.get_secretary_config()
                .ok()
                .and_then(|config| config.group_id)
                .is_some_and(|group| group == lease.group_id)
        })
    {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN.into())
    }
}

pub async fn put(
    State(app): State<App>,
    mode: Mode,
    Path(handle): Path<String>,
    Json(input): Json<PersonUpsert>,
) -> Api {
    let mut db = app.db.lock().await;
    can_write(&mode, &db)?;
    Ok(Json(json!(db.upsert_person(&handle, &input)?)))
}

pub async fn remove(State(app): State<App>, mode: Mode, Path(handle): Path<String>) -> Api {
    let db = app.db.lock().await;
    can_write(&mode, &db)?;
    if !db.delete_person(&handle)? {
        return Err(StatusCode::NOT_FOUND.into());
    }
    Ok(Json(json!({"removed": true})))
}
