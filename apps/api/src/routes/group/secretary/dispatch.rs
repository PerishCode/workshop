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
        clone.author_agent_id = None;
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
    if let Some(ingress_id) = item.source_ingress_id {
        let owned = app.clone();
        tokio::spawn(async move {
            crate::bridge::channel::ack::callback::on_dispatch_delivered(&owned, ingress_id).await;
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
    let executive = mode.secretary_executive(&db)?;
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
        issuer_group_id: executive.as_ref().map(|(l, _)| l.group_id),
        issuer_agent_id: executive.as_ref().map(|(l, _)| l.agent_id),
        completed_at: None,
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

fn active_dispatch_recipient(db: &Store, gid: GroupId, aid: Option<AgentId>) -> Option<AgentId> {
    let direct = aid
        .and_then(|id| db.get_agent(id).ok().flatten())
        .filter(|a| !a.is_retired() && a.active_lease.is_some());
    if let Some(agent) = direct {
        return Some(agent.id);
    }
    db.get_group(gid)
        .ok()
        .flatten()
        .and_then(|g| g.leader_agent_id)
        .and_then(|id| db.get_agent(id).ok().flatten())
        .filter(|a| !a.is_retired() && a.active_lease.is_some())
        .map(|a| a.id)
}

fn collect_dispatch_groups(
    app: &App,
    db: &Store,
    target_group_id: GroupId,
    open: Vec<Dispatch>,
    mark_done: bool,
    wake_enabled: bool,
    skip_target: Option<(GroupId, AgentId)>,
    now: Clock,
) -> Api<Vec<(GroupId, Vec<AgentId>, Vec<DispatchId>)>> {
    let mut by_group: Vec<(GroupId, Vec<AgentId>, Vec<DispatchId>)> = Vec::new();
    for mut d in open {
        let Some(igid) = d.issuer_group_id else {
            continue;
        };
        let recipient = if wake_enabled {
            active_dispatch_recipient(db, igid, d.issuer_agent_id)
                .filter(|aid| skip_target != Some((igid, *aid)))
        } else {
            None
        };
        let idx = by_group
            .iter()
            .position(|(g, _, _)| *g == igid)
            .unwrap_or_else(|| {
                by_group.push((igid, Vec::new(), Vec::new()));
                by_group.len() - 1
            });
        by_group[idx].2.push(d.id);
        if let Some(aid) = recipient
            && !by_group[idx].1.contains(&aid)
        {
            by_group[idx].1.push(aid);
        }
        if mark_done {
            d.completed_at = Some(now);
            d.updated_at = now;
            db.update_dispatch(&d)?;
            app.emit(db, Some(target_group_id), EventPayload::DispatchChanged(d))?;
        }
    }
    Ok(by_group)
}

fn dispatch_body(
    kind: &str,
    title: &str,
    target_group_id: GroupId,
    dids: &[DispatchId],
    summary: &str,
    detail: Option<&str>,
) -> String {
    let refs = dids
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    match detail.filter(|v| !v.trim().is_empty()) {
        Some(extra) => {
            format!("[Dispatch {kind}] {title} ({target_group_id}) [{refs}]\n{summary}\n\n{extra}")
        }
        None => format!("[Dispatch {kind}] {title} ({target_group_id}) [{refs}]\n{summary}"),
    }
}

fn enqueue_dispatch_post(app: &App, igid: GroupId, post: &Post, aids: &[AgentId]) {
    for &aid in aids {
        app.inbox.enqueue(
            aid,
            inbox::Item {
                group_id: igid,
                seq: post.seq,
                author: post.author_label.clone(),
                body: post.body.clone(),
                queued_at: std::time::Instant::now(),
                task: None,
            },
            Vec::new(),
        );
    }
}

pub(crate) async fn notify_completed(
    app: &App,
    target_group_id: GroupId,
    kind: &str,
    summary: &str,
    detail: Option<&str>,
    mark_done: bool,
    skip_target: Option<(GroupId, AgentId)>,
    dispatch_id: Option<DispatchId>,
) -> Api<bool> {
    let mut wake_ids = Vec::new();
    let callback_items: Vec<crate::bridge::channel::ack::callback::CallbackItem>;
    {
        let mut db = app.db.lock().await;
        let open: Vec<Dispatch> = db
            .list_dispatches(Some(DispatchStatus::Delivered), Some(target_group_id), 200)?
            .into_iter()
            .filter(|d| d.completed_at.is_none() && d.issuer_group_id.is_some())
            .filter(|d| dispatch_id.is_none_or(|id| d.id == id))
            .collect();
        if open.is_empty() {
            return Ok(false);
        }
        callback_items = crate::bridge::channel::ack::callback::select_callbacks(
            &open,
            dispatch_id,
            None,
            target_group_id,
            kind,
        );
        let title = db
            .get_group(target_group_id)?
            .map(|g| g.title)
            .unwrap_or_else(|| target_group_id.to_string());
        let wake_enabled = crate::bridge::channel::ack::callback::should_wake_kind(
            &db,
            kind,
            target_group_id,
            dispatch_id,
        );
        let now = Clock::now_utc();
        let by_group = collect_dispatch_groups(
            app,
            &db,
            target_group_id,
            open,
            mark_done,
            wake_enabled,
            skip_target,
            now,
        )?;
        for (igid, aids, dids) in by_group {
            let body = dispatch_body(kind, &title, target_group_id, &dids, summary, detail);
            let post = db.append_post(Post {
                id: PostId::new(),
                seq: 0,
                group_id: igid,
                author_agent_id: None,
                author_label: format!("Dispatch · {title}"),
                origin: PostOrigin::System,
                system_event: Some("dispatch_completed".into()),
                body,
                mentions: Vec::new(),
                woke_agent_ids: aids.clone(),
                material_ids: Vec::new(),
                created_at: now,
            })?;
            app.emit(&db, Some(igid), EventPayload::PostCreated(post.clone()))?;
            enqueue_dispatch_post(app, igid, &post, &aids);
            wake_ids.extend(aids);
        }
    }
    for aid in wake_ids.iter().copied() {
        let owned = app.clone();
        tokio::spawn(async move {
            inbox::flush(&owned, aid).await;
        });
    }
    if !callback_items.is_empty() {
        crate::bridge::channel::ack::callback::on_dispatch_callback(
            app,
            callback_items,
            kind,
            summary,
            &wake_ids,
        )
        .await;
    }
    Ok(true)
}
