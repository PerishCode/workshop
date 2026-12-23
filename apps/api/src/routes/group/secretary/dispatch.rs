fn open_live(event: &IngressEvent) -> bool {
    event.live_message_id.is_some()
        && event
            .live_stages
            .last()
            .is_none_or(|stage| stage.state != "done")
}

pub async fn deliver_dispatch(app: &App, id: DispatchId, label: String) -> Api<Dispatch> {
    let mut db = app.db.lock().await;
    let mut item = db.get_dispatch(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if item.status != DispatchStatus::Queued {
        return Err(StatusCode::CONFLICT.into());
    }
    let leader = db
        .get_group(item.target_group_id)?
        .and_then(|g| g.leader_agent_id)
        .and_then(|id| db.get_agent(id).ok().flatten());
    let mentions = if item.wake_target {
        leader
            .as_ref()
            .map(|a| vec![a.name.clone()])
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let woke = if item.wake_target {
        leader
            .as_ref()
            .filter(|a| a.active_lease.is_some())
            .map(|a| vec![a.id])
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let secretary = db.get_secretary_config()?.group_id;
    let mut source_ids = item.material_ids.clone();
    for value in [&item.summary, &item.body] {
        for token in value.split(|c: char| !c.is_ascii_hexdigit() && c != '-') {
            if let Ok(id) = token.parse::<MaterialId>()
                && !source_ids.contains(&id)
            {
                source_ids.push(id);
            }
        }
    }
    let mut materials = Vec::new();
    for material_id in &source_ids {
        let Some(source) = db.get_material(*material_id)? else {
            continue;
        };
        if Some(source.group_id) != secretary {
            continue;
        }
        let mut clone = source;
        clone.id = MaterialId::new();
        clone.group_id = item.target_group_id;
        materials.push(db.create_material(clone)?.id);
    }
    let attached = materials
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    let body = if attached.is_empty() {
        format!("[Dispatch] {}\n\n{}", item.summary, item.body)
    } else {
        format!(
            "[Dispatch] {}\n\n{}\n\n[Attached Materials] {}",
            item.summary,
            item.body,
            attached.join(", ")
        )
    };
    let post = db.append_post(Post {
        id: PostId::new(),
        seq: 0,
        group_id: item.target_group_id,
        author_agent_id: None,
        author_label: label,
        origin: PostOrigin::System,
        system_event: None,
        body,
        mentions,
        woke_agent_ids: woke.clone(),
        material_ids: materials,
        created_at: Clock::now_utc(),
    })?;
    app.emit(
        &db,
        Some(item.target_group_id),
        EventPayload::PostCreated(post.clone()),
    )?;
    let now = Clock::now_utc();
    item.status = DispatchStatus::Delivered;
    item.delivered_post_id = Some(post.id);
    item.delivered_at = Some(now);
    item.updated_at = now;
    db.update_dispatch(&item)?;
    let live_ingress = item.source_ingress_id.or_else(|| {
        secretary.and_then(|group| {
            db.list_ingress(None, Some(group), 20)
                .ok()?
                .into_iter()
                .find(open_live)
                .map(|event| event.id)
        })
    });
    app.emit(
        &db,
        Some(item.target_group_id),
        EventPayload::DispatchChanged(item.clone()),
    )?;
    for aid in woke {
        app.inbox.enqueue(
            aid,
            inbox::Item {
                group_id: item.target_group_id,
                seq: post.seq,
                author: post.author_label.clone(),
                body: post.body.clone(),
                queued_at: std::time::Instant::now(),
                task: None,
            },
            Vec::new(),
        );
        let owned = app.clone();
        tokio::spawn(async move {
            inbox::flush(&owned, aid).await;
        });
    }
    if let Some(ingress_id) = live_ingress {
        let owned = app.clone();
        tokio::spawn(async move {
            crate::bridge::channel::ack::advance_live(
                &owned,
                ingress_id,
                "Dispatched to specialist group",
                None,
            )
            .await;
        });
    }
    Ok(item)
}
pub async fn create_dispatch(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<CreateDispatch>,
) -> Api<(StatusCode, Json<Value>)> {
    let db = app.db.lock().await;
    mode.secretary_executive(&db)?;
    let target = db
        .get_group(input.target_group_id)?
        .ok_or(StatusCode::NOT_FOUND)?;
    if target.is_child() {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    if target.is_retired() {
        return Err(StatusCode::CONFLICT.into());
    }
    if db.get_secretary_config()?.group_id == Some(target.id) {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    if input.summary.trim().is_empty() || input.body.trim().is_empty() {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    if input.trigger == DispatchTrigger::Scheduled && input.deliver_after.is_none() {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let now = Clock::now_utc();
    let item = Dispatch {
        id: DispatchId::new(),
        target_group_id: target.id,
        summary: input.summary.trim().into(),
        body: input.body,
        source_ingress_id: input.source_ingress_id,
        material_ids: input.material_ids,
        trigger: input.trigger,
        deliver_after: input.deliver_after,
        auto_deliver: input.auto_deliver,
        wake_target: input.wake_target,
        status: DispatchStatus::Queued,
        note: input.note,
        delivered_post_id: None,
        created_at: now,
        updated_at: now,
        delivered_at: None,
    };
    db.create_dispatch(&item)?;
    app.emit(
        &db,
        Some(target.id),
        EventPayload::DispatchChanged(item.clone()),
    )?;
    let label = author_label(&db, &mode)?;
    drop(db);
    if item.trigger == DispatchTrigger::Immediate
        || (item.trigger == DispatchTrigger::WhenIdle
            && item.auto_deliver
            && item.deliver_after.map_or(true, |t| t <= now)
            && target_idle(&app, item.target_group_id).await)
    {
        let item = deliver_dispatch(&app, item.id, label).await?;
        let db = app.db.lock().await;
        return Ok((StatusCode::CREATED, Json(dispatch_json(&db, &item)?)));
    }
    Ok((
        StatusCode::CREATED,
        Json(dispatch_json(&*app.db.lock().await, &item)?),
    ))
}
#[derive(Deserialize)]
pub struct DispatchPatch {
    action: Option<String>,
    summary: Option<String>,
    body: Option<String>,
    trigger: Option<DispatchTrigger>,
    #[serde(
        default = "template::missing_opt",
        deserialize_with = "present_clock_opt"
    )]
    deliver_after: Option<Option<Clock>>,
    auto_deliver: Option<bool>,
    wake_target: Option<bool>,
    #[serde(
        default = "template::missing_opt",
        deserialize_with = "template::present_opt"
    )]
    note: Option<Option<String>>,
}
pub async fn patch_dispatch(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<DispatchId>,
    Json(input): Json<DispatchPatch>,
) -> Api {
    let db = app.db.lock().await;
    mode.secretary_executive(&db)?;
    let mut item = db.get_dispatch(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if let Some(action) = input.action.as_deref() {
        if !matches!(action, "cancel" | "deliver") {
            return Err(StatusCode::BAD_REQUEST.into());
        }
        if item.status != DispatchStatus::Queued {
            return Err(StatusCode::CONFLICT.into());
        }
    }
    if let Some(v) = input.summary {
        item.summary = v
    }
    if let Some(v) = input.body {
        item.body = v
    }
    if let Some(v) = input.trigger {
        item.trigger = v
    }
    if let Some(v) = input.deliver_after {
        item.deliver_after = v
    }
    if let Some(v) = input.auto_deliver {
        item.auto_deliver = v
    }
    if let Some(v) = input.wake_target {
        item.wake_target = v
    }
    if let Some(v) = input.note {
        item.note = v
    }
    if input.action.as_deref() == Some("cancel") {
        item.status = DispatchStatus::Cancelled;
        item.updated_at = Clock::now_utc();
        db.update_dispatch(&item)?;
        app.emit(
            &db,
            Some(item.target_group_id),
            EventPayload::DispatchChanged(item.clone()),
        )?;
        return Ok(Json(json!({"dispatch":item})));
    }
    let label = author_label(&db, &mode)?;
    if input.action.as_deref() == Some("deliver") {
        item.updated_at = Clock::now_utc();
        db.update_dispatch(&item)?;
        drop(db);
        let delivered = deliver_dispatch(&app, item.id, label).await?;
        let db = app.db.lock().await;
        return Ok(Json(dispatch_json(&db, &delivered)?));
    }
    item.updated_at = Clock::now_utc();
    db.update_dispatch(&item)?;
    app.emit(
        &db,
        Some(item.target_group_id),
        EventPayload::DispatchChanged(item.clone()),
    )?;
    Ok(Json(json!({"dispatch":item})))
}
