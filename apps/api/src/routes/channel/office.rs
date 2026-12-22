use super::*;
use crate::bridge::channel::office as bridge;
use axum::{
    Json,
    extract::{Path, State},
};

#[derive(Deserialize)]
#[serde(untagged)]
pub enum OfficeInput {
    Wrapped { action: OfficeAction },
    Direct(OfficeAction),
}

impl OfficeInput {
    fn into_action(self) -> OfficeAction {
        match self {
            Self::Wrapped { action } | Self::Direct(action) => action,
        }
    }
}

pub async fn execute(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(input): Json<OfficeInput>,
) -> Api {
    let action = input.into_action();
    let db = app.db.lock().await;
    if action.is_write() {
        executive(&mode, &db)?;
    } else {
        reader(&mode, &db)?;
    }
    let channel = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if channel.is_retired() || !channel.has_credentials {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if action.is_write() && channel.status == ChannelStatus::Paused {
        return Err(StatusCode::FORBIDDEN.into());
    }
    drop(db);
    let data = bridge::execute_office(&app, &channel, &action).await?;
    Ok(Json(json!({
        "channel_id": id,
        "action": action.kind_name(),
        "data": data,
    })))
}
