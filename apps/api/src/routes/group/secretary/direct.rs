const READONLY_TEMPLATES: &[&str] = &["pi-check", "pi-light", "codex-light", "agy-light"];

const READONLY_GUARDRAIL: &str = "Read-only audit fast lane. Never edit files, commit, push, merge PRs, or mutate external state. Inspect only what the dispatch specifies and submit findings with `workshop task submit` (without `--wake`). If blocked or write access is required, escalate with `workshop interact create` or post `@Leader --wake` on the board.";

fn normalize_readonly_template(direct_readonly: bool, raw: Option<&str>) -> Api<Option<String>> {
    let trimmed = raw.map(str::trim).filter(|s| !s.is_empty());
    if !direct_readonly {
        if trimmed.is_some() {
            return Err(Failure(
                StatusCode::BAD_REQUEST,
                "readonly_template requires direct_readonly=true".into(),
            ));
        }
        return Ok(None);
    }
    let selected = trimmed.unwrap_or("pi-check");
    if !READONLY_TEMPLATES.contains(&selected) {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            format!(
                "readonly_template must be one of: {}",
                READONLY_TEMPLATES.join(", ")
            ),
        ));
    }
    Ok(Some(selected.into()))
}

fn resolve_readonly_template(db: &Store, requested: &str) -> String {
    if db.find_template(requested).ok().flatten().is_some() {
        return requested.into();
    }
    if requested == "pi-check" {
        for fallback in ["pi-light", "agy-light", "codex-light"] {
            if db.find_template(fallback).ok().flatten().is_some() {
                return fallback.into();
            }
        }
    }
    requested.into()
}

fn target_readonly_cwd(db: &Store, target_group_id: GroupId) -> Option<std::path::PathBuf> {
    db.get_group(target_group_id)
        .ok()
        .flatten()
        .and_then(|g| g.leader_agent_id)
        .and_then(|id| db.get_agent(id).ok().flatten())
        .and_then(|a| a.cwd.or(a.repo_root))
}

fn direct_trace_body(
    summary: &str,
    body: &str,
    leaf_id: AgentId,
    materials: &[MaterialId],
) -> String {
    if materials.is_empty() {
        return format!("[Dispatch · Direct Read-Only] {summary} (leaf={leaf_id})\n\n{body}");
    }
    let attached = materials
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "[Dispatch · Direct Read-Only] {summary} (leaf={leaf_id})\n\n{body}\n\n[Attached Materials] {attached}"
    )
}

pub(crate) async fn deliver_direct_readonly(
    app: &App,
    item: Dispatch,
    label: String,
) -> Api<Dispatch> {
    let (template, cwd, source_ids, secretary) = {
        let db = app.db.lock().await;
        let requested = item.readonly_template.as_deref().unwrap_or("pi-check");
        let template = resolve_readonly_template(&db, requested);
        let cwd = target_readonly_cwd(&db, item.target_group_id);
        let source_ids = collect_dispatch_material_ids(&item);
        let secretary = db.get_secretary_config()?.group_id;
        (template, cwd, source_ids, secretary)
    };
    let short_id = uuid::Uuid::new_v4().simple().to_string();
    let spec = serde_json::from_value(json!({
        "template": template,
        "name": format!("readonly-{}", &short_id[..8]),
        "tags": ["read-only", "direct-readonly"],
        "context": READONLY_GUARDRAIL,
        "cwd": cwd,
        "worktree": false,
        "task_kind": "investigate"
    }))
    .map_err(|_| {
        Failure(
            StatusCode::BAD_REQUEST,
            "invalid direct-readonly spec".into(),
        )
    })?;
    let spawned = crate::routes::agent::spawn(
        State(app.clone()),
        Mode::Operator,
        Path(item.target_group_id),
        Json(spec),
    )
    .await?;
    let leaf_id = spawned.1["agent"]["id"]
        .as_str()
        .ok_or(Failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "spawn response missing agent id".into(),
        ))?
        .parse::<AgentId>()
        .map_err(|_| Failure(StatusCode::INTERNAL_SERVER_ERROR, "invalid agent id".into()))?;
    let (updated, task_post, notice) = {
        let mut db = app.db.lock().await;
        let mut latest = db.get_dispatch(item.id)?.ok_or(StatusCode::NOT_FOUND)?;
        if latest.status != DispatchStatus::Queued {
            return Err(StatusCode::CONFLICT.into());
        }
        let materials = match secretary {
            Some(sec) => {
                clone_materials_between(&mut db, sec, latest.target_group_id, &source_ids)?
            }
            None => Vec::new(),
        };
        let now = Clock::now_utc();
        let trace_body = direct_trace_body(&latest.summary, &latest.body, leaf_id, &materials);
        let trace_post = db.append_post(Post {
            id: PostId::new(),
            seq: 0,
            group_id: latest.target_group_id,
            author_agent_id: None,
            author_label: label,
            origin: PostOrigin::System,
            system_event: Some("dispatch_direct_readonly".into()),
            body: trace_body,
            mentions: Vec::new(),
            woke_agent_ids: Vec::new(),
            material_ids: materials.clone(),
            created_at: now,
        })?;
        app.emit(
            &db,
            Some(latest.target_group_id),
            EventPayload::PostCreated(trace_post.clone()),
        )?;
        let task = Task {
            id: TaskId::new(),
            group_id: latest.target_group_id,
            kind: TaskKind::Investigate,
            assignee_agent_id: leaf_id,
            issuer_agent_id: None,
            status: TaskStatus::Open,
            repair_budget: 1,
            repair_count: 0,
            title: format!("[Direct Read-Only] {}", latest.summary),
            summary: Some(format!("{READONLY_GUARDRAIL}\n\n{}", latest.body)),
            material_ids: materials.clone(),
            verdict: None,
            item_id: None,
            parent_task_id: None,
            phase: TaskPhase::Queued,
            progress: None,
            status_note: None,
            steps: Vec::new(),
            started_at: Some(now),
            submitted_at: None,
            settled_at: None,
            created_at: now,
            updated_at: now,
        };
        db.create_task(&task)?;
        app.emit(
            &db,
            Some(latest.target_group_id),
            EventPayload::TaskChanged(task.clone()),
        )?;
        let task_post = crate::routes::board::system_post(
            app,
            &mut db,
            latest.target_group_id,
            "task_assigned",
            format!("@{leaf_id} {}", task.title),
            Vec::new(),
            vec![leaf_id],
            materials,
        )?;
        let notice = inbox::TaskNotice {
            id: task.id,
            kind: "investigate".into(),
            action: "assigned".into(),
            actor: "Dispatch".into(),
            title: task.title.clone(),
            detail: task.summary.clone(),
        };
        latest.status = DispatchStatus::Delivered;
        latest.delivered_post_id = Some(trace_post.id);
        latest.delivered_at = Some(now);
        latest.direct_agent_id = Some(leaf_id);
        latest.direct_task_id = Some(task.id);
        latest.updated_at = now;
        db.update_dispatch(&latest)?;
        app.emit(
            &db,
            Some(latest.target_group_id),
            EventPayload::DispatchChanged(latest.clone()),
        )?;
        (latest, task_post, notice)
    };
    app.inbox.enqueue(
        leaf_id,
        inbox::Item {
            group_id: updated.target_group_id,
            seq: task_post.seq,
            author: task_post.author_label,
            body: task_post.body,
            queued_at: std::time::Instant::now(),
            task: Some(notice),
        },
        Vec::new(),
    );
    let owned = app.clone();
    tokio::spawn(async move {
        inbox::flush(&owned, leaf_id).await;
    });
    if let Some(ingress_id) = updated.source_ingress_id {
        let owned = app.clone();
        tokio::spawn(async move {
            crate::bridge::channel::ack::callback::on_dispatch_delivered(&owned, ingress_id).await;
        });
    }
    Ok(updated)
}
