use super::*;

fn inbox_item(group_id: GroupId, post: &Post) -> inbox::Item {
    inbox::Item {
        group_id,
        seq: post.seq,
        author: post.author_label.clone(),
        body: post.body.clone(),
        queued_at: std::time::Instant::now(),
        task: None,
    }
}

fn material_in_group(db: &Store, id: GroupId, mid: MaterialId) -> bool {
    db.get_material(mid)
        .ok()
        .flatten()
        .is_some_and(|m| m.group_id == id)
}

#[derive(Deserialize)]
pub struct Report {
    kind: String,
    summary: String,
    detail: Option<String>,
    wake: Option<bool>,
    #[serde(default)]
    material_ids: Vec<MaterialId>,
    #[serde(default)]
    dispatch_id: Option<DispatchId>,
}

pub async fn report(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(input): Json<Report>,
) -> Api<Json<Value>> {
    let wake = input
        .wake
        .unwrap_or(matches!(input.kind.as_str(), "done" | "blocked" | "decide"));
    if !matches!(
        input.kind.as_str(),
        "progress" | "done" | "blocked" | "decide"
    ) || input.summary.trim().is_empty()
    {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let parent_id = {
        let db = app.db.lock().await;
        mode.operator_or_leader(&db, id)?;
        ensure_active(&db, id)?.parent_group_id
    };
    let Some(parent_id) = parent_id else {
        let notify = wake || input.kind == "done";
        let woke_issuers = if notify {
            routes::group::secretary::notify_completed(
                &app,
                id,
                &input.kind,
                &input.summary,
                input.detail.as_deref(),
                input.kind == "done",
                None,
                input.dispatch_id,
            )
            .await?
        } else {
            false
        };
        if !woke_issuers {
            return Err(StatusCode::BAD_REQUEST.into());
        }
        return Ok(Json(json!({
            "woke_dispatch_issuers": true,
            "woke_parent_leader": false
        })));
    };
    let (parent_id, parent_leader, parent_post, child_post) = {
        let mut db = app.db.lock().await;
        mode.operator_or_leader(&db, id)?;
        let child = ensure_active(&db, id)?;
        let parent = ensure_active(&db, parent_id)?;
        let author = format!("Child · {}", child.title);
        let body = match input.detail.as_deref().filter(|v| !v.trim().is_empty()) {
            Some(detail) => format!(
                "[Child {}] {} ({})\n{}\n\n{}",
                input.kind, child.title, id, input.summary, detail
            ),
            None => format!(
                "[Child {}] {} ({})\n{}",
                input.kind, child.title, id, input.summary
            ),
        };
        let material_ids = input
            .material_ids
            .iter()
            .copied()
            .filter(|mid| material_in_group(&db, id, *mid))
            .collect();
        let leader = parent
            .leader_agent_id
            .and_then(|aid| db.get_agent(aid).ok().flatten())
            .filter(|a| !a.is_retired() && a.active_lease.is_some());
        let parent_post = db.append_post(Post {
            id: PostId::new(),
            seq: 0,
            group_id: parent_id,
            author_agent_id: None,
            author_label: author,
            origin: PostOrigin::System,
            system_event: Some(format!("child_{}", input.kind)),
            body,
            mentions: Vec::new(),
            woke_agent_ids: leader.iter().filter(|_| wake).map(|a| a.id).collect(),
            material_ids,
            created_at: Clock::now_utc(),
        })?;
        let child_post = db.append_post(Post {
            id: PostId::new(),
            seq: 0,
            group_id: id,
            author_agent_id: None,
            author_label: "System".into(),
            origin: PostOrigin::System,
            system_event: Some("reported_to_parent".into()),
            body: format!("Reported {} to parent {}", input.kind, parent.title),
            mentions: Vec::new(),
            woke_agent_ids: Vec::new(),
            material_ids: Vec::new(),
            created_at: Clock::now_utc(),
        })?;
        app.emit(
            &db,
            Some(parent_id),
            EventPayload::PostCreated(parent_post.clone()),
        )?;
        app.emit(&db, Some(id), EventPayload::PostCreated(child_post.clone()))?;
        (parent_id, leader, parent_post, child_post)
    };
    if wake {
        if let Some(ref leader) = parent_leader {
            app.inbox
                .enqueue(leader.id, inbox_item(parent_id, &parent_post), Vec::new());
            inbox::flush(&app, leader.id).await;
        }
    }
    let woke_issuers = if wake || input.kind == "done" {
        let skip = parent_leader.as_ref().map(|l| (parent_id, l.id));
        routes::group::secretary::notify_completed(
            &app,
            id,
            &input.kind,
            &input.summary,
            input.detail.as_deref(),
            input.kind == "done",
            skip,
            input.dispatch_id,
        )
        .await?
    } else {
        false
    };
    Ok(Json(
        json!({"post": parent_post, "parent_group_id": parent_id, "woke_parent_leader": wake && parent_leader.is_some(), "woke_dispatch_issuers": woke_issuers, "child_post": child_post}),
    ))
}
