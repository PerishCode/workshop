use super::*;
use crate::bridge::channel::im as bridge;
use axum::extract::{Path, Query, State};
use serde::Deserialize;
use time::OffsetDateTime;
use workshop_channel::{gate_content, gate_target, markdown_card, render_card_template};

fn patch_card(message_id: String, card: Value) -> workshop_channel::DeliveryAction {
    workshop_channel::DeliveryAction::PatchCard { message_id, card }
}

async fn recall_live_chat(app: &App, channel: &Channel, chat_id: &str, message_id: &str) {
    crate::bridge::channel::ack::live::close_and_recall_chat_live(
        app,
        channel,
        chat_id,
        Some(message_id),
    )
    .await;
}

async fn recall_patched_live(
    app: &App,
    channel: &Channel,
    live: &workshop_store::channel::live::LiveStatus,
    message_id: &str,
) {
    recall_live_chat(app, channel, &live.chat_id, message_id).await;
}

fn find_live_by_message(
    db: &Store,
    channel_id: ChannelId,
    message_id: &str,
) -> Option<workshop_store::channel::live::LiveStatus> {
    workshop_store::channel::live::find_live_status_by_message_id(db, channel_id, message_id)
        .ok()
        .flatten()
}

#[derive(Debug, Deserialize, Default)]
pub struct DraftQuery {
    pub status: Option<DraftStatus>,
    pub limit: Option<u32>,
}
#[derive(Debug, Deserialize)]
pub struct DraftInput {
    pub target: DraftTarget,
    pub markdown: Option<String>,
    pub title: Option<String>,
    pub card_template: Option<String>,
    pub template_data: Option<Value>,
    pub overwrite_ingress: Option<IngressId>,
    pub author_label: Option<String>,
    pub author_group_id: Option<GroupId>,
    pub author_agent_id: Option<AgentId>,
    pub source_ingress_id: Option<IngressId>,
    pub dedupe_key: Option<String>,
    pub force: Option<bool>,
    pub user_access_token: Option<String>,
    pub identity_mode: Option<String>,
    pub allow_human_identity: Option<bool>,
    #[serde(default)]
    pub actor_kind: Option<ActorKind>,
    #[serde(default)]
    pub footer: Option<String>,
    #[serde(default)]
    pub raw_text: bool,
    #[serde(default)]
    pub preserve_periods: Option<bool>,
}
#[derive(Debug, Deserialize, Default)]
pub struct DiscardInput {
    pub reason: Option<String>,
}
#[derive(Debug, Deserialize, Default)]
pub struct PublishInput {
    #[serde(default)]
    pub user_access_token: Option<String>,
    #[serde(default)]
    pub identity_mode: Option<String>,
    #[serde(default)]
    pub actor_kind: Option<ActorKind>,
}
fn merged(draft: ChannelDraft) -> (StatusCode, Json<Value>) {
    (StatusCode::OK, Json(json!({"draft":draft,"merged":true})))
}

fn active(mode: &Mode, db: &Store) -> Api<(Option<GroupId>, Option<AgentId>, String)> {
    if matches!(mode, Mode::Operator) {
        return Ok((None, None, "Operator".into()));
    }
    let lease = mode.lease(db)?.ok_or(StatusCode::FORBIDDEN)?;
    let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
    Ok((Some(lease.group_id), Some(lease.agent_id), agent.name))
}

pub async fn list(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Query(query): Query<DraftQuery>,
) -> Api {
    let db = app.db.lock().await;
    secretary_reader(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(
        json!({"drafts": db.list_channel_drafts(id, query.status, query.limit.unwrap_or(100))?}),
    ))
}

pub async fn create(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(input): Json<DraftInput>,
) -> Api<(StatusCode, Json<Value>)> {
    let db = app.db.lock().await;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let channel = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let is_user = wants_user_identity(
        input.user_access_token.is_some(),
        input.identity_mode.as_deref(),
        input.actor_kind,
    );
    check_user_write(&mode, &db, id, is_user)?;
    if channel.delivery_policy == DeliveryPolicy::SecretaryOnly {
        outbound(&mode, &db)?;
    }
    let (group, agent, label) = active(&mode, &db)?;
    if let Some(key) = input.dedupe_key.as_deref() {
        let since = (OffsetDateTime::now_utc() - time::Duration::seconds(300))
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        if let Some(mut existing) = db.find_recent_draft_by_dedupe(id, key, &since)? {
            let leader = mode.secretary_leader(&db).ok().flatten().is_some();
            let forced = input.force.unwrap_or(false) && (matches!(mode, Mode::Operator) || leader);
            if existing.status == DraftStatus::Published && !forced {
                return Err(Failure(StatusCode::UNPROCESSABLE_ENTITY, json!({"error":"draft blocked","code":"dedupe_cooldown","reason":"a recent draft was published"}).to_string()));
            }
            if existing.status == DraftStatus::Pending {
                existing.markdown = input.markdown.clone().unwrap_or_default();
                existing.title = input.title.clone();
                existing.card_template = input.card_template.clone();
                existing.template_data = input.template_data.clone();
                existing.gate_verdict = "merged".into();
                existing.gate_reason = Some("merged with recent pending draft".into());
                existing.updated_at = OffsetDateTime::now_utc();
                db.update_channel_draft(&existing)?;
                return Ok(merged(existing));
            }
        }
    }
    let markdown = input.markdown.clone().unwrap_or_default();
    if let Some(kind) = input.card_template.as_deref() {
        render_card_template(
            kind,
            input
                .template_data
                .as_ref()
                .ok_or_else(|| Failure(StatusCode::BAD_REQUEST, "template_data required".into()))?,
        )
        .map_err(|error| Failure(StatusCode::BAD_REQUEST, error.to_string()))?;
    }
    let decision = match gate_content(input.title.as_deref(), &markdown) {
        GateDecision::Allow => gate_target(&input.target),
        value => value,
    };
    if let GateDecision::Block { code, reason } = decision {
        return Err(Failure(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({"error":"draft blocked","code":code,"reason":reason}).to_string(),
        ));
    }
    let now = OffsetDateTime::now_utc();
    let draft = ChannelDraft {
        id: ChannelDraftId::new(),
        channel_id: id,
        status: DraftStatus::Pending,
        author_group_id: input.author_group_id.or(group),
        author_agent_id: input.author_agent_id.or(agent),
        author_label: input.author_label.unwrap_or(label),
        source_ingress_id: input.source_ingress_id,
        dedupe_key: input.dedupe_key,
        target: input.target,
        title: input.title,
        markdown,
        footer: input.footer,
        raw_text: input.raw_text,
        preserve_periods: input.preserve_periods,
        card_template: input.card_template,
        template_data: input.template_data,
        overwrite_ingress: input.overwrite_ingress,
        gate_verdict: "allow".into(),
        gate_reason: None,
        delivery_id: None,
        safe_receipt: None,
        published_by: None,
        published_at: None,
        created_at: now,
        updated_at: now,
    };
    db.create_channel_draft(&draft)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"draft":draft,"merged":false})),
    ))
}

pub async fn show(
    State(app): State<App>,
    mode: Mode,
    Path((id, did)): Path<(ChannelId, ChannelDraftId)>,
) -> Api {
    let db = app.db.lock().await;
    secretary_reader(&mode, &db)?;
    let draft = db
        .get_channel_draft(did)?
        .filter(|value| value.channel_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(json!({"draft":draft})))
}

pub async fn discard(
    State(app): State<App>,
    mode: Mode,
    Path((id, did)): Path<(ChannelId, ChannelDraftId)>,
    Json(input): Json<DiscardInput>,
) -> Api {
    let db = app.db.lock().await;
    let mut draft = db
        .get_channel_draft(did)?
        .filter(|value| value.channel_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    let author = mode
        .secretary_member(&db)?
        .is_some_and(|(agent, _)| Some(agent.id) == draft.author_agent_id);
    if !matches!(mode, Mode::Operator)
        && mode.secretary_leader(&db).ok().flatten().is_none()
        && !author
    {
        return Err(StatusCode::FORBIDDEN.into());
    }
    draft.status = DraftStatus::Discarded;
    draft.gate_reason = input.reason;
    draft.updated_at = OffsetDateTime::now_utc();
    db.update_channel_draft(&draft)?;
    Ok(Json(json!({"draft":draft})))
}

pub async fn publish(
    State(app): State<App>,
    mode: Mode,
    Path((id, did)): Path<(ChannelId, ChannelDraftId)>,
    body: axum::body::Bytes,
) -> Api {
    let input: PublishInput = if body.is_empty() {
        PublishInput::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|_| Failure(StatusCode::BAD_REQUEST, "invalid json".into()))?
    };
    let is_user = wants_user_identity(
        input.user_access_token.is_some(),
        input.identity_mode.as_deref(),
        input.actor_kind,
    );
    let db = app.db.lock().await;
    let (actor_kind, delegated_by) = check_user_write(&mode, &db, id, is_user)?;
    outbound(&mode, &db)?;
    let mut draft = db
        .get_channel_draft(did)?
        .filter(|value| value.channel_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    let decision = match gate_content(draft.title.as_deref(), &draft.markdown) {
        GateDecision::Allow => gate_target(&draft.target),
        value => value,
    };
    if let GateDecision::Block { code, reason } = decision {
        return Err(Failure(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({"error":"draft blocked","code":code,"reason":reason}).to_string(),
        ));
    }
    let channel = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let actor = if matches!(mode, Mode::Operator) {
        "Operator".into()
    } else {
        mode.secretary_envoy(&db)?
            .map(|(_, agent)| agent.name)
            .unwrap_or_else(|| "secretary_envoy".into())
    };
    drop(db);
    let card = if let Some(kind) = draft.card_template.as_deref() {
        render_card_template(
            kind,
            draft
                .template_data
                .as_ref()
                .ok_or(StatusCode::BAD_REQUEST)?,
        )
        .map_err(|error| Failure(StatusCode::BAD_REQUEST, error.to_string()))?
    } else {
        markdown_card(draft.title.as_deref(), &draft.markdown)
    };
    let action = match draft.target.clone() {
        DraftTarget::SendMessage {
            receive_id_type,
            receive_id,
        } => workshop_channel::DeliveryAction::SendMessage {
            receive_id_type,
            receive_id,
            msg_type: "interactive".into(),
            content: card.to_string(),
        },
        DraftTarget::ReplyMessage {
            message_id,
            reply_in_thread,
        } => workshop_channel::DeliveryAction::ReplyMessage {
            message_id,
            msg_type: "interactive".into(),
            content: card.to_string(),
            reply_in_thread,
        },
    };
    let key = format!(
        "draft:{}:{}",
        draft.id,
        draft.updated_at.unix_timestamp_nanos()
    );
    let (action, live_message) = if let Some(ingress_id) = draft.overwrite_ingress {
        let status = app.db.lock().await;
        let live = workshop_store::channel::live::get_live_status(&status, ingress_id)?;
        drop(status);
        if let Some(live) = live.filter(|live| !live.closed && live.channel_id == channel.id) {
            (
                patch_card(live.message_id.clone(), card.clone()),
                Some((ingress_id, live.message_id)),
            )
        } else {
            (action, None)
        }
    } else {
        (action, None)
    };
    let meta_db = app.db.lock().await;
    let (actor_meta, elapsed) = resolve_footer_meta(
        &mode,
        &meta_db,
        draft.author_agent_id,
        draft.overwrite_ingress,
    );
    drop(meta_db);
    let action = prepare_outbound(
        &channel,
        action,
        actor_meta,
        elapsed,
        draft.footer.as_deref(),
        draft.raw_text,
        draft.preserve_periods,
    );
    let patched_message_id = match &action {
        workshop_channel::DeliveryAction::PatchCard { message_id, .. } => Some(message_id.clone()),
        _ => None,
    };
    let intent =
        bridge::deliver_with_actor(&app, &channel, key, action, actor_kind, delegated_by).await?;
    if matches!(
        intent.outcome,
        workshop_core::DeliveryOutcome::Applied { .. }
    ) {
        if let Some((ingress_id, message_id)) = live_message {
            crate::bridge::channel::ack::live::close_and_recall_ingress_live(
                &app,
                &channel,
                ingress_id,
                Some(&message_id),
            )
            .await;
        } else if let Some(message_id) = patched_message_id.as_deref() {
            let live = {
                let db = app.db.lock().await;
                find_live_by_message(&db, channel.id, message_id)
            };
            if let Some(live) = live {
                recall_patched_live(&app, &channel, &live, message_id).await;
            }
        }
    }
    let db = app.db.lock().await;
    draft.delivery_id = Some(intent.intent_id.clone());
    draft.safe_receipt = intent
        .receipt
        .as_ref()
        .and_then(|receipt| receipt.external_message_id.clone());
    if !matches!(
        intent.outcome,
        workshop_core::DeliveryOutcome::Applied { .. }
    ) {
        let (code, reason) = match &intent.outcome {
            workshop_core::DeliveryOutcome::FailedTerminal { code, reason } => {
                draft.updated_at = OffsetDateTime::now_utc();
                (Some(code.clone()), reason.clone())
            }
            workshop_core::DeliveryOutcome::Unknown { reason, .. } => (None, reason.clone()),
            value => (None, format!("delivery outcome: {:?}", value.status())),
        };
        db.update_channel_draft(&draft)?;
        return Err(Failure(
            StatusCode::BAD_GATEWAY,
            json!({"error":reason,"code":code,"draft":draft,"intent":intent}).to_string(),
        ));
    }
    draft.updated_at = OffsetDateTime::now_utc();
    draft.status = DraftStatus::Published;
    draft.published_by = Some(actor);
    draft.published_at = Some(OffsetDateTime::now_utc());
    db.update_channel_draft(&draft)?;
    Ok(Json(json!({"draft":draft,"intent":intent})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_card_header_is_root_only() {
        let card = markdown_card(Some("Title"), "hi");
        assert_eq!(card["header"]["title"]["content"], "Title");
        assert!(card["body"].get("header").is_none());
        assert!(markdown_card(None, "hi").get("header").is_none());
    }
}
