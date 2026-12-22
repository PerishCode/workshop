use super::{reader, *};
use axum::extract::{Query, State};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct OverviewQuery {
    pub window: Option<String>,
}

pub async fn overview(
    State(app): State<App>,
    mode: Mode,
    Query(query): Query<OverviewQuery>,
) -> Api {
    let window = query.window.as_deref().unwrap_or("24h");
    let window = ChannelMetricsWindow::parse(window).ok_or_else(|| {
        Failure(
            StatusCode::BAD_REQUEST,
            "window must be 24h, 7d, 30d, or all".into(),
        )
    })?;
    let db = app.db.lock().await;
    reader(&mode, &db)?;
    let (summary, channels) = db.channel_overview(window)?;
    Ok(Json(
        json!({"window": window.label(), "summary": summary, "channels": channels}),
    ))
}
