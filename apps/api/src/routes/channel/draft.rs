use super::*;
use crate::bridge::channel::im as bridge;
use axum::extract::{Path, Query, State};
use serde::Deserialize;
use time::OffsetDateTime;
use workshop_channel::{gate_content, gate_target};

#[derive(Debug, Deserialize, Default)]
pub struct DraftQuery {
    pub status: Option<DraftStatus>,
    pub limit: Option<u32>,
}
#[derive(Debug, Deserialize)]
pub struct DraftInput {
    pub target: DraftTarget,
    pub markdown: String,
    pub title: Option<String>,
    pub author_label: Option<String>,
    pub author_group_id: Option<GroupId>,
    pub author_agent_id: Option<AgentId>,
    pub source_ingress_id: Option<IngressId>,
    pub dedupe_key: Option<String>,
    pub force: Option<bool>,
    pub user_access_token: Option<String>,
    pub identity_mode: Option<String>,
    pub allow_human_identity: Option<bool>,
}
#[derive(Debug, Deserialize, Default)]
pub struct DiscardInput {
    pub reason: Option<String>,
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
    reader(&mode, &db)?;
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
    let (group, agent, label) = active(&mode, &db)?;
    let human =
        input.user_access_token.is_some() || input.identity_mode.as_deref() == Some("human");
    if human && (!matches!(mode, Mode::Operator) || !input.allow_human_identity.unwrap_or(false)) {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if let Some(key) = input.dedupe_key.as_deref() {
        let since = (OffsetDateTime::now_utc() - time::Duration::seconds(300))
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        if let Some(mut existing) = db.find_recent_draft_by_dedupe(id, key, &since)? {
            let forced = input.force.unwrap_or(false)
                && (matches!(mode, Mode::Operator) || mode.secretary_leader(&db)?.is_some());
            if existing.status == DraftStatus::Published && !forced {
                return Err(Failure(StatusCode::UNPROCESSABLE_ENTITY, json!({"error":"draft blocked","code":"dedupe_cooldown","reason":"a recent draft was published"}).to_string()));
            }
            if existing.status == DraftStatus::Pending {
                existing.markdown = input.markdown.clone();
                existing.title = input.title.clone();
                existing.gate_verdict = "merged".into();
                existing.gate_reason = Some("merged with recent pending draft".into());
                existing.updated_at = OffsetDateTime::now_utc();
                db.update_channel_draft(&existing)?;
                return Ok(merged(existing));
            }
        }
    }
    let decision = match gate_content(input.title.as_deref(), &input.markdown) {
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
        markdown: input.markdown,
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
    reader(&mode, &db)?;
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
    if !matches!(mode, Mode::Operator) && mode.secretary_leader(&db)?.is_none() && !author {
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
) -> Api {
    let db = app.db.lock().await;
    let leader = mode.secretary_leader(&db)?.is_some();
    if !matches!(mode, Mode::Operator) && !leader {
        return Err(StatusCode::FORBIDDEN.into());
    }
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
        mode.secretary_leader(&db)?
            .map(|(agent, _)| agent.name)
            .unwrap_or_else(|| "secretary_leader".into())
    };
    drop(db);
    let action = match draft.target.clone() {
        DraftTarget::SendMessage {
            receive_id_type,
            receive_id,
        } => workshop_channel::DeliveryAction::SendMessage {
            receive_id_type,
            receive_id,
            msg_type: "interactive".into(),
            content: serde_json::json!({"schema":"2.0","body":{"elements":[{"tag":"markdown","content":draft.markdown}],"header":{"title":{"tag":"plain_text","content":draft.title.clone().unwrap_or_default()}}}}).to_string(),
        },
        DraftTarget::ReplyMessage {
            message_id,
            reply_in_thread,
        } => workshop_channel::DeliveryAction::ReplyMessage {
            message_id,
            msg_type: "interactive".into(),
            content: serde_json::json!({"schema":"2.0","body":{"elements":[{"tag":"markdown","content":draft.markdown}]}}).to_string(),
            reply_in_thread,
        },
    };
    let intent = bridge::deliver(&app, &channel, format!("draft:{}", draft.id), action).await?;
    let db = app.db.lock().await;
    draft.status = DraftStatus::Published;
    draft.delivery_id = Some(intent.intent_id.clone());
    draft.safe_receipt = intent
        .receipt
        .as_ref()
        .and_then(|receipt| receipt.external_message_id.clone());
    draft.published_by = Some(actor);
    draft.published_at = Some(OffsetDateTime::now_utc());
    draft.updated_at = OffsetDateTime::now_utc();
    db.update_channel_draft(&draft)?;
    Ok(Json(json!({"draft":draft,"intent":intent})))
}
