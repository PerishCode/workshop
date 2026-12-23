use super::Host;
use crate::*;
use tokio::sync::watch;
use workshop_channel::{
    AdmissionDecision, BotSecret, ChannelRuntimeSpec, HostEnvelope, HostEvent, min_quota_pct,
};
pub(crate) fn should_live_status(channel: &Channel, routes: &[ChannelRoute]) -> bool {
    channel.allows_ack_onit()
        && routes.iter().any(|route| {
            route.allow_wake && route.feed_mode == FeedMode::PostAndWake && route.live_status
        })
}
pub(crate) fn should_ack_onit(channel: &Channel, routes: &[ChannelRoute]) -> bool {
    super::ack::filter::should_ack_onit(channel, routes)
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
async fn step(app: &App, item: HostEnvelope) {
    if let Err(err) = handle(app, item).await {
        bridge::log::log_line("channel", &format!("pump error: {err:?}"));
    }
}
pub async fn run(app: App, mut host: Host, mut stop: watch::Receiver<bool>) {
    loop {
        let item = tokio::select! {
            _ = stop.changed() => return,
            item = host.events().recv() => item,
        };
        let Some(item) = item else {
            bridge::log::log_line("channel", "ingress host event stream closed");
            return;
        };
        step(&app, item).await;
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
        HostEvent::CardAction {
            channel_id,
            callback_id,
            payload,
        } => {
            routes::channel::callback::intake::handle_ws_action(
                app,
                channel_id,
                callback_id,
                payload,
            )
            .await
        }
    }
}
async fn status_changed(
    app: &App,
    id: ChannelId,
    status: ChannelStatus,
    error: Option<String>,
) -> Api<()> {
    let clean = error.map(|msg| workshop_channel::sanitize_error(&msg));
    if let Some(ref msg) = clean {
        bridge::log::log_line(
            "channel",
            &format!("channel {id} status={status:?} error={msg}"),
        );
    } else if status == ChannelStatus::Connected {
        bridge::log::log_line("channel", &format!("channel {id} status=Connected"));
    }
    let db = app.db.lock().await;
    let Some(mut channel) = db.get_channel(id)? else {
        return Ok(());
    };
    channel.status = status;
    channel.last_error = clean;
    channel.updated_at = Clock::now_utc();
    db.save_channel(&channel)?;
    let emitted = app.emit(&db, None, EventPayload::ChannelChanged(channel));
    drop(db);
    if status == ChannelStatus::Connected {
        super::ack::resolve::spawn_backfill(app.clone(), id);
    }
    emitted
}
pub(crate) async fn record_error(app: &App, id: ChannelId, status: ChannelStatus, message: String) {
    let clean = workshop_channel::sanitize_error(&message);
    bridge::log::log_line(
        "channel",
        &format!("channel {id} status={status:?} error={clean}"),
    );
    let db = app.db.lock().await;
    let Ok(Some(mut channel)) = db.get_channel(id) else {
        return;
    };
    channel.status = status;
    channel.last_error = Some(clean);
    channel.updated_at = Clock::now_utc();
    if db.save_channel(&channel).is_ok() {
        let _ = app.emit(&db, None, EventPayload::ChannelChanged(channel));
    }
    drop(db);
    let channel = {
        let db = app.db.lock().await;
        db.get_channel(id).ok().flatten()
    };
    if let Some(channel) = channel {
        let _ = super::notify::dispatch_alert(
            app,
            super::notify::ChannelAlert {
                channel_id: id,
                channel_name: channel.name,
                alert_agent_id: channel.alert_agent_id,
                category: "channel_error".into(),
                severity: super::notify::AlertSeverity::High,
                summary: "channel error".into(),
                detail: "channel delivery or connection failed".into(),
                force_leader_fallback: false,
            },
        )
        .await;
    }
}
async fn ingress(app: &App, raw: workshop_channel::RawIngress) -> Api<()> {
    if raw.sender_type == "bot" {
        return Ok(());
    }
    let quota_snapshot = app.quota.snapshot().await;
    let quota_min_pct = min_quota_pct(&quota_snapshot);
    let (prepared, red_light_event) = {
        let db = app.db.lock().await;
        let Some(channel) = db.get_channel(raw.channel_id)? else {
            return Ok(());
        };
        let msg_type = raw.msg_type.clone().unwrap_or_else(|| "text".into());
        let raw_json = raw.raw_payload_json.clone().unwrap_or_default();
        let scan = workshop_channel::scan_inbound(&msg_type, &raw.text, &raw_json);
        let mut risk_flags = raw.risk_flags;
        for flag in scan.flags {
            if !risk_flags.iter().any(|existing| existing == &flag) {
                risk_flags.push(flag);
            }
        }
        let mut event = IngressEvent {
            id: IngressId::new(),
            channel_id: raw.channel_id,
            external_id: raw.external_id,
            chat_id: raw.chat_id,
            chat_type: raw.chat_type,
            root_id: raw.root_id,
            parent_id: raw.parent_id,
            anchor_key: raw.anchor_key,
            sender_id: raw.sender_id,
            sender_name: raw.sender_name,
            sender_type: raw.sender_type,
            mentions: raw.mentions,
            mentioned_bot: raw.mentioned_bot,
            direct_bot_reply: false,
            text: raw.text,
            raw_event_type: raw.raw_event_type,
            msg_type: raw.msg_type,
            raw_payload_json: raw.raw_payload_json,
            risk_flags: risk_flags.clone(),
            matched_route_ids: Vec::new(),
            posted_group_ids: Vec::new(),
            status: IngressStatus::Recorded,
            disposition_reason: None,
            matched_rule_id: None,
            ack_reaction_id: None,
            live_message_id: None,
            live_stages: Vec::new(),
            created_at: Clock::now_utc(),
        };
        let parent_id = event
            .parent_id
            .clone()
            .or_else(|| super::admission::parent_id(event.raw_payload_json.as_deref()));
        let direct_reply = parent_id
            .as_deref()
            .is_some_and(|parent| db.has_outbound_message(channel.id, parent).unwrap_or(false))
            && event.chat_type != "p2p"
            && !event.mentioned_bot
            && !event
                .mentions
                .iter()
                .any(|mention| mention.open_id.as_deref() != channel.bot_open_id.as_deref());
        if direct_reply && !workshop_core::direct_reply_ack(&event.text) {
            event.direct_bot_reply = true;
            event.mentioned_bot = true;
        }
        if !db.record_ingress(&event)? {
            return Ok(());
        }
        let mut red_light_event = None;
        if !risk_flags.is_empty() {
            let sev = scan.severity.unwrap_or(ChannelSecuritySeverity::Warning);
            let code = risk_flags[0].clone();
            let summary = format!("Inbound risk detected: {code}");
            let mut detail = serde_json::json!({"flags": risk_flags, "msg_type": event.msg_type});
            if !scan.rules.is_empty() {
                detail["rules"] = serde_json::json!(scan.rules);
                detail["rule"] = serde_json::json!(scan.rules[0]);
            }
            let sec = super::alert::make_security_event(
                channel.id,
                Some(event.chat_id.clone()),
                event.root_id.clone(),
                "inbound",
                sev,
                ChannelSecurityKind::InboundRisk,
                &code,
                &summary,
                Some(detail.to_string()),
                risk_flags,
                Some(event.id.to_string()),
                event.sender_name.clone(),
            );
            let _ = db.record_security_event(&sec);
            if sec.severity.is_red_light() {
                red_light_event = Some(sec);
            }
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
        db.append_buffer(&event)?;
        event.matched_route_ids = routes.iter().map(|r| r.id).collect();
        let rules = db.list_channel_rules(channel.id)?;
        let breaker = db.channel_breaker_or_default(channel.id)?;
        ((channel, event, routes, rules, breaker), red_light_event)
    };
    let (mut channel, mut event, mut routes, rules, breaker) = prepared;
    super::ack::resolve::on_ingress(app, &channel, &mut event).await;
    for route in routes
        .iter_mut()
        .filter(|route| route.feed_mode == FeedMode::BufferOnly)
    {
        if workshop_channel::admission::signal::allowed(
            &channel.id.to_string(),
            &event.chat_id,
            &route.signal_patterns,
            &event.text,
            route.signal_cooldown_secs.unwrap_or(600),
        ) {
            route.feed_mode = FeedMode::PostAndWake;
            event.disposition_reason = Some("signal_promoted".into());
            if !event.text.starts_with("[Signal] ") {
                event.text = format!("[Signal] {}", event.text);
            }
        }
    }
    if !routes.is_empty()
        && routes
            .iter()
            .all(|route| route.feed_mode == FeedMode::BufferOnly)
    {
        event.status = IngressStatus::Handled0Token;
        event.disposition_reason = Some("buffer_only".into());
        let db = app.db.lock().await;
        db.update_ingress(&event)?;
        return Ok(());
    }
    if super::ack::filter::suppress(app, &mut event).await? {
        return Ok(());
    }
    let silent_candidate = event.direct_bot_reply;
    if !silent_candidate && super::ack::filter::should_ack_onit(&channel, &routes) {
        let owned = app.clone();
        let channel_copy = channel.clone();
        let event_copy = event.clone();
        tokio::spawn(async move {
            super::ack::trigger(&owned, &channel_copy, &event_copy).await;
        });
    }
    if !silent_candidate && should_live_status(&channel, &routes) {
        let owned = app.clone();
        let channel_copy = channel.clone();
        let event_copy = event.clone();
        let group_id = routes
            .iter()
            .find(|route| route.live_status && route.allow_wake)
            .map(|route| route.target_group_id);
        tokio::spawn(async move {
            super::ack::open_live(&owned, &channel_copy, &event_copy, group_id).await;
        });
    }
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
    if matches!(decision, AdmissionDecision::AllowWake { .. }) {
        if let Some(sec) = red_light_event {
            super::alert::red_light(app, &channel, &sec).await;
        }
        super::burst::dispatch(app, &channel, &mut event, &routes).await?;
    }
    {
        let db = app.db.lock().await;
        if let Some(current) = db.get_ingress(event.id)? {
            event.live_message_id = current.live_message_id;
            event.live_stages = current.live_stages;
            if event
                .sender_name
                .as_deref()
                .is_none_or(|s| s.trim().is_empty())
            {
                event.sender_name = current.sender_name;
            }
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
fn build_runtime(
    dir: &std::path::Path,
    db: &Store,
    channel: &Channel,
) -> std::result::Result<ChannelRuntimeSpec, String> {
    let (ciphertext, nonce, _) = db
        .get_channel_secret(channel.id)
        .map_err(|e| format!("channel secret lookup failed: {e}"))?
        .ok_or_else(|| "missing channel secret envelope".to_string())?;
    let value = super::vault::open(dir, channel.id, &ciphertext, &nonce)
        .map_err(|e| format!("channel secret decrypt failed: {}", e.1))?;
    let app_id = value
        .get("app_id")
        .and_then(Value::as_str)
        .ok_or_else(|| "channel secret missing app_id".to_string())?;
    let app_secret = value
        .get("app_secret")
        .and_then(Value::as_str)
        .ok_or_else(|| "channel secret missing app_secret".to_string())?;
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
    let credential = super::vault::ensure_ingress_handle(dir, channel.id, &secret)
        .map_err(|e| format!("channel ingress handle failed: {}", e.1))?;
    drop(secret);
    Ok(ChannelRuntimeSpec {
        channel_id: channel.id,
        name: channel.name.clone(),
        kind: channel.kind,
        api_base: std::env::var("WORKSHOP_FEISHU_API_BASE").ok(),
        app_id: app_id.into(),
        bot_open_id: channel.bot_open_id.clone(),
        credential,
        enabled: channel.mode != ChannelMode::Paused && !channel.is_retired(),
    })
}
pub(crate) async fn sync_channel(app: &App, id: ChannelId) -> std::result::Result<(), String> {
    let channel = {
        let db = app.db.lock().await;
        db.get_channel(id)
            .map_err(|e| format!("channel lookup failed: {e}"))?
    };
    let Some(channel) = channel else {
        return Ok(());
    };
    if channel.is_retired() || channel.mode == ChannelMode::Paused {
        if let Some(host) = super::connect_existing(&app.config.dir).await {
            if let Err(err) = host.remove(id).await {
                let msg = format!("channel host remove failed: {err}");
                bridge::log::log_line("channel", &format!("channel {id} {msg}"));
                return Err(msg);
            }
        }
        return Ok(());
    }
    if !channel.has_credentials {
        record_error(
            app,
            id,
            ChannelStatus::Disconnected,
            "channel credentials required".into(),
        )
        .await;
        return Err("channel credentials required".into());
    }
    let runtime = {
        let db = app.db.lock().await;
        build_runtime(&app.config.dir, &db, &channel)
    };
    let runtime = match runtime {
        Ok(spec) => spec,
        Err(msg) => {
            record_error(app, id, ChannelStatus::Degraded, msg.clone()).await;
            return Err(msg);
        }
    };
    let host = match super::connect(app, u64::MAX).await {
        Ok(Some(host)) => host,
        Ok(None) if super::host_disabled() => {
            let msg = "channel host disabled".to_string();
            record_error(app, id, ChannelStatus::Degraded, msg.clone()).await;
            return Err(msg);
        }
        Ok(None) => return Ok(()),
        Err(err) => {
            let msg = format!("channel host connect failed: {err}");
            record_error(app, id, ChannelStatus::Degraded, msg.clone()).await;
            return Err(msg);
        }
    };
    if let Err(err) = host.upsert(runtime).await {
        let msg = format!("channel host upsert failed: {err}");
        record_error(app, id, ChannelStatus::Degraded, msg.clone()).await;
        return Err(msg);
    }
    super::ack::resolve::spawn_backfill(app.clone(), id);
    Ok(())
}
pub async fn sync(app: &App, host: &Host) -> Api<()> {
    let entries = {
        let db = app.db.lock().await;
        let mut list = Vec::new();
        for channel in db
            .list_channels()?
            .into_iter()
            .filter(|c| !c.is_retired() && c.mode != ChannelMode::Paused && c.has_credentials)
        {
            list.push((channel.id, build_runtime(&app.config.dir, &db, &channel)));
        }
        list
    };
    for (id, item) in entries {
        let runtime = match item {
            Ok(spec) => spec,
            Err(msg) => {
                record_error(app, id, ChannelStatus::Degraded, msg).await;
                continue;
            }
        };
        if let Err(err) = host.upsert(runtime).await {
            record_error(
                app,
                id,
                ChannelStatus::Degraded,
                format!("channel host upsert failed: {err}"),
            )
            .await;
        }
    }
    Ok(())
}
