pub async fn show(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    let db = app.db.lock().await;
    member_reader(&mode, &db)?;
    let c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(
        json!({"channel":c,"routes":db.list_channel_routes(Some(id))?}),
    ))
}
pub async fn routes(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    let db = app.db.lock().await;
    secretary_reader(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(json!({"routes":db.list_channel_routes(Some(id))?})))
}
fn route_value(id: RouteId, channel: ChannelId, r: RouteInput) -> ChannelRoute {
    let t = now();
    let allow_wake = r.allow_wake.unwrap_or(false);
    let default_feed = if allow_wake {
        FeedMode::PostAndWake
    } else {
        FeedMode::PostOnly
    };
    ChannelRoute {
        id,
        channel_id: channel,
        chat_filter: r.chat_filter.unwrap_or(ChatFilter::Any),
        chat_ids: r.chat_ids.unwrap_or_default(),
        sender_ids: r.sender_ids.unwrap_or_default(),
        require_mention: r.require_mention.unwrap_or(false),
        target_group_id: r.target_group_id.unwrap_or_default(),
        feed_mode: r.feed_mode.unwrap_or(default_feed),
        ack_onit: r.ack_onit.unwrap_or(false),
        live_status: r.live_status.unwrap_or(false),
        allow_wake,
        target_agent_id: None,
        burst_window_ms: r.burst_window_ms,
        context_limit: r.context_limit,
        signal_patterns: r.signal_patterns.unwrap_or_default(),
        signal_cooldown_secs: r.signal_cooldown_secs,
        enabled: r.enabled.unwrap_or(true),
        created_at: t,
        updated_at: t,
    }
}
pub async fn add_route(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<RouteInput>,
) -> Api<(StatusCode, Json<Value>)> {
    let db = app.db.lock().await;
    executive(&mode, &db)?;
    let c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let target_group_id = req.target_group_id.ok_or(StatusCode::BAD_REQUEST)?;
    db.get_group(target_group_id)?
        .ok_or(StatusCode::BAD_REQUEST)?;
    let mut r = route_value(RouteId::new(), id, req.clone());
    r.target_group_id = target_group_id;
    if let Some(raw) = req
        .target_agent_id
        .as_deref()
        .or(req.target_agent.as_deref())
    {
        r.target_agent_id = Some(resolve_agent(&db, target_group_id, raw)?);
    }
    r.validate_for_channel(&c)
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e))?;
    db.save_channel_route(&r)?;
    app.emit(&db, None, EventPayload::ChannelRouteChanged(r.clone()))?;
    Ok((StatusCode::CREATED, Json(json!({"route":r}))))
}
pub async fn update_route(
    State(app): State<App>,
    mode: Mode,
    Path((id, rid)): Path<(ChannelId, RouteId)>,
    Json(req): Json<RouteInput>,
) -> Api {
    let db = app.db.lock().await;
    executive(&mode, &db)?;
    let old = db
        .get_channel_route(rid)?
        .filter(|r| r.channel_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    let mut r = old.clone();
    if let Some(value) = req.chat_filter {
        r.chat_filter = value;
    }
    if let Some(value) = req.chat_ids {
        r.chat_ids = value;
    }
    if let Some(value) = req.sender_ids {
        r.sender_ids = value;
    }
    if let Some(value) = req.require_mention {
        r.require_mention = value;
    }
    if let Some(value) = req.target_group_id {
        db.get_group(value)?.ok_or(StatusCode::BAD_REQUEST)?;
        r.target_group_id = value;
    }
    if let Some(value) = req.feed_mode {
        r.feed_mode = value;
    }
    if let Some(value) = req.ack_onit {
        r.ack_onit = value;
    }
    if let Some(value) = req.live_status {
        r.live_status = value;
    }
    if let Some(value) = req.allow_wake {
        r.allow_wake = value;
    }
    if let Some(value) = req.enabled {
        r.enabled = value;
    }
    if req.burst_window_ms.is_some() {
        r.burst_window_ms = req.burst_window_ms;
    }
    if req.context_limit.is_some() {
        r.context_limit = req.context_limit;
    }
    if let Some(value) = req.signal_patterns {
        r.signal_patterns = value;
    }
    if req.signal_cooldown_secs.is_some() {
        r.signal_cooldown_secs = req.signal_cooldown_secs;
    }
    if req.target_agent_id.is_some() || req.target_agent.is_some() {
        let raw = req
            .target_agent_id
            .as_deref()
            .or(req.target_agent.as_deref())
            .unwrap_or_default();
        r.target_agent_id = Some(resolve_agent(&db, r.target_group_id, raw)?);
    }
    r.created_at = old.created_at;
    let c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    r.validate_for_channel(&c)
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e))?;
    db.save_channel_route(&r)?;
    app.emit(&db, None, EventPayload::ChannelRouteChanged(r.clone()))?;
    Ok(Json(json!({"route":r})))
}
pub async fn delete_route(
    State(app): State<App>,
    mode: Mode,
    Path((id, rid)): Path<(ChannelId, RouteId)>,
) -> Api {
    let db = app.db.lock().await;
    executive(&mode, &db)?;
    db.get_channel_route(rid)?
        .filter(|r| r.channel_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    db.delete_channel_route(rid)?;
    app.emit(
        &db,
        None,
        EventPayload::ChannelRouteDeleted {
            channel_id: id,
            route_id: rid,
        },
    )?;
    Ok(Json(json!({"deleted":true,"route_id":rid})))
}
pub async fn pause(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    change_mode(&app, &mode, id, ChannelMode::Paused).await
}
pub async fn resume(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    req: Option<Json<Resume>>,
) -> Api {
    let c = {
        let db = app.db.lock().await;
        executive(&mode, &db)?;
        let mut c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
        let requested = req.and_then(|Json(value)| value.mode);
        if requested == Some(ChannelMode::Paused) {
            return Err(Failure(
                StatusCode::BAD_REQUEST,
                "resume mode cannot be paused".into(),
            ));
        }
        c.mode = requested.unwrap_or_else(|| {
            if c.mode != ChannelMode::Paused {
                c.mode
            } else if c.delivery_policy != DeliveryPolicy::Disabled {
                ChannelMode::IngressAndDelivery
            } else {
                ChannelMode::IngressOnly
            }
        });
        c.status = ChannelStatus::Connecting;
        c.last_error = None;
        c.updated_at = now();
        db.save_channel(&c)?;
        app.emit(&db, None, EventPayload::ChannelChanged(c.clone()))?;
        c
    };
    synced(&app, id, c).await
}
async fn change_mode(app: &App, mode: &Mode, id: ChannelId, value: ChannelMode) -> Api {
    let c = {
        let db = app.db.lock().await;
        executive(mode, &db)?;
        let mut c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
        c.mode = value;
        c.status = if value == ChannelMode::Paused {
            ChannelStatus::Paused
        } else {
            ChannelStatus::Connecting
        };
        c.updated_at = now();
        db.save_channel(&c)?;
        app.emit(&db, None, EventPayload::ChannelChanged(c.clone()))?;
        c
    };
    synced(app, id, c).await
}
pub async fn retire(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    let c = {
        let db = app.db.lock().await;
        admin(&mode, &db)?;
        let mut c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
        c.status = ChannelStatus::Retired;
        c.retired_at = Some(now());
        c.updated_at = now();
        db.save_channel(&c)?;
        if db.get_channel_secret(id)?.is_some() {
            db.delete_channel_secret(id)?;
        }
        channel::vault::delete_channel(&app.config.dir, id);
        app.emit(&db, None, EventPayload::ChannelChanged(c.clone()))?;
        c
    };
    synced(&app, id, c).await
}
pub async fn onboard(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<Onboard>,
) -> Api<(StatusCode, Json<Value>)> {
    let db = app.db.lock().await;
    executive(&mode, &db)?;
    let c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let mut properties = json!({"app_id":{"type":"string"},"app_secret":{"type":"string","writeOnly":true,"format":"secret"},"bot_open_id":{"type":"string"},"admin_open_id":{"type":"string"},"encrypt_key":{"type":"string","writeOnly":true,"format":"secret"},"verification_token":{"type":"string","writeOnly":true,"format":"secret"}});
    for (key, value) in [
        ("app_id", c.app_id.as_deref()),
        ("bot_open_id", c.bot_open_id.as_deref()),
        ("admin_open_id", c.admin_open_id.as_deref()),
    ] {
        if let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) {
            properties[key]["default"] = json!(value);
        }
    }
    let schema =
        json!({"type":"object","properties":properties,"required":["app_id","app_secret"]});
    let t = now();
    let i = Interaction {
        id: InteractionId::new(),
        source_group_id: db
            .get_secretary_config()?
            .group_id
            .or_else(|| db.list_groups().ok().and_then(|v| v.first().map(|g| g.id)))
            .ok_or(StatusCode::BAD_REQUEST)?,
        consumer_group_id: None,
        source_agent_id: None,
        task_id: None,
        dispatch_id: None,
        material_id: None,
        target: InteractionTarget::Operator,
        holder_group_id: None,
        route: InteractionRoute::Direct,
        priority: InteractionPriority::Normal,
        title: req
            .title
            .unwrap_or_else(|| format!("Onboard channel · {}", c.name)),
        facts: Vec::new(),
        schema,
        ttl_secs: req.ttl_secs.unwrap_or(INTERACT_TTL_DEFAULT),
        expires_at: t
            + time::Duration::seconds(req.ttl_secs.unwrap_or(INTERACT_TTL_DEFAULT) as i64),
        on_timeout: TimeoutPolicy::Hold,
        action: Some(InteractionAction::OnboardChannel {
            channel_id: Some(id),
            name: Some(c.name),
            mode: Some(c.mode),
            delivery_policy: Some(c.delivery_policy),
        }),
        status: InteractionStatus::Pending,
        discuss: false,
        redacted_payload: None,
        secret_digests: Default::default(),
        secret_burned: false,
        note: None,
        resolved_by: None,
        created_at: t,
        updated_at: t,
        resolved_at: None,
    };
    db.create_interaction(&i)?;
    Ok((StatusCode::CREATED, Json(json!({"interaction":i}))))
}
pub async fn ingress(State(app): State<App>, mode: Mode, Query(q): Query<IngressQuery>) -> Api {
    let db = app.db.lock().await;
    let caller = member_reader(&mode, &db)?;
    let chat = q
        .chat_id
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    if chat.is_none()
        && q.ingress_id.is_none()
        && let Some(actor) = isolated_envoy(&mode, &db)?
    {
        return Err(reject_unscoped_envoy(
            &db,
            q.channel_id,
            actor,
            "envoy_unscoped_ingress",
        ));
    }
    enforce_read_limit(&app, &db, q.channel_id, &caller)?;
    Ok(Json(json!({
        "events": db.list_ingress_filtered(
            q.channel_id,
            q.group_id,
            chat,
            q.ingress_id,
            q.limit.unwrap_or(200).min(1000)
        )?
    })))
}
pub async fn event(State(app): State<App>, mode: Mode, Path(id): Path<IngressId>) -> Api {
    let db = app.db.lock().await;
    let caller = member_reader(&mode, &db)?;
    let e = db.get_ingress(id)?.ok_or(StatusCode::NOT_FOUND)?;
    enforce_read_limit(&app, &db, Some(e.channel_id), &caller)?;
    let profile = db
        .get_person_by_channel(
            Some(&e.sender_id),
            (e.chat_type == "p2p").then_some(e.chat_id.as_str()),
        )?
        .map(|person| PersonProfileSummary::from(&person));
    Ok(Json(json!({"event":e, "sender_profile": profile})))
}

#[derive(Deserialize)]
pub struct ProgressInput {
    pub ingress_id: IngressId,
    pub label: String,
    #[serde(default)]
    pub eta: Option<String>,
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
}

fn progress_allowed(mode: &Mode, db: &Store, channel: &Channel) -> Api<bool> {
    if matches!(mode, Mode::Operator) {
        return Ok(true);
    }
    if mode.secretary_member(db).is_ok() {
        return Ok(true);
    }
    let Some(lease) = mode.lease(db)? else {
        return Ok(false);
    };
    if channel.alert_agent_id == Some(lease.agent_id) {
        return Ok(true);
    }
    let bound = db
        .list_channel_routes(Some(channel.id))?
        .into_iter()
        .filter(|r| r.enabled)
        .any(|r| {
            r.target_agent_id == Some(lease.agent_id)
                || (r.target_agent_id.is_none() && r.target_group_id == lease.group_id)
        });
    Ok(bound)
}

async fn run_progress(
    app: App,
    mode: Mode,
    path_channel: Option<ChannelId>,
    req: ProgressInput,
) -> Api {
    let label = req.label.trim();
    if label.is_empty() {
        return Err(Failure(StatusCode::BAD_REQUEST, "label required".into()));
    }
    let eta = req
        .eta
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(String::from);
    let requested = path_channel.or(req.channel_id);
    let (channel_id, sealed) = {
        let db = app.db.lock().await;
        let live = workshop_store::channel::live::get_live_status(&db, req.ingress_id)?
            .ok_or(StatusCode::NOT_FOUND)?;
        if requested.is_some_and(|cid| cid != live.channel_id) {
            return Err(StatusCode::NOT_FOUND.into());
        }
        let channel = db
            .get_channel(live.channel_id)?
            .ok_or(StatusCode::NOT_FOUND)?;
        if !progress_allowed(&mode, &db, &channel)? {
            return Err(StatusCode::FORBIDDEN.into());
        }
        let is_sealed = live.closed || live.stages.last().is_some_and(|s| s.state == "done");
        (live.channel_id, is_sealed)
    };
    let preview_stage = workshop_core::LiveStageEntry {
        label: label.to_string(),
        state: "active".into(),
        at: now()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
        detail: None,
        eta: eta.clone(),
    };
    let card = crate::bridge::channel::ack::status_card_with_meta(
        label,
        &[preview_stage],
        None,
        eta.as_deref(),
        now(),
    );
    let check_action = workshop_channel::DeliveryAction::PatchCard {
        message_id: "progress-check".into(),
        card,
    };
    if let Err(violation) =
        workshop_channel::delivery::cage::Ironcage::global().check_content(&check_action)
    {
        return Err(Failure(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({
                "error": "progress blocked",
                "code": violation.code,
                "reason": violation.reason
            })
            .to_string(),
        ));
    }
    if sealed {
        return Ok(Json(json!({
            "status": "sealed",
            "closed": true,
            "patched": false,
            "ingress_id": req.ingress_id,
            "channel_id": channel_id,
        })));
    }
    let intent = crate::bridge::channel::ack::advance_live_with_meta(
        &app,
        req.ingress_id,
        label,
        None,
        eta.as_deref(),
    )
    .await;
    Ok(Json(json!({
        "status": "updated",
        "closed": false,
        "patched": intent.is_some(),
        "ingress_id": req.ingress_id,
        "channel_id": channel_id,
        "label": label,
        "eta": eta,
        "intent": intent,
    })))
}

pub async fn progress_by_channel(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<ProgressInput>,
) -> Api {
    run_progress(app, mode, Some(id), req).await
}

pub async fn progress_auto(
    State(app): State<App>,
    mode: Mode,
    Json(req): Json<ProgressInput>,
) -> Api {
    run_progress(app, mode, None, req).await
}
