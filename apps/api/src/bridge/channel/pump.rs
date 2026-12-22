use super::Host;
use crate::*;
use std::collections::HashMap;
use tokio::sync::watch;
use workshop_channel::{
    AdmissionDecision, BotSecret, ChannelRuntimeSpec, HostEnvelope, HostEvent, min_quota_pct,
};

fn active_ids(agents: Vec<Agent>) -> Vec<AgentId> {
    agents
        .into_iter()
        .filter(|a| !a.is_retired() && a.active_lease.is_some())
        .map(|a| a.id)
        .collect()
}

fn decision_label(decision: &AdmissionDecision) -> &'static str {
    match decision {
        AdmissionDecision::StaticReply { .. } => "static_reply",
        AdmissionDecision::DropSilent { .. } => "drop_silent",
        AdmissionDecision::Quarantined { .. } => "quarantined",
        AdmissionDecision::CircuitBlocked { .. } => "circuit_blocked",
        AdmissionDecision::QuotaShed { .. } => "quota_shed",
        AdmissionDecision::AllowWake { .. } => "allow_wake",
    }
}

pub async fn run(app: App, mut host: Host, mut stop: watch::Receiver<bool>) {
    loop {
        tokio::select! {
            _ = stop.changed() => return,
            item = host.events().recv() => {
                let Some(item) = item else { return };
                let Err(err) = handle(&app, item).await else { continue };
                bridge::log::log_line("channel", &format!("pump error: {err:?}"));
                return;
            }
        }
    }
}

async fn handle(app: &App, item: HostEnvelope) -> Api<()> {
    let _ = std::fs::write(app.config.dir.join("channel.seq"), item.seq.to_string());
    match item.event {
        HostEvent::StatusChanged {
            channel_id,
            status,
            error,
        } => status_changed(app, channel_id, status, error).await,
        HostEvent::Ingress(raw) => ingress(app, raw).await,
        HostEvent::CardAction { .. } => Ok(()),
    }
}

async fn status_changed(
    app: &App,
    id: ChannelId,
    status: ChannelStatus,
    error: Option<String>,
) -> Api<()> {
    let db = app.db.lock().await;
    let Some(mut channel) = db.get_channel(id)? else {
        return Ok(());
    };
    channel.status = status;
    channel.last_error = error;
    channel.updated_at = Clock::now_utc();
    db.save_channel(&channel)?;
    app.emit(&db, None, EventPayload::ChannelChanged(channel))
}

fn wake_targets(db: &Store, group_id: GroupId, wake: bool) -> Api<Vec<AgentId>> {
    if !wake {
        return Ok(Vec::new());
    }
    let agents = db.list_agents(group_id)?;
    let leader = db
        .get_group(group_id)?
        .and_then(|g| g.leader_agent_id)
        .and_then(|id| agents.iter().find(|a| a.id == id))
        .filter(|a| !a.is_retired() && a.active_lease.is_some())
        .map(|a| a.id);
    Ok(leader.map_or_else(|| active_ids(agents), |id| vec![id]))
}

fn dispatch_to_groups(
    app: &App,
    db: &mut Store,
    channel: &Channel,
    event: &mut IngressEvent,
    routes: &[ChannelRoute],
) -> Api<()> {
    let mut groups = HashMap::new();
    for route in routes.iter().filter(|r| r.allow_wake) {
        groups
            .entry(route.target_group_id)
            .or_insert(route.feed_mode == FeedMode::PostAndWake);
        if route.feed_mode == FeedMode::PostAndWake {
            groups.insert(route.target_group_id, true);
        }
    }
    for (group_id, wake) in groups {
        let body = workshop_core::format_board_body(event);
        let targets = wake_targets(db, group_id, wake)?;
        let post = db.append_post(Post {
            id: PostId::new(),
            seq: 0,
            group_id,
            author_agent_id: None,
            author_label: format!("Channel · {}", channel.name),
            origin: PostOrigin::System,
            system_event: Some("channel_ingress".into()),
            body,
            mentions: Vec::new(),
            woke_agent_ids: targets.clone(),
            material_ids: Vec::new(),
            created_at: Clock::now_utc(),
        })?;
        event.posted_group_ids.push(group_id);
        app.emit(db, Some(group_id), EventPayload::PostCreated(post.clone()))?;
        for agent_id in targets {
            let queued = inbox::Item {
                group_id,
                seq: post.seq,
                author: post.author_label.clone(),
                body: post.body.clone(),
                queued_at: std::time::Instant::now(),
                task: None,
            };
            app.inbox.enqueue(agent_id, queued, Vec::new());
            let owned = app.clone();
            tokio::spawn(async move {
                inbox::flush(&owned, agent_id).await;
            });
        }
    }
    Ok(())
}

async fn ingress(app: &App, raw: workshop_channel::RawIngress) -> Api<()> {
    if raw.sender_type == "bot" {
        return Ok(());
    }
    let quota_snapshot = app.quota.snapshot().await;
    let quota_min_pct = min_quota_pct(&quota_snapshot);
    let prepared = {
        let db = app.db.lock().await;
        let Some(channel) = db.get_channel(raw.channel_id)? else {
            return Ok(());
        };
        let mut event = IngressEvent {
            id: IngressId::new(),
            channel_id: raw.channel_id,
            external_id: raw.external_id,
            chat_id: raw.chat_id,
            chat_type: raw.chat_type,
            root_id: raw.root_id,
            anchor_key: raw.anchor_key,
            sender_id: raw.sender_id,
            sender_name: raw.sender_name,
            sender_type: raw.sender_type,
            mentions: raw.mentions,
            mentioned_bot: raw.mentioned_bot,
            text: raw.text,
            raw_event_type: raw.raw_event_type,
            matched_route_ids: Vec::new(),
            posted_group_ids: Vec::new(),
            status: IngressStatus::Recorded,
            disposition_reason: None,
            matched_rule_id: None,
            created_at: Clock::now_utc(),
        };
        if !db.record_ingress(&event)? {
            return Ok(());
        }
        if let Some(alert) = super::alert::parse(&event.text) {
            if super::alert::folded(&db, channel.id, event.id, &alert, event.created_at)? {
                event.status = IngressStatus::AlertFolded;
                event.disposition_reason = Some("alert fingerprint folded".into());
                db.update_ingress(&event)?;
                app.emit(&db, None, EventPayload::ChannelIngress(event))?;
                return Ok(());
            }
            event.text = format!("{}{}", super::alert::metadata(&alert), event.text);
        }
        let routes = db
            .list_channel_routes(Some(channel.id))?
            .into_iter()
            .filter(|r| r.matches(&event))
            .collect::<Vec<_>>();
        event.matched_route_ids = routes.iter().map(|r| r.id).collect();
        let rules = db.list_channel_rules(channel.id)?;
        let breaker = db.channel_breaker_or_default(channel.id)?;
        (channel, event, routes, rules, breaker)
    };
    let (mut channel, mut event, routes, rules, breaker) = prepared;
    let engine = super::admission::engine(&app.config.dir);
    let decision = {
        let mut guard = engine.lock().await;
        guard.evaluate(
            &event,
            &rules,
            &routes,
            &breaker,
            quota_min_pct,
            Clock::now_utc(),
        )
    };
    event.status = decision.ingress_status();
    event.disposition_reason = decision.disposition_reason();
    event.matched_rule_id = decision.matched_rule_id();
    let static_payload = decision.static_payload();
    let label = decision_label(&decision);
    {
        let mut db = app.db.lock().await;
        if matches!(decision, AdmissionDecision::AllowWake { .. }) {
            dispatch_to_groups(app, &mut db, &channel, &mut event, &routes)?;
        }
        db.update_ingress(&event)?;
        channel.last_event_at = Some(Clock::now_utc());
        channel.updated_at = Clock::now_utc();
        db.save_channel(&channel)?;
        app.emit(&db, None, EventPayload::ChannelIngress(event.clone()))?;
        app.emit(&db, None, EventPayload::ChannelChanged(channel.clone()))?;
    }
    if let Some(payload) = static_payload {
        super::admission::dispatch_static_reply(app, &channel, &event, label, payload).await;
    }
    Ok(())
}

pub async fn sync(app: &App, host: &Host) -> Api<()> {
    let db = app.db.lock().await;
    for channel in db
        .list_channels()?
        .into_iter()
        .filter(|c| !c.is_retired() && c.mode != ChannelMode::Paused && c.has_credentials)
    {
        let Some((ciphertext, nonce, _)) = db.get_channel_secret(channel.id)? else {
            continue;
        };
        let value = super::vault::open(&app.config.dir, channel.id, &ciphertext, &nonce)?;
        let Some(app_id) = value.get("app_id").and_then(Value::as_str) else {
            continue;
        };
        let Some(app_secret) = value.get("app_secret").and_then(Value::as_str) else {
            continue;
        };
        let secret = BotSecret {
            app_id: app_id.into(),
            app_secret: app_secret.into(),
            encrypt_key: value
                .get("encrypt_key")
                .and_then(Value::as_str)
                .map(String::from),
            verification_token: value
                .get("verification_token")
                .and_then(Value::as_str)
                .map(String::from),
        };
        let credential = super::vault::ensure_ingress_handle(&app.config.dir, channel.id, &secret)?;
        drop(secret);
        host.upsert(ChannelRuntimeSpec {
            channel_id: channel.id,
            name: channel.name,
            kind: channel.kind,
            api_base: std::env::var("WORKSHOP_FEISHU_API_BASE").ok(),
            app_id: app_id.into(),
            bot_open_id: channel.bot_open_id,
            credential,
            enabled: true,
        })
        .await
        .map_err(|e| Failure(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }
    Ok(())
}
