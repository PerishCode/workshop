use crate::{auth::Mode, *};
use axum::{
    Json, Router,
    extract::{Query, State},
    routing::{get, post},
};
use serde::Deserialize;
use workshop_core::{TelemetryEvent, TelemetrySummary};

#[derive(Deserialize)]
pub struct Batch {
    pub events: Vec<TelemetryEvent>,
}
#[derive(Deserialize, Default)]
pub struct Filter {
    pub window: Option<String>,
    pub surface: Option<String>,
    pub group_id: Option<String>,
}
pub fn router() -> Router<App> {
    Router::new()
        .route("/telemetry", post(ingest).get(summary))
        .route("/telemetry/summary", get(summary))
        .route("/dashboard/telemetry", get(super::telemetry))
}
pub async fn ingest(State(app): State<App>, mode: Mode, Json(batch): Json<Batch>) -> Api {
    if !matches!(mode, Mode::Operator | Mode::Lease(_)) {
        return Err(StatusCode::FORBIDDEN.into());
    }
    let mut db = app.db.lock().await;
    let accepted = db.insert_telemetry(&batch.events[..batch.events.len().min(200)])?;
    Ok(Json(json!({"accepted": accepted})))
}
pub async fn summary(
    State(app): State<App>,
    mode: Mode,
    Query(query): Query<Filter>,
) -> Api<Json<TelemetrySummary>> {
    let db = app.db.lock().await;
    if !matches!(mode, Mode::Operator) && mode.secretary_member(&db).is_err() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    Ok(Json(db.telemetry_summary(
        query.window.as_deref(),
        query.surface.as_deref(),
        query.group_id.as_deref(),
    )?))
}
