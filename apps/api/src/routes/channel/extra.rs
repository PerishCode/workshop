pub async fn show(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    let db = app.db.lock().await;
    reader(&mode, &db)?;
    let c = db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(
        json!({"channel":c,"routes":db.list_channel_routes(Some(id))?}),
    ))
}
pub async fn routes(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    let db = app.db.lock().await;
    reader(&mode, &db)?;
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
        source_agent_id: None,
        task_id: None,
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
    reader(&mode, &db)?;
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
    reader(&mode, &db)?;
    let e = db.get_ingress(id)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(json!({"event":e})))
}
