use super::*;
use crate::bridge::channel::office as bridge;
use axum::{
    Json,
    extract::{Path, State},
};

fn parse_office_input(raw: &Value) -> Api<(OfficeAction, bool)> {
    fn flag<'a>(obj: &'a Value, key: &str) -> Option<&'a str> {
        obj.get(key).and_then(|v| v.as_str())
    }
    let action_val = raw.get("action").filter(|v| v.is_object()).unwrap_or(raw);
    let action: OfficeAction = serde_json::from_value(action_val.clone())
        .map_err(|_| Failure(StatusCode::BAD_REQUEST, "invalid office action".into()))?;
    let actor_of = |obj: &Value| {
        obj.get("actor_kind")
            .or_else(|| obj.get("actor"))
            .and_then(|v| serde_json::from_value::<ActorKind>(v.clone()).ok())
    };
    let is_user = wants_user_identity(
        raw.get("user_access_token").is_some_and(|v| !v.is_null())
            || action_val
                .get("user_access_token")
                .is_some_and(|v| !v.is_null()),
        flag(raw, "identity_mode").or_else(|| flag(action_val, "identity_mode")),
        actor_of(raw).or_else(|| actor_of(action_val)),
    );
    Ok((action, is_user))
}

pub async fn execute(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(raw): Json<Value>,
) -> Api {
    let (action, wants_user) = parse_office_input(&raw)?;
    let is_write = action.is_write();
    let db = app.db.lock().await;
    check_user_write(&mode, &db, id, is_write && wants_user)?;
    if action.is_permission_write() {
        admin(&mode, &db)?;
    } else if is_write {
        executive(&mode, &db)?;
    } else {
        secretary_reader(&mode, &db)?;
    }
    let channel = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if channel.is_retired() || !channel.has_credentials {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if is_write && channel.status == ChannelStatus::Paused {
        return Err(StatusCode::FORBIDDEN.into());
    }
    drop(db);
    let actor = if wants_user {
        ActorKind::User
    } else {
        ActorKind::Bot
    };
    let data = bridge::execute_office(&app, &channel, &action, actor).await?;
    Ok(Json(json!({
        "channel_id": id,
        "action": action.kind_name(),
        "actor_kind": actor.as_str(),
        "data": data,
    })))
}
