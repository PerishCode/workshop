use super::*;
use crate::bridge::channel::{ack, im};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use ring::rand::{SecureRandom, SystemRandom};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use time::Duration;
use workshop_channel::{
    DeliveryAction, INTAKE_TTL_DEFAULT, INTAKE_TTL_MAX, INTAKE_TTL_MIN, IntakeOp,
    auth::constant_eq, build_intake_card, intake_json_schema, parse_field_spec,
    parse_intake_callback, validate_field_specs,
};
use workshop_core::{
    ChannelIntake, DeliveryKind, IngressId, IntakeFieldSpec, IntakeId, IntakeStatus, Interaction,
    InteractionId, InteractionPriority, InteractionRoute, InteractionStatus, InteractionTarget,
    TimeoutPolicy,
};

#[derive(Deserialize)]
pub struct CreateIntake {
    pub chat_id: String,
    pub target_open_id: String,
    pub title: String,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub fields: Vec<IntakeFieldSpec>,
    #[serde(default)]
    pub field_specs: Vec<String>,
    #[serde(default)]
    pub ttl_secs: Option<u64>,
    #[serde(default)]
    pub on_timeout: Option<TimeoutPolicy>,
    #[serde(default)]
    pub source_ingress_id: Option<IngressId>,
    #[serde(default)]
    pub overwrite_ingress_id: Option<IngressId>,
    #[serde(default)]
    pub notify_agent: Option<String>,
    #[serde(default)]
    pub consumer_group_id: Option<GroupId>,
}

fn bad(msg: impl Into<String>) -> Failure {
    Failure(StatusCode::BAD_REQUEST, msg.into())
}

fn emit_interaction_changed(app: &App, db: &Store, interaction: &Interaction) -> Api<()> {
    app.emit(
        db,
        Some(interaction.source_group_id),
        EventPayload::InteractionChanged(interaction.clone()),
    )
}

pub fn router() -> axum::Router<App> {
    axum::Router::new()
        .route("/channels/{id}/intakes", post(create))
        .route("/channels/{id}/intakes/{iid}", get(show))
        .route("/channels/{id}/intakes/{iid}/cancel", post(cancel))
        .route("/channels/intakes/{iid}", get(show_any))
        .route("/channels/intakes/{iid}/cancel", post(cancel_any))
}

fn generate_nonce() -> Api<String> {
    let mut bytes = [0u8; 24];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Failure(StatusCode::INTERNAL_SERVER_ERROR, "rng failure".into()))?;
    Ok(hex::encode(bytes))
}

fn parse_fields(req: &CreateIntake) -> Api<Vec<IntakeFieldSpec>> {
    let mut fields = req.fields.clone();
    for raw in &req.field_specs {
        fields.push(parse_field_spec(raw).map_err(|e| bad(e.to_string()))?);
    }
    validate_field_specs(&fields).map_err(|e| bad(e.to_string()))?;
    Ok(fields)
}

fn resolve_source_group(mode: &Mode, db: &Store, channel_id: ChannelId) -> Api<GroupId> {
    if let Some(lease) = mode.lease(db)? {
        return Ok(lease.group_id);
    }
    if let Some(gid) = db.get_secretary_config()?.group_id {
        return Ok(gid);
    }
    if let Some(route) = db.list_channel_routes(Some(channel_id))?.into_iter().next() {
        return Ok(route.target_group_id);
    }
    db.list_groups()?
        .into_iter()
        .next()
        .map(|g| g.id)
        .ok_or_else(|| bad("no group available for intake interaction"))
}

pub(super) fn toast_response(
    status: StatusCode,
    kind: &str,
    message: &str,
    extra: Value,
) -> Response {
    let mut body = Map::new();
    body.insert("toast".into(), json!({"type": kind, "content": message}));
    if let Some(obj) = extra.as_object() {
        for (k, v) in obj {
            body.insert(k.clone(), v.clone());
        }
    }
    (status, Json(Value::Object(body))).into_response()
}

pub async fn create(
    State(app): State<App>,
    mode: Mode,
    Path(channel_id): Path<ChannelId>,
    Json(req): Json<CreateIntake>,
) -> Api<(StatusCode, Json<Value>)> {
    let ttl_secs = req.ttl_secs.unwrap_or(INTAKE_TTL_DEFAULT);
    if !(INTAKE_TTL_MIN..=INTAKE_TTL_MAX).contains(&ttl_secs) {
        return Err(bad(format!(
            "ttl_secs must be between {INTAKE_TTL_MIN} and {INTAKE_TTL_MAX}"
        )));
    }
    if req
        .on_timeout
        .is_some_and(|policy| policy != TimeoutPolicy::Expire)
    {
        return Err(bad("intake on_timeout is locked to expire"));
    }
    let chat_id = req.chat_id.trim();
    let target_open_id = req.target_open_id.trim();
    let title = req.title.trim();
    if chat_id.is_empty() || target_open_id.is_empty() || title.is_empty() {
        return Err(bad("chat_id, target_open_id, and title are required"));
    }
    if title.contains(['\n', '\r']) || title.chars().count() > 80 {
        return Err(bad("title must be single-line and at most 80 characters"));
    }
    let fields = parse_fields(&req)?;
    let action_nonce = generate_nonce()?;
    let now = Clock::now_utc();
    let expires_at = now + Duration::seconds(ttl_secs as i64);
    let schema = intake_json_schema(&fields);
    let (channel, mut intake, overwrite_msg_id) = {
        let db = app.db.lock().await;
        outbound(&mode, &db)?;
        let channel = db.get_channel(channel_id)?.ok_or(StatusCode::NOT_FOUND)?;
        let group_id = resolve_source_group(&mode, &db, channel_id)?;
        let source_agent_id = mode.lease(&db)?.map(|l| l.agent_id);
        let interaction = Interaction {
            id: InteractionId::new(),
            source_group_id: group_id,
            source_agent_id,
            consumer_group_id: req.consumer_group_id,
            task_id: None,
            dispatch_id: None,
            material_id: None,
            target: InteractionTarget::External(format!("channel:{channel_id}:{target_open_id}")),
            holder_group_id: None,
            route: InteractionRoute::Direct,
            priority: InteractionPriority::High,
            title: title.into(),
            facts: vec![format!("Target: {target_open_id}")],
            schema,
            ttl_secs,
            expires_at,
            on_timeout: TimeoutPolicy::Expire,
            action: None,
            status: InteractionStatus::Pending,
            discuss: false,
            redacted_payload: None,
            secret_digests: BTreeMap::new(),
            secret_burned: false,
            note: None,
            resolved_by: None,
            created_at: now,
            updated_at: now,
            resolved_at: None,
        };
        db.create_interaction(&interaction)?;
        let _ = app.emit(
            &db,
            Some(group_id),
            EventPayload::InteractionChanged(interaction.clone()),
        );
        let overwrite_msg_id = req.overwrite_ingress_id.and_then(|iid| {
            workshop_store::channel::live::get_live_status(&db, iid)
                .ok()
                .flatten()
                .map(|live| live.message_id)
        });
        let intake = ChannelIntake {
            id: IntakeId::new(),
            channel_id,
            interaction_id: interaction.id,
            consumer_group_id: req.consumer_group_id,
            chat_id: chat_id.into(),
            target_open_id: target_open_id.into(),
            title: title.into(),
            summary: req.summary.filter(|s| !s.trim().is_empty()),
            fields,
            ttl_secs,
            expires_at,
            on_timeout: TimeoutPolicy::Expire,
            status: IntakeStatus::Pending,
            action_nonce,
            message_id: overwrite_msg_id.clone(),
            source_ingress_id: req.source_ingress_id,
            overwrite_ingress_id: req.overwrite_ingress_id,
            notify_agent: req
                .notify_agent
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            resolved_by_open_id: None,
            redacted_values: Map::new(),
            sealed_secrets: Vec::new(),
            created_at: now,
            updated_at: now,
            resolved_at: None,
        };
        db.create_intake(&intake)?;
        (channel, intake, overwrite_msg_id)
    };
    let card = build_intake_card(&intake);
    let action = match overwrite_msg_id {
        Some(message_id) => DeliveryAction::PatchCard { message_id, card },
        None => DeliveryAction::SendMessage {
            receive_id_type: "chat_id".into(),
            receive_id: intake.chat_id.clone(),
            msg_type: "interactive".into(),
            content: card.to_string(),
        },
    };
    let intent = im::deliver_kind(
        &app,
        &channel,
        format!("intake:{}:open", intake.id),
        action,
        DeliveryKind::Message,
    )
    .await?;
    if let Some(ext_id) = intent.receipt.and_then(|r| r.external_message_id) {
        let db = app.db.lock().await;
        intake.message_id = Some(ext_id);
        intake.updated_at = Clock::now_utc();
        db.update_intake(&intake)?;
    }
    Ok((
        StatusCode::CREATED,
        Json(json!({"intake": intake.sanitized(false)})),
    ))
}

pub async fn show(
    State(app): State<App>,
    mode: Mode,
    Path((channel_id, iid)): Path<(ChannelId, IntakeId)>,
) -> Api {
    let db = app.db.lock().await;
    secretary_reader(&mode, &db)?;
    let intake = db
        .get_intake(iid)?
        .filter(|item| item.channel_id == channel_id)
        .ok_or(StatusCode::NOT_FOUND)?;
    let burned = db
        .get_interaction(intake.interaction_id)?
        .is_some_and(|item| item.secret_burned);
    Ok(Json(json!({"intake": intake.sanitized(burned)})))
}

pub async fn show_any(State(app): State<App>, mode: Mode, Path(iid): Path<IntakeId>) -> Api {
    let db = app.db.lock().await;
    secretary_reader(&mode, &db)?;
    let intake = db.get_intake(iid)?.ok_or(StatusCode::NOT_FOUND)?;
    let burned = db
        .get_interaction(intake.interaction_id)?
        .is_some_and(|item| item.secret_burned);
    Ok(Json(json!({"intake": intake.sanitized(burned)})))
}

pub async fn cancel_linked_intake(app: &App, interaction_id: InteractionId) -> Api<()> {
    let db = app.db.lock().await;
    let intake = db.get_intake_by_interaction(interaction_id)?;
    drop(db);
    if let Some(intake) = intake {
        let _ = cancel_intake(app, intake).await?;
    }
    Ok(())
}

async fn cancel_intake(app: &App, intake: ChannelIntake) -> Api<Response> {
    let now = Clock::now_utc();
    {
        let mut db = app.db.lock().await;
        let Some(mut current) = db.get_intake(intake.id)? else {
            return Err(StatusCode::NOT_FOUND.into());
        };
        if current.status == IntakeStatus::Pending {
            current.status = IntakeStatus::Cancelled;
            current.action_nonce.clear();
            current.resolved_at = Some(now);
            current.updated_at = now;
            db.update_intake(&current)?;
            if let Some(mut interaction) = db.get_interaction(current.interaction_id)? {
                db.delete_interaction_secret(interaction.id)?;
                interaction.status = InteractionStatus::Cancelled;
                interaction.secret_burned = true;
                interaction.resolved_by = Some("cancel".into());
                interaction.resolved_at = Some(now);
                interaction.updated_at = now;
                db.update_interaction(&interaction)?;
                emit_interaction_changed(app, &db, &interaction)?;
            }
            current
        } else {
            current
        }
    };
    let db = app.db.lock().await;
    let current = db.get_intake(intake.id)?.ok_or(StatusCode::NOT_FOUND)?;
    drop(db);
    if current.message_id.is_some() {
        let db = app.db.lock().await;
        if let Some(channel) = db.get_channel(current.channel_id)? {
            drop(db);
            ack::intake::patch_intake_card(
                app,
                &current,
                "cancelled",
                workshop_channel::build_cancelled_card(&current.title),
            )
            .await;
            let _ = channel;
        }
    }
    Ok(Json(json!({"intake": current.sanitized(true)})).into_response())
}

pub async fn cancel(
    State(app): State<App>,
    mode: Mode,
    Path((channel_id, iid)): Path<(ChannelId, IntakeId)>,
) -> Api<Response> {
    let db = app.db.lock().await;
    outbound(&mode, &db)?;
    let intake = db
        .get_intake(iid)?
        .filter(|item| item.channel_id == channel_id)
        .ok_or(StatusCode::NOT_FOUND)?;
    drop(db);
    cancel_intake(&app, intake).await
}

pub async fn cancel_any(
    State(app): State<App>,
    mode: Mode,
    Path(iid): Path<IntakeId>,
) -> Api<Response> {
    let db = app.db.lock().await;
    outbound(&mode, &db)?;
    let intake = db.get_intake(iid)?.ok_or(StatusCode::NOT_FOUND)?;
    drop(db);
    cancel_intake(&app, intake).await
}

async fn handle_action(app: &App, channel_id: ChannelId, payload: &Value) -> Api<Response> {
    let parsed = parse_intake_callback(payload).map_err(|e| bad(e.to_string()))?;
    let intake = {
        let db = app.db.lock().await;
        db.get_intake(parsed.intake_id)?
            .filter(|item| item.channel_id == channel_id)
            .ok_or(StatusCode::NOT_FOUND)?
    };
    let operator = parsed.operator_open_id.as_deref().unwrap_or_default();
    if operator != intake.target_open_id {
        return Ok(toast_response(
            StatusCode::FORBIDDEN,
            "error",
            "仅限指定接收人操作",
            json!({"error": "operator_open_id mismatch"}),
        ));
    }
    if intake.status != IntakeStatus::Pending {
        return Ok(toast_response(
            StatusCode::CONFLICT,
            "error",
            "表单已处理或已失效",
            json!({"error": "intake is not pending", "status": intake.status}),
        ));
    }
    let now = Clock::now_utc();
    if intake.expires_at <= now {
        let _ = ack::intake::expire_intake(app, intake.id, now).await;
        return Ok(toast_response(
            StatusCode::CONFLICT,
            "error",
            "已超时失效（表单已销毁）",
            json!({"error": "intake expired", "status": "expired"}),
        ));
    }
    if !constant_eq(parsed.nonce.as_bytes(), intake.action_nonce.as_bytes()) {
        return Ok(toast_response(
            StatusCode::UNAUTHORIZED,
            "error",
            "校验失败，请勿重复提交",
            json!({"error": "intake nonce mismatch"}),
        ));
    }
    match parsed.op {
        IntakeOp::Cancel => super::submit::process_cancel(app, intake, operator, now).await,
        IntakeOp::Submit => {
            super::submit::process_submit(app, channel_id, intake, &parsed, operator, now).await
        }
    }
}

pub async fn handle_http_action(
    app: &App,
    channel_id: ChannelId,
    payload: &Value,
) -> Api<Response> {
    handle_action(app, channel_id, payload).await
}

pub async fn handle_ws_action(
    app: &App,
    channel_id: ChannelId,
    _callback_id: String,
    payload: Value,
) -> Api<()> {
    let has_intake = payload
        .pointer("/action/value/intake_id")
        .or_else(|| payload.pointer("/event/action/value/intake_id"))
        .is_some();
    if !has_intake {
        return Ok(());
    }
    let _ = handle_action(app, channel_id, &payload).await?;
    Ok(())
}
