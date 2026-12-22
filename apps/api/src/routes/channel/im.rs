use super::*;
use crate::bridge::channel::im as bridge;
use axum::{
    Json,
    extract::{Path, State},
};
use workshop_channel::ImReadQuery;
use workshop_channel::{DeliveryAction, ReconcileAction, gate_action};

#[derive(Deserialize)]
pub struct DeliverInput {
    pub idempotency_key: String,
    pub action: DeliveryAction,
    pub user_access_token: Option<String>,
    pub identity_mode: Option<String>,
    pub allow_human_identity: Option<bool>,
}
#[derive(Deserialize)]
pub struct ReadInput {
    pub query: ImReadQuery,
}
#[derive(Deserialize)]
pub struct ReconcileInput {
    pub resolution: ReconcileAction,
}

pub async fn deliver(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<DeliverInput>,
) -> Api {
    let human = req.user_access_token.is_some() || req.identity_mode.as_deref() == Some("human");
    if human && (!matches!(mode, Mode::Operator) || !req.allow_human_identity.unwrap_or(false)) {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if let workshop_core::GateDecision::Block { code, reason } = gate_action(&req.action) {
        return Err(Failure(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({"error":"delivery blocked","code":code,"reason":reason}).to_string(),
        ));
    }
    let db = app.db.lock().await;
    outbound(&mode, &db)?;
    let c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if c.is_retired() || c.status == ChannelStatus::Paused {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if c.mode != ChannelMode::IngressAndDelivery
        || c.delivery_policy != DeliveryPolicy::SecretaryOnly
        || !c.has_credentials
    {
        return Err(StatusCode::FORBIDDEN.into());
    }
    drop(db);
    let intent = bridge::deliver(&app, &c, req.idempotency_key, req.action).await?;
    Ok(Json(json!({"intent":intent})))
}
pub async fn intent(
    State(app): State<App>,
    mode: Mode,
    Path((id, key)): Path<(ChannelId, String)>,
) -> Api {
    let db = app.db.lock().await;
    admin(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    drop(db);
    Ok(Json(json!({"intent":bridge::inspect(&app,&key).await?})))
}
pub async fn reconcile(
    State(app): State<App>,
    mode: Mode,
    Path((id, intent_id)): Path<(ChannelId, String)>,
    Json(req): Json<ReconcileInput>,
) -> Api {
    let db = app.db.lock().await;
    admin(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    drop(db);
    Ok(Json(
        json!({"intent":bridge::reconcile(&app,&intent_id,req.resolution).await?}),
    ))
}

pub async fn read(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<ReadInput>,
) -> Api {
    let db = app.db.lock().await;
    reader(&mode, &db)?;
    let c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if c.is_retired() || !c.has_credentials {
        return Err(StatusCode::FORBIDDEN.into());
    }
    drop(db);
    Ok(Json(
        json!({"data": bridge::read(&app, &c, req.query).await?}),
    ))
}
