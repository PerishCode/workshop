use super::secretary::RadarQuery;
use super::*;
use axum::extract::Query;

#[derive(Default, Deserialize)]
pub struct PulseQuery {
    #[serde(default)]
    ack: bool,
    #[serde(default = "default_true")]
    include_quota: bool,
}

fn default_true() -> bool {
    true
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.into();
    }
    let mut cut: String = text.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

fn post_item(p: Post) -> Value {
    json!({
        "id": p.id,
        "seq": p.seq,
        "author_label": p.author_label,
        "origin": p.origin,
        "mentions": p.mentions,
        "body": clip(&p.body, 240),
        "created_at": rfc3339(p.created_at),
    })
}

fn interaction_item(i: Interaction) -> Value {
    json!({
        "id": i.id,
        "title": i.title,
        "target": i.target,
        "route": i.route,
        "priority": i.priority,
        "source_group_id": i.source_group_id,
        "expires_at": rfc3339(i.expires_at),
        "on_timeout": i.on_timeout,
    })
}

fn slow_turn_item(t: &SlowHumanTurn) -> Value {
    json!({
        "turn_id": t.turn_id,
        "group_id": t.group_id,
        "agent_id": t.agent_id,
        "agent_name": clip(&t.agent_name, 48),
        "duration_ms": t.duration_ms,
        "tool_calls": t.tool_calls,
        "started_at": t.started_at,
    })
}

fn streak_alert_item(a: &LeaderStreakAlert) -> Value {
    json!({
        "turn_id": a.turn_id,
        "group_id": a.group_id,
        "agent_id": a.agent_id,
        "tool_calls": a.tool_calls,
        "read_calls": a.read_calls,
        "duration_ms": a.duration_ms,
        "started_at": a.started_at,
    })
}

fn inspection_item(i: GroupInspection) -> Value {
    json!({
        "id": i.id,
        "group_id": i.group_id,
        "status": i.status,
        "material_id": i.material_id,
        "summary": i.summary.as_deref().map(|s| clip(s, 160)),
        "ended_at": i.ended_at.map(rfc3339),
    })
}

fn control_summary(dash: &Dashboard) -> Value {
    let latency = &dash.human_turn_latency;
    let streaks = &dash.leader_tool_streak_alerts;
    let slow_turns: Vec<Value> = latency
        .slow_turns
        .iter()
        .take(3)
        .map(slow_turn_item)
        .collect();
    let recent: Vec<Value> = streaks
        .recent
        .iter()
        .take(3)
        .map(streak_alert_item)
        .collect();
    json!({
        "window": dash.window,
        "human_turn_latency": {
            "sample_count": latency.sample_count,
            "p50_ms": latency.p50_ms,
            "p90_ms": latency.p90_ms,
            "max_ms": latency.max_ms,
            "threshold_ms": latency.threshold_ms,
            "slow_count": latency.slow_count,
            "slow_turns": slow_turns,
        },
        "leader_tool_streak_alerts": {
            "tool_budget": streaks.tool_budget,
            "over_budget_turns": streaks.over_budget_turns,
            "read_heavy_turns": streaks.read_heavy_turns,
            "recent": recent,
        },
        "compact_recovery_overhead": dash.compact_recovery_overhead,
    })
}

pub async fn get(State(app): State<App>, mode: Mode, Query(q): Query<PulseQuery>) -> Api {
    let db = app.db.lock().await;
    let member = if matches!(mode, Mode::Operator) {
        None
    } else {
        mode.secretary_member(&db)?
    };
    let secretary = db
        .get_secretary_config()?
        .group_id
        .ok_or(StatusCode::NOT_FOUND)?;
    let agent_id = member.as_ref().map(|(agent, _)| agent.id);
    let cursor = agent_id
        .and_then(|id| db.get_cursor(id).ok().flatten())
        .map(|c| c.last_seq)
        .unwrap_or(0);
    let posts = db.list_posts(secretary, cursor)?;
    let unread_total = posts.len();
    let latest = posts.last().map(|p| p.seq).unwrap_or(cursor);
    let acked_seq = if q.ack {
        if let Some(id) = agent_id {
            crate::routes::board::advance_cursor(&app, &db, secretary, id, latest)?;
        }
        Some(latest)
    } else {
        None
    };
    let start = posts.len().saturating_sub(20);
    let unread_posts: Vec<Value> = posts.into_iter().skip(start).map(post_item).collect();
    let pending_interactions: Vec<Value> = db
        .list_interactions(Some(InteractionStatus::Pending), None, None, 200)?
        .into_iter()
        .map(interaction_item)
        .collect();
    let dashboard = db.dashboard_in_window(None, DashboardWindow::Hours24)?;
    let control_telemetry = control_summary(&dashboard);
    let canary_comparison = &dashboard.canary_comparison;
    let tier_alerts: Vec<Value> = dashboard
        .tier_overprovisioning_alerts
        .iter()
        .take(3)
        .map(|a| {
            json!({
                "kind": a.kind,
                "group_id": a.group_id,
                "group_title": clip(&a.group_title, 48),
                "agent_id": a.agent_id,
                "agent_name": a.agent_name.as_deref().map(|s| clip(s, 48)),
                "detail": clip(&a.detail, 160),
            })
        })
        .collect();
    let recent_inspections: Vec<Value> = db
        .list_recent_inspections(20)?
        .into_iter()
        .filter(|i| {
            matches!(
                i.status.as_str(),
                INSPECTION_STATUS_COMPLETED | INSPECTION_STATUS_RUNNING
            )
        })
        .take(3)
        .map(inspection_item)
        .collect();
    drop(db);
    let radar = crate::routes::group::secretary::radar(
        State(app.clone()),
        mode,
        Query(RadarQuery {
            include_quota: false,
        }),
    )
    .await?;
    let daemon = crate::routes::system::health::daemon(State(app.clone())).await?;
    let mut out = json!({
        "unread_total": unread_total,
        "unread_posts": unread_posts,
        "pending_interactions": pending_interactions,
        "radar": radar.0,
        "daemon": daemon.0,
        "control_telemetry": control_telemetry,
        "canary_comparison": canary_comparison,
        "tier_overprovisioning_alerts": tier_alerts,
        "recent_inspections": recent_inspections,
    });
    if let Some(seq) = acked_seq {
        out["acked_seq"] = json!(seq);
    }
    if q.include_quota {
        let Json(value) = crate::routes::dashboard::quota::show(app).await?;
        out["radar"]["quota"] = value["quota"].clone();
        out["quota_sweetspot"] = value["quota_sweetspot"].clone();
    }
    Ok(Json(out))
}

#[derive(Default, Deserialize)]
pub struct TurnsQuery {
    agent_id: Option<AgentId>,
    before: Option<i64>,
    after: Option<i64>,
    limit: Option<usize>,
}
pub async fn turns(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Query(q): Query<TurnsQuery>,
) -> Api {
    if q.before.is_some() && q.after.is_some() {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    let limit = q.limit.unwrap_or(30).clamp(1, 100);
    let page = db.list_turns_page(id, q.agent_id, q.before, q.after, limit)?;
    Ok(Json(json!({
        "turns": page.items,
        "has_older": page.has_older,
        "has_newer": page.has_newer,
        "oldest_cursor": page.oldest_cursor,
        "newest_cursor": page.newest_cursor,
    })))
}
pub async fn turn(
    State(app): State<App>,
    mode: Mode,
    Path((id, tid)): Path<(GroupId, TurnId)>,
) -> Api {
    let db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    let item = db
        .get_turn(tid)?
        .filter(|t| t.group_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(json!({"turn": item})))
}
#[derive(Default, Deserialize)]
pub struct PostsQuery {
    since_seq: Option<i64>,
    after_seq: Option<i64>,
    before_seq: Option<i64>,
    before: Option<String>,
    after: Option<String>,
    limit: Option<usize>,
    q: Option<String>,
    full: Option<bool>,
}
fn parse_post_cursor(db: &Store, group_id: GroupId, raw: &str) -> Api<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(Failure(StatusCode::BAD_REQUEST, "empty cursor".into()));
    }
    if let Ok(seq) = trimmed.parse::<i64>() {
        return Ok(seq);
    }
    let pid = trimmed.parse::<PostId>().map_err(|_| {
        Failure(
            StatusCode::BAD_REQUEST,
            format!("invalid cursor: {trimmed}"),
        )
    })?;
    db.resolve_post_seq(group_id, pid)?
        .ok_or_else(|| Failure(StatusCode::BAD_REQUEST, "post cursor not found".into()))
}
pub async fn posts(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Query(q): Query<PostsQuery>,
) -> Api {
    if (q.before.is_some() && q.after.is_some())
        || (q.since_seq.is_some() && (q.before.is_some() || q.after.is_some()))
        || (q.after_seq.is_some() && (q.before.is_some() || q.after.is_some()))
    {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let needle = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let full = q.full != Some(false);
    let db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    if let Some(since) = q.since_seq
        && q.limit.is_none()
        && q.before_seq.is_none()
        && needle.is_none()
    {
        let items = db.list_posts(id, since)?;
        let prev_cursor = items.first().map(|p| p.id.to_string());
        let next_cursor = items.last().map(|p| p.id.to_string());
        let out: Vec<Value> = items
            .iter()
            .map(|p| crate::routes::system::page::compact_post(p, full))
            .collect();
        return Ok(Json(json!({
            "posts": out,
            "next_cursor": next_cursor,
            "prev_cursor": prev_cursor,
            "has_more": false,
        })));
    }
    let before = match (q.before_seq, q.before.as_deref()) {
        (Some(seq), _) => Some(seq),
        (None, Some(raw)) => Some(parse_post_cursor(&db, id, raw)?),
        (None, None) => None,
    };
    let after = match (q.after_seq.or(q.since_seq), q.after.as_deref()) {
        (Some(seq), _) => Some(seq),
        (None, Some(raw)) => Some(parse_post_cursor(&db, id, raw)?),
        (None, None) => None,
    };
    let limit = q
        .limit
        .unwrap_or(DEFAULT_PAGE_LIMIT)
        .clamp(1, MAX_PAGE_LIMIT);
    let page = if before.is_some() && after.is_some() {
        let mut all = db.list_posts_search(id, None, after, needle, 1000)?;
        let b = before.unwrap();
        all.items.retain(|p| p.seq < b);
        if all.items.len() > limit {
            let drop_n = all.items.len() - limit;
            all.items.drain(..drop_n);
            all.has_older = true;
        }
        all.oldest_cursor = all.items.first().map(|p| p.seq);
        all.newest_cursor = all.items.last().map(|p| p.seq);
        all
    } else {
        db.list_posts_search(id, before, after, needle, limit)?
    };
    let has_more = if after.is_some() {
        page.has_newer
    } else {
        page.has_older
    };
    let first = page.items.first().map(|p| p.id.to_string());
    let last = page.items.last().map(|p| p.id.to_string());
    let (next_cursor, prev_cursor) = if after.is_some() {
        (last, first)
    } else {
        (first, last)
    };
    let out: Vec<Value> = page
        .items
        .iter()
        .map(|p| crate::routes::system::page::compact_post(p, full))
        .collect();
    Ok(Json(json!({
        "posts": out,
        "has_older": page.has_older,
        "has_newer": page.has_newer,
        "oldest_cursor": page.oldest_cursor,
        "newest_cursor": page.newest_cursor,
        "next_cursor": next_cursor,
        "prev_cursor": prev_cursor,
        "has_more": has_more,
    })))
}
#[derive(Deserialize)]
pub struct Patch {
    title: Option<String>,
    goal: Option<String>,
    scope: Option<String>,
    bylaws: Option<String>,
    status: Option<GroupStatus>,
    labels: Option<Vec<String>>,
    #[serde(default)]
    add_labels: Vec<String>,
    #[serde(default)]
    remove_labels: Vec<String>,
    #[serde(
        default = "template::missing_opt",
        deserialize_with = "template::present_opt"
    )]
    parent_group_id: Option<Option<GroupId>>,
}
pub async fn patch(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(input): Json<Patch>,
) -> Api {
    let db = app.db.lock().await;
    let is_operator = mode.lease(&db)?.is_none();
    if !is_operator {
        mode.operator_or_leader_or_parent_or_secretary_l1(&db, id)?;
    }
    let mut g = ensure_active(&db, id)?;
    if let Some(parent) = input.parent_group_id {
        if !is_operator {
            return Err(StatusCode::FORBIDDEN.into());
        }
        if parent == Some(id) {
            return Err(StatusCode::BAD_REQUEST.into());
        }
        if let Some(pid) = parent {
            let parent_group = ensure_active(&db, pid)?;
            if parent_group.is_child() {
                return Err(charter::child_parent_error());
            }
        }
        if parent.is_some() && db.has_child_groups(id)? {
            return Err(Failure(
                StatusCode::CONFLICT,
                "cannot reparent a group with children".into(),
            ));
        }
        g.parent_group_id = parent;
    }
    g.title = input.title.unwrap_or(g.title);
    charter::apply_bylaws(&mut g, input.scope, input.bylaws.or(input.goal))?;
    if input.labels.is_some() || !input.add_labels.is_empty() || !input.remove_labels.is_empty() {
        g.labels = apply_label_patch(
            &g.labels,
            input.labels,
            input.add_labels,
            input.remove_labels,
        )
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e))?;
    }
    g.status = input.status.unwrap_or(g.status);
    g.updated_at = Clock::now_utc();
    db.update_group(&g)?;
    app.emit(&db, Some(id), EventPayload::GroupChanged(g.clone()))?;
    Ok(Json(json!({"group": g})))
}

#[derive(Deserialize)]
pub struct TriggerInspect {
    group_id: GroupId,
    #[serde(default)]
    force: bool,
}

pub async fn trigger_inspect(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<TriggerInspect>,
) -> Api<(StatusCode, Json<Value>)> {
    {
        let db = app.db.lock().await;
        mode.secretary_executive(&db)?;
    }
    let inspection =
        inbox::inspect::trigger(&app, input.group_id, INSPECTION_TRIGGER_MANUAL, input.force)
            .await?;
    Ok((StatusCode::CREATED, Json(json!({"inspection": inspection}))))
}

#[derive(Default, Deserialize)]
pub struct InspectListQuery {
    limit: Option<usize>,
}

pub async fn list_inspections(
    State(app): State<App>,
    mode: Mode,
    Query(q): Query<InspectListQuery>,
) -> Api {
    let db = app.db.lock().await;
    mode.secretary_member(&db)?;
    let limit = q.limit.unwrap_or(10).clamp(1, 100);
    let inspections = db.list_recent_inspections(limit)?;
    Ok(Json(json!({"inspections": inspections})))
}
