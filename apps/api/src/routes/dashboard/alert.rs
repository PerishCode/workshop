use crate::{Clock, auth::Mode, *};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::{get, post},
};
use serde::Deserialize;
use workshop_core::{AlertId, AlertKind, AlertState};

#[derive(Deserialize, Default)]
pub struct AlertQuery {
    pub state: Option<String>,
    pub kind: Option<String>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct ResolveBody {
    pub reason: Option<String>,
}

pub fn router() -> Router<App> {
    Router::new()
        .route("/alerts", get(list))
        .route("/alerts/{id}", get(show))
        .route("/alerts/{id}/resolve", post(resolve))
}

fn require_secretary(mode: &Mode, db: &Store) -> Api<()> {
    if !matches!(mode, Mode::Operator) {
        mode.secretary_member(db)?;
    }
    Ok(())
}

fn bad_request(msg: &str) -> Failure {
    Failure(StatusCode::BAD_REQUEST, msg.into())
}

pub async fn list(State(app): State<App>, mode: Mode, Query(q): Query<AlertQuery>) -> Api {
    let state = match q.state.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => Some(AlertState::parse(raw).ok_or_else(|| bad_request("invalid state"))?),
    };
    let kind = match q.kind.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => Some(AlertKind::parse(raw).ok_or_else(|| bad_request("invalid kind"))?),
    };
    let cursor = match q.cursor.as_deref() {
        None | Some("") => None,
        Some(raw) => Some(
            raw.parse::<AlertId>()
                .map_err(|_| bad_request("invalid cursor"))?,
        ),
    };
    let limit = q.limit.unwrap_or(20).clamp(1, 100);
    let db = app.db.lock().await;
    require_secretary(&mode, &db)?;
    let (alerts, next_cursor, has_more) = db.list_alerts(state, kind, limit, cursor)?;
    Ok(Json(json!({
        "alerts": alerts,
        "next_cursor": next_cursor,
        "has_more": has_more,
    })))
}

pub async fn show(State(app): State<App>, mode: Mode, Path(id): Path<AlertId>) -> Api {
    let db = app.db.lock().await;
    require_secretary(&mode, &db)?;
    let alert = db.get_alert(id)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(json!({ "alert": alert })))
}

pub async fn resolve(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<AlertId>,
    body: Option<Json<ResolveBody>>,
) -> Api {
    let reason = body
        .and_then(|Json(v)| v.reason)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let db = app.db.lock().await;
    require_secretary(&mode, &db)?;
    if let Some(alert) = db.resolve_alert_by_id(id, Clock::now_utc(), reason.as_deref())? {
        return Ok(Json(json!({ "resolved": true, "alert": alert })));
    }
    let existing = db.get_alert(id)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(json!({ "resolved": false, "alert": existing })))
}
