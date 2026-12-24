pub(crate) mod auth;
pub(crate) mod limit;
pub(crate) use limit::ReadLimiter;

use super::*;
use crate::bridge::channel::im as bridge;
use axum::{
    Json,
    extract::{Path, State},
};
use workshop_channel::ImReadQuery;
use workshop_channel::delivery::cage::Ironcage;
use workshop_channel::{DeliveryAction, ReconcileAction, gate_action};

fn interactive_card(action: &DeliveryAction) -> Option<Value> {
    let (msg_type, content) = match action {
        DeliveryAction::SendMessage {
            msg_type, content, ..
        }
        | DeliveryAction::ReplyMessage {
            msg_type, content, ..
        } => (msg_type, content),
        _ => return None,
    };
    (msg_type == "interactive")
        .then(|| serde_json::from_str(content).ok())
        .flatten()
}

fn patch_action(message_id: String, card: Value) -> DeliveryAction {
    DeliveryAction::PatchCard { message_id, card }
}

async fn close_live_if_applied(
    app: &App,
    channel: &Channel,
    ingress: Option<IngressId>,
    message_id: Option<&str>,
    intent: &DeliveryIntent,
) {
    if !matches!(
        intent.outcome,
        workshop_core::DeliveryOutcome::Applied { .. }
    ) {
        return;
    }
    let db = app.db.lock().await;
    let ingress = ingress.or_else(|| {
        message_id.and_then(|message| {
            workshop_store::channel::live::close_live_status_by_message_id(&db, channel.id, message)
                .ok()
                .flatten()
        })
    });
    let event = ingress.and_then(|value| db.get_ingress(value).ok().flatten());
    if let Some(value) = ingress {
        let _ = workshop_store::channel::live::close_live_status(&db, value);
    }
    drop(db);
    if let Some(event) = event {
        crate::bridge::channel::ack::withdraw(app, channel, &event.external_id).await;
    }
}

#[derive(Deserialize)]
pub struct DeliverInput {
    pub idempotency_key: String,
    pub action: DeliveryAction,
    pub user_access_token: Option<String>,
    pub identity_mode: Option<String>,
    pub allow_human_identity: Option<bool>,
    #[serde(default)]
    pub actor_kind: Option<ActorKind>,
    pub overwrite_ingress: Option<workshop_core::IngressId>,
    #[serde(default)]
    pub footer: Option<String>,
    #[serde(default)]
    pub raw_text: bool,
    #[serde(default)]
    pub preserve_periods: Option<bool>,
}
#[derive(Deserialize)]
pub struct ReadInput {
    pub query: ImReadQuery,
    #[serde(default)]
    pub actor_kind: Option<ActorKind>,
    #[serde(default)]
    pub identity_mode: Option<String>,
    #[serde(default)]
    pub user_access_token: Option<String>,
}
#[derive(Deserialize)]
pub struct ReconcileInput {
    pub resolution: ReconcileAction,
}
#[derive(Deserialize)]
pub struct StatusInput {
    pub ingress_id: workshop_core::IngressId,
    pub stage: String,
    pub detail: Option<String>,
}

pub async fn status(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<StatusInput>,
) -> Api {
    let db = app.db.lock().await;
    outbound(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if workshop_store::channel::live::get_live_status(&db, req.ingress_id)
        .ok()
        .flatten()
        .is_some_and(|status| status.channel_id != id)
    {
        return Err(StatusCode::NOT_FOUND.into());
    }
    drop(db);
    let intent = crate::bridge::channel::ack::advance_live(
        &app,
        req.ingress_id,
        &req.stage,
        req.detail.as_deref(),
    )
    .await;
    Ok(Json(json!({"status": intent.is_some(), "intent": intent})))
}

async fn record_gate_block(
    app: &App,
    id: ChannelId,
    action: &DeliveryAction,
    code: &str,
    rule: Option<&str>,
    reason: &str,
) {
    let chat_id = match action {
        DeliveryAction::SendMessage {
            receive_id_type,
            receive_id,
            ..
        } if receive_id_type == "chat_id" => Some(receive_id.clone()),
        _ => None,
    };
    let channel_opt = {
        let db = app.db.lock().await;
        let Ok(Some(c)) = db.get_channel(id) else {
            return;
        };
        let sev = if code == "credential_leak" {
            ChannelSecuritySeverity::Critical
        } else {
            ChannelSecuritySeverity::High
        };
        let detail = json!({"code": code, "rule": rule, "reason": reason}).to_string();
        let sec = crate::bridge::channel::alert::make_security_event(
            id,
            chat_id,
            None,
            "outbound",
            sev,
            ChannelSecurityKind::IronCageBlock,
            code,
            "outbound delivery blocked by gate",
            Some(detail),
            vec![code.to_string()],
            None,
            None,
        );
        let _ = db.record_security_event(&sec);
        (c, sec)
    };
    crate::bridge::channel::alert::red_light(app, &channel_opt.0, &channel_opt.1).await;
}

pub async fn deliver(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<DeliverInput>,
) -> Api {
    let is_user = wants_user_identity(
        req.user_access_token.is_some(),
        req.identity_mode.as_deref(),
        req.actor_kind,
    );
    let (actor_kind, delegated_by) = {
        let db = app.db.lock().await;
        check_user_write(&mode, &db, id, is_user)?
    };
    if let Err(violation) = Ironcage::global().check_content(&req.action) {
        record_gate_block(
            &app,
            id,
            &req.action,
            violation.code,
            violation.subrule,
            violation.reason,
        )
        .await;
        return Err(Failure(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({"error":"delivery blocked","code":violation.code,"reason":violation.reason})
                .to_string(),
        ));
    }
    if let workshop_core::GateDecision::Block { code, reason } = gate_action(&req.action) {
        record_gate_block(&app, id, &req.action, &code, None, &reason).await;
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
    let (actor, elapsed) = resolve_footer_meta(&mode, &db, None, req.overwrite_ingress);
    let action = prepare_outbound(
        &c,
        req.action,
        actor,
        elapsed,
        req.footer.as_deref(),
        req.raw_text,
        req.preserve_periods,
    );
    let live = req.overwrite_ingress.and_then(|ingress| {
        workshop_store::channel::live::get_live_status(&db, ingress)
            .ok()
            .flatten()
            .filter(|status| !status.closed && status.channel_id == c.id)
            .map(|status| (ingress, status))
    });
    if let Some((ingress_id, live)) = live {
        let interactive = interactive_card(&action);
        if let Some(card) = interactive {
            drop(db);
            let intent = bridge::deliver_with_actor(
                &app,
                &c,
                req.idempotency_key,
                patch_action(live.message_id, card),
                actor_kind,
                delegated_by.clone(),
            )
            .await?;
            close_live_if_applied(&app, &c, Some(ingress_id), None, &intent).await;
            return Ok(Json(json!({"intent":intent,"overwritten":true})));
        }
    }
    drop(db);
    let patched_message_id = match &action {
        DeliveryAction::PatchCard { message_id, .. } => Some(message_id.clone()),
        _ => None,
    };
    let intent = bridge::deliver_with_actor(
        &app,
        &c,
        req.idempotency_key,
        action,
        actor_kind,
        delegated_by,
    )
    .await?;
    close_live_if_applied(&app, &c, None, patched_message_id.as_deref(), &intent).await;
    if let Some(ingress_id) = req.overwrite_ingress {
        let live = {
            let db = app.db.lock().await;
            workshop_store::channel::live::get_live_status(&db, ingress_id)
                .ok()
                .flatten()
        };
        if let Some(status) = live.filter(|status| !status.closed && status.channel_id == c.id) {
            let card = workshop_channel::render_card_template("status", &json!({"title":"Live status","stage":"✓ Replied","stages":[{"label":"✓ Replied","state":"done"}]})).map_err(|error| Failure(StatusCode::BAD_REQUEST, error.to_string()))?;
            let patch_intent = bridge::deliver_kind(
                &app,
                &c,
                format!("live:{ingress_id}:done"),
                patch_action(status.message_id, card),
                workshop_core::DeliveryKind::EphemeralStatus,
            )
            .await;
            if let Ok(patch_intent) = patch_intent {
                close_live_if_applied(&app, &c, Some(ingress_id), None, &patch_intent).await;
            }
        }
    }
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
    let is_user = wants_user_identity(
        req.user_access_token.is_some(),
        req.identity_mode.as_deref(),
        req.actor_kind,
    );
    let actor_kind = if is_user {
        ActorKind::User
    } else {
        ActorKind::Bot
    };
    let db = app.db.lock().await;
    let caller = auth::member_reader(&mode, &db)?;
    auth::check_user_read(&mode, &db, id, &caller, is_user)?;
    let c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if c.is_retired() || !c.has_credentials {
        return Err(StatusCode::FORBIDDEN.into());
    }
    auth::enforce_read_limit(&app, &db, Some(id), &caller)?;
    drop(db);
    Ok(Json(
        json!({"data": bridge::read_with_actor(&app, &c, req.query, actor_kind).await?}),
    ))
}
