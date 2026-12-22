use crate::{auth::Mode, *};
use axum::{Json, extract::State};
use serde::Deserialize;

#[derive(Deserialize)]
pub(crate) struct PatchPreferences {
    pub theme: Option<workshop_core::Theme>,
    pub dashboard_tab: Option<String>,
    pub group_dashboard_tab: Option<String>,
}

fn valid_tab(value: Option<String>, allowed: &[&str]) -> Api<Option<String>> {
    let Some(value) = value else { return Ok(None) };
    if allowed.contains(&value.as_str()) {
        Ok(Some(value))
    } else {
        Err(axum::http::StatusCode::BAD_REQUEST.into())
    }
}

pub(crate) async fn get(State(app): State<App>, mode: Mode) -> Api {
    let db = app.db.lock().await;
    mode.lease(&db)?;
    Ok(Json(json!({"preferences": db.get_preferences()?})))
}

pub(crate) async fn patch(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<PatchPreferences>,
) -> Api {
    let db = app.db.lock().await;
    mode.secretary_leader(&db)?;
    let mut preferences = db.get_preferences()?;
    if let Some(theme) = input.theme {
        preferences.theme = theme;
    }
    if let Some(tab) = valid_tab(
        input.dashboard_tab,
        &["overview", "telemetry", "operations", "governance"],
    )? {
        preferences.dashboard_tab = Some(tab);
    }
    if let Some(tab) = valid_tab(input.group_dashboard_tab, &["metrics", "governance"])? {
        preferences.group_dashboard_tab = Some(tab);
    }
    db.save_preferences(&preferences)?;
    app.emit(
        &db,
        None,
        EventPayload::PreferencesChanged(preferences.clone()),
    )?;
    Ok(Json(json!({"preferences": preferences})))
}
