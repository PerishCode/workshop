use crate::{App, Clock, EventPayload, bridge::channel::im, inbox};
use std::time::Duration;
use time::OffsetDateTime;
use tokio::sync::watch;
use workshop_channel::{DeliveryAction, build_expired_card};
use workshop_core::{
    Agent, AgentId, ChannelIntake, DeliveryKind, GroupId, IntakeStatus, InteractionStatus, Post,
    PostId, PostOrigin,
};
use workshop_store::Store;

pub(crate) const POLL_INTERVAL: Duration = Duration::from_secs(15);

fn active_agent(db: &Store, raw: &str) -> Option<(GroupId, AgentId)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let agents: Vec<Agent> = db.all_agents().ok()?;
    let matched = if let Ok(id) = trimmed.parse::<AgentId>() {
        agents.into_iter().find(|a| a.id == id)
    } else {
        agents
            .into_iter()
            .find(|a| !a.is_retired() && a.name == trimmed)
    };
    let agent = matched?;
    (!agent.is_retired() && agent.active_lease.is_some()).then_some((agent.group_id, agent.id))
}

pub(crate) async fn emit_intake_callback(
    app: &App,
    intake: &ChannelIntake,
    kind: &str,
    summary: &str,
) {
    let (group_id, wake_id, post, body) = {
        let mut db = app.db.lock().await;
        let preferred = intake
            .notify_agent
            .as_deref()
            .and_then(|raw| active_agent(&db, raw));
        let resolved = preferred.or_else(|| {
            super::callback::resolve_envoy(&db, intake.channel_id, intake.source_ingress_id)
        });
        let fallback_group = db.get_secretary_config().ok().and_then(|c| c.group_id);
        let Some((group_id, wake_id)) = resolved
            .map(|(gid, aid)| (gid, Some(aid)))
            .or_else(|| fallback_group.map(|gid| (gid, None)))
        else {
            return;
        };
        let ingress_part = intake
            .source_ingress_id
            .map(|id| format!(" source_ingress_id={id}"))
            .unwrap_or_default();
        let body = format!(
            "[Ingress Callback kind={kind} channel_id={}{ingress_part} interaction_id={} intake_id={}]\n{}",
            intake.channel_id,
            intake.interaction_id,
            intake.id,
            summary.trim()
        );
        let Ok(post) = db.append_post(Post {
            id: PostId::new(),
            seq: 0,
            group_id,
            author_agent_id: None,
            author_label: "Ingress Callback".into(),
            origin: PostOrigin::System,
            system_event: Some("ingress_callback".into()),
            body: body.clone(),
            mentions: Vec::new(),
            woke_agent_ids: wake_id.into_iter().collect(),
            material_ids: Vec::new(),
            created_at: Clock::now_utc(),
        }) else {
            return;
        };
        let _ = app.emit(&db, Some(group_id), EventPayload::PostCreated(post.clone()));
        (group_id, wake_id, post, body)
    };
    let Some(aid) = wake_id else {
        return;
    };
    let item = inbox::Item {
        group_id,
        seq: post.seq,
        author: post.author_label,
        body,
        queued_at: std::time::Instant::now(),
        task: None,
    };
    app.inbox.enqueue(aid, item, Vec::new());
    let owned = app.clone();
    tokio::spawn(async move {
        inbox::flush(&owned, aid).await;
    });
}

pub(crate) async fn patch_intake_card(
    app: &App,
    intake: &ChannelIntake,
    suffix: &str,
    card: serde_json::Value,
) {
    let Some(message_id) = intake.message_id.clone() else {
        return;
    };
    let channel = {
        let db = app.db.lock().await;
        db.get_channel(intake.channel_id).ok().flatten()
    };
    let Some(channel) = channel else {
        return;
    };
    let key = format!("intake:{}:{suffix}", intake.id);
    let action = DeliveryAction::PatchCard { message_id, card };
    if let Err(err) = im::deliver_kind(app, &channel, key, action, DeliveryKind::Message).await {
        crate::bridge::log::log_line(
            "channel",
            &format!("intake card patch failed {}: {err:?}", intake.id),
        );
    }
}

pub(crate) async fn expire_intake(
    app: &App,
    intake_id: workshop_core::IntakeId,
    now: OffsetDateTime,
) -> bool {
    let updated = {
        let db = app.db.lock().await;
        let Ok(Some(mut intake)) = db.get_intake(intake_id) else {
            return false;
        };
        if intake.status != IntakeStatus::Pending {
            return false;
        }
        intake.status = IntakeStatus::Expired;
        intake.action_nonce.clear();
        intake.updated_at = now;
        intake.resolved_at = Some(now);
        if db.update_intake(&intake).is_err() {
            return false;
        }
        if let Ok(Some(mut item)) = db.get_interaction(intake.interaction_id)
            && !item.status.is_terminal()
        {
            item.status = InteractionStatus::Expired;
            item.updated_at = now;
            item.resolved_at = Some(now);
            let _ = db.update_interaction(&item);
            let _ = app.emit(
                &db,
                Some(item.source_group_id),
                EventPayload::InteractionChanged(item),
            );
        }
        let _ = db.delete_interaction_secret(intake.interaction_id);
        intake
    };
    let card = build_expired_card(&updated.title);
    patch_intake_card(app, &updated, "expired", card).await;
    emit_intake_callback(
        app,
        &updated,
        "intake_expired",
        &format!("intake {} expired; form destroyed", updated.id),
    )
    .await;
    true
}

pub(crate) async fn tick_at(app: &App, now: OffsetDateTime) -> usize {
    let due = {
        let db = app.db.lock().await;
        db.list_expired_pending_intakes(now).unwrap_or_default()
    };
    let mut expired = 0;
    for intake in due {
        if expire_intake(app, intake.id, now).await {
            expired += 1;
        }
    }
    expired
}

pub async fn watch(app: App, mut stop: watch::Receiver<bool>) {
    let mut ticker = tokio::time::interval(POLL_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    ticker.tick().await;
    loop {
        tokio::select! {
            _ = stop.changed() => return,
            _ = ticker.tick() => {
                let _ = tick_at(&app, Clock::now_utc()).await;
            }
        }
    }
}
