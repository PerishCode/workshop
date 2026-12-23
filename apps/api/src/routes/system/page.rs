use super::*;
use axum::extract::Query;
use serde::Deserialize;

pub fn err(error: PageError) -> Failure {
    Failure(StatusCode::BAD_REQUEST, error.to_string())
}

pub fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

pub fn stamp(value: Clock) -> String {
    value
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

pub fn envelope(key: &str, items: Value, meta: PageMeta) -> Json<Value> {
    let mut map = serde_json::Map::new();
    map.insert(key.into(), items);
    map.insert("next_cursor".into(), json!(meta.next_cursor));
    map.insert("prev_cursor".into(), json!(meta.prev_cursor));
    map.insert("has_more".into(), json!(meta.has_more));
    if let Some(total) = meta.total {
        map.insert("total".into(), json!(total));
    }
    Json(Value::Object(map))
}

pub fn compact_group(g: &Group, full: bool) -> Value {
    let mut value = serde_json::to_value(g).unwrap_or(Value::Null);
    if full {
        return value;
    }
    if let Some(map) = value.as_object_mut() {
        if let Some(goal) = g.goal.as_deref() {
            map.insert("goal".into(), json!(clip(goal, 120)));
        }
        if let Some(scope) = g.scope.as_deref() {
            map.insert("scope".into(), json!(clip(scope, 120)));
        }
    }
    value
}

pub fn compact_agent(a: &Agent, full: bool) -> Value {
    let mut value = serde_json::to_value(a).unwrap_or(Value::Null);
    if full {
        return value;
    }
    if let Some(map) = value.as_object_mut()
        && let Some(raw) = map.remove("context").and_then(|v| match v {
            Value::String(s) => Some(s),
            _ => None,
        })
    {
        map.insert("context_bytes".into(), json!(raw.len()));
    }
    value
}

pub fn compact_task(t: &Task, full: bool) -> Value {
    let mut value = serde_json::to_value(t).unwrap_or(Value::Null);
    if full {
        return value;
    }
    if let Some(map) = value.as_object_mut() {
        let raw_bytes = t.summary.as_deref().map_or(0, str::len);
        map.insert("summary_bytes".into(), json!(raw_bytes));
        if let Some(summary) = t.summary.as_deref() {
            map.insert("summary".into(), json!(clip(summary, 80)));
        }
    }
    value
}

pub fn compact_material(m: &Material, full: bool) -> Value {
    if full {
        return serde_json::to_value(m).unwrap_or(Value::Null);
    }
    json!({
        "id": m.id,
        "group_id": m.group_id,
        "name": m.name,
        "version": m.version,
        "kind": m.kind,
        "content_bytes": m.content.len(),
        "author_agent_id": m.author_agent_id,
        "created_at": stamp(m.created_at),
    })
}

pub fn compact_item(item: &Item, full: bool) -> Value {
    if full {
        return serde_json::to_value(item).unwrap_or(Value::Null);
    }
    let mut value = serde_json::to_value(item).unwrap_or(Value::Null);
    if let Some(map) = value.as_object_mut() {
        let count = item.verifications.len();
        map.remove("verifications");
        map.insert("verification_count".into(), json!(count));
        map.insert("summary_bytes".into(), json!(item.summary.len()));
        map.insert("summary".into(), json!(clip(&item.summary, 120)));
    }
    value
}

pub fn compact_post(post: &Post, full: bool) -> Value {
    let mut value = serde_json::to_value(post).unwrap_or(Value::Null);
    if full {
        return value;
    }
    if let Some(map) = value.as_object_mut()
        && post.body.chars().count() > 400
    {
        map.insert("body_bytes".into(), json!(post.body.len()));
        map.insert("body".into(), json!(clip(&post.body, 400)));
    }
    value
}

pub fn compact_channel(channel: &Channel, full: bool) -> Value {
    let mut value = serde_json::to_value(channel).unwrap_or(Value::Null);
    if full {
        return value;
    }
    if let Some(map) = value.as_object_mut()
        && let Some(err) = channel.last_error.as_deref()
    {
        map.insert("last_error".into(), json!(clip(err, 160)));
    }
    value
}

pub fn compact_interaction(item: &Interaction, full: bool) -> Value {
    let mut value = serde_json::to_value(item).unwrap_or(Value::Null);
    if let Some(map) = value.as_object_mut() {
        map.insert("fact_count".into(), json!(item.facts.len()));
        if !full && let Some(note) = item.note.as_deref() {
            map.insert("note".into(), json!(clip(note, 120)));
        }
    }
    value
}

#[derive(Default, Deserialize)]
pub struct InteractFilter {
    status: Option<InteractionStatus>,
    target: Option<InteractionTarget>,
    group_id: Option<GroupId>,
    #[serde(flatten)]
    page: PageQuery,
}

pub async fn interactions(
    State(app): State<App>,
    mode: Mode,
    Query(q): Query<InteractFilter>,
) -> Api {
    let db = app.db.lock().await;
    let scope = match mode.lease(&db)? {
        Some(l) if mode.secretary_member(&db).is_err() => Some(l.group_id),
        _ => q.group_id,
    };
    let target = q.target.clone();
    let raw = db
        .list_interactions(q.status, target.clone(), scope, 500)?
        .into_iter()
        .filter(|item| target.is_some() || !matches!(item.target, InteractionTarget::External(_)))
        .collect();
    let (items, meta) = paginate_by_id(
        raw,
        &q.page,
        |i| i.id.0,
        |i, needle| {
            let id = i.id.to_string();
            let note = i.note.as_deref().unwrap_or("");
            matches_needle(Some(needle), &[&i.title, note, &id])
        },
    )
    .map_err(err)?;
    let full = q.page.is_full();
    let out: Vec<Value> = items.iter().map(|i| compact_interaction(i, full)).collect();
    Ok(envelope("interactions", Value::Array(out), meta))
}

fn slice_groups(
    filtered: Vec<Group>,
    before: Option<uuid::Uuid>,
    after: Option<uuid::Uuid>,
    limit: usize,
) -> (Vec<Group>, bool) {
    if let Some(cursor) = after {
        let mut window: Vec<Group> = match filtered.iter().position(|g| g.id.0 == cursor) {
            Some(pos) => filtered.into_iter().take(pos).collect(),
            None => filtered.into_iter().filter(|g| g.id.0 > cursor).collect(),
        };
        let has_more = window.len() > limit;
        if has_more {
            let drop_n = window.len() - limit;
            window.drain(..drop_n);
        }
        return (window, has_more);
    }
    let mut window: Vec<Group> = match before {
        Some(cursor) => match filtered.iter().position(|g| g.id.0 == cursor) {
            Some(pos) => filtered.into_iter().skip(pos + 1).collect(),
            None => filtered.into_iter().filter(|g| g.id.0 < cursor).collect(),
        },
        None => filtered,
    };
    let has_more = window.len() > limit;
    if has_more {
        window.truncate(limit);
    }
    (window, has_more)
}

pub fn groups_response(items: Vec<Group>, page: &PageQuery) -> Api {
    let (before, after) = page.parsed_cursors().map_err(err)?;
    let needle = page.needle();
    let mut filtered: Vec<Group> = items
        .into_iter()
        .filter(|g| {
            let id = g.id.to_string();
            let labels = g.labels.join(" ");
            let goal = g.goal.as_deref().unwrap_or("");
            let scope = g.scope.as_deref().unwrap_or("");
            matches_needle(needle.as_deref(), &[&g.title, goal, scope, &labels, &id])
        })
        .collect();
    let custom_order = filtered.iter().any(|g| g.sort_order.is_some());
    if custom_order && before.is_none() && after.is_none() {
        filtered.sort_by_key(Group::is_retired);
    } else {
        filtered.sort_by_key(|g| (g.is_retired(), std::cmp::Reverse(g.id.0)));
    }
    let total = filtered.len();
    let (paged, has_more) = slice_groups(filtered, before, after, page.effective_limit());
    let prev_cursor = paged.first().map(|g| g.id.to_string());
    let next_cursor = paged.last().map(|g| g.id.to_string());
    let meta = PageMeta {
        next_cursor,
        prev_cursor,
        has_more,
        total: Some(total),
    };
    let full = page.is_full();
    let out: Vec<Value> = paged.iter().map(|g| compact_group(g, full)).collect();
    Ok(envelope("groups", Value::Array(out), meta))
}

pub fn agents_response(
    items: Vec<Agent>,
    tasks: &[Task],
    last_turns: &std::collections::HashMap<AgentId, Clock>,
    retired_count: usize,
    page: &PageQuery,
) -> Api {
    let mut task_terms: std::collections::HashMap<AgentId, Vec<String>> =
        std::collections::HashMap::new();
    for task in tasks {
        let entry = task_terms.entry(task.assignee_agent_id).or_default();
        entry.push(task.id.to_string());
        entry.push(task.title.clone());
    }
    let limit = page.limit.unwrap_or(50).clamp(1, 200);
    let (paged, meta) = paginate_by_id_limit(
        items,
        page,
        limit,
        |a| a.id.0,
        |a, needle| {
            let id = a.id.to_string();
            let tags = a.tags.join(" ");
            let branch = a.branch.as_deref().unwrap_or("");
            let base = matches_needle(Some(needle), &[&a.name, &a.model, &tags, branch, &id]);
            base || task_terms
                .get(&a.id)
                .is_some_and(|terms| terms.iter().any(|t| t.to_lowercase().contains(needle)))
        },
    )
    .map_err(err)?;
    let full = page.is_full();
    let out: Vec<Value> = paged
        .iter()
        .map(|a| {
            let mut val = compact_agent(a, full);
            if let Some(map) = val.as_object_mut() {
                let last = last_turns.get(&a.id).copied().unwrap_or(a.created_at);
                map.insert("last_turn_at".into(), json!(stamp(last)));
            }
            val
        })
        .collect();
    let mut body = envelope("agents", Value::Array(out), meta);
    if let Some(map) = body.0.as_object_mut() {
        map.insert("retired_count".into(), json!(retired_count));
    }
    Ok(body)
}

pub fn materials_response(items: Vec<Material>, page: &PageQuery) -> Api {
    let (paged, meta) = paginate_by_id_asc(
        items,
        page,
        |m| m.id.0,
        |m, needle| {
            let id = m.id.to_string();
            matches_needle(Some(needle), &[&m.name, &m.content, &id])
        },
    )
    .map_err(err)?;
    let full = page.is_full();
    let out: Vec<Value> = paged.iter().map(|m| compact_material(m, full)).collect();
    Ok(envelope("materials", Value::Array(out), meta))
}

pub fn items_response(items: Vec<Item>, page: &PageQuery) -> Api {
    let (paged, meta) = paginate_by_id(
        items,
        page,
        |i| i.id.0,
        |i, needle| {
            let id = i.id.to_string();
            let wave = i.wave.as_deref().unwrap_or("");
            let ext = i.external_ref.as_deref().unwrap_or("");
            matches_needle(
                Some(needle),
                &[&i.key, &i.title, &i.summary, wave, ext, &id],
            )
        },
    )
    .map_err(err)?;
    let full = page.is_full();
    let out: Vec<Value> = paged.iter().map(|i| compact_item(i, full)).collect();
    Ok(envelope("items", Value::Array(out), meta))
}

pub fn channels_response(items: Vec<Channel>, page: &PageQuery) -> Api {
    let (paged, meta) = paginate_by_id(
        items,
        page,
        |c| c.id.0,
        |c, needle| {
            let id = c.id.to_string();
            let app = c.app_id.as_deref().unwrap_or("");
            matches_needle(Some(needle), &[&c.name, app, &id])
        },
    )
    .map_err(err)?;
    let full = page.is_full();
    let out: Vec<Value> = paged.iter().map(|c| compact_channel(c, full)).collect();
    Ok(envelope("channels", Value::Array(out), meta))
}
