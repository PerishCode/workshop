use super::*;

mod brief;
pub(super) mod notify;
pub mod scout;
mod task;

pub(crate) mod flow;
pub(crate) mod hop;
pub(crate) mod interact;
pub(crate) mod vault;
use std::collections::BTreeMap;

pub use brief::tasks;
pub use task::{assign, progress, transition};

pub(super) type Created = Api<(StatusCode, Json<Value>)>;

pub(super) fn author(lease: Option<Lease>, requested: Option<AgentId>) -> Api<Option<AgentId>> {
    if let Some(l) = lease {
        if requested.is_some_and(|a| a != l.agent_id) {
            return Err(StatusCode::FORBIDDEN.into());
        }
        return Ok(Some(l.agent_id));
    }
    Ok(requested)
}

pub(super) fn validate(
    db: &Store,
    id: GroupId,
    ids: &[MaterialId],
) -> Api<Vec<(MaterialId, String)>> {
    let mut resolved = Vec::with_capacity(ids.len());
    for mid in ids {
        let item = db
            .get_material(*mid)?
            .filter(|m| m.group_id == id)
            .ok_or(StatusCode::BAD_REQUEST)?;
        resolved.push((item.id, item.name));
    }
    Ok(resolved)
}

fn named_target(agents: &[Agent], name: &str, sender: Option<AgentId>) -> Option<AgentId> {
    agents
        .iter()
        .find(|a| {
            !a.is_retired()
                && a.name.eq_ignore_ascii_case(name)
                && a.active_lease.is_some()
                && Some(a.id) != sender
        })
        .map(|a| a.id)
}
fn leader_target(agents: &[Agent], name: &str, sender: Option<AgentId>) -> Option<AgentId> {
    if !name.eq_ignore_ascii_case("leader")
        || agents
            .iter()
            .any(|a| !a.is_retired() && a.name.eq_ignore_ascii_case("leader"))
    {
        return None;
    }
    agents
        .iter()
        .find(|a| {
            !a.is_retired() && a.is_leader() && a.active_lease.is_some() && Some(a.id) != sender
        })
        .map(|a| a.id)
}
fn wake_targets(agents: &[Agent], mentions: &[String], sender: Option<AgentId>) -> Vec<AgentId> {
    let mut targets = Vec::new();
    for mention in mentions {
        let name = mention.trim_start_matches('@');
        let found =
            named_target(agents, name, sender).or_else(|| leader_target(agents, name, sender));
        if let Some(found) = found
            && !targets.contains(&found)
        {
            targets.push(found);
        }
    }
    targets
}

pub async fn posts(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Query(q): Query<Since>,
) -> Api {
    let db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    Ok(Json(json!({"posts": db.list_posts(id, q.since_seq)?})))
}

#[derive(Deserialize)]
pub struct Message {
    author_agent_id: Option<AgentId>,
    #[serde(default)]
    author_label: Option<String>,
    body: String,
    #[serde(default)]
    mentions: Vec<String>,
    #[serde(default)]
    material_ids: Vec<MaterialId>,
    #[serde(default)]
    wake: bool,
}

fn resolve_label(db: &Store, id: GroupId, aid: Option<AgentId>, label: String) -> Api<String> {
    let trimmed = label.trim();
    if let Some(aid) = aid {
        let found = agent(db, id, aid)?;
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("workshop") {
            return Ok(found.name);
        }
        return Ok(trimmed.to_string());
    }
    if trimmed.is_empty() || is_human_mention(trimmed) {
        return Ok(HUMAN_HANDLE.into());
    }
    Ok(trimmed.to_string())
}

pub(crate) fn advance_cursor(
    app: &App,
    db: &Store,
    id: GroupId,
    aid: AgentId,
    seq: i64,
) -> Api<()> {
    if db.get_cursor(aid)?.is_some_and(|c| c.last_seq >= seq) {
        return Ok(());
    }
    db.upsert_cursor(&Cursor {
        agent_id: aid,
        last_seq: seq,
        updated_at: Clock::now_utc(),
    })?;
    if let Some(saved) = db.get_cursor(aid)? {
        app.emit(db, Some(id), EventPayload::CursorUpdated(saved))?;
    }
    Ok(())
}
pub(super) fn advance_cursor_contiguous(
    app: &App,
    db: &Store,
    id: GroupId,
    aid: AgentId,
    seq: i64,
) -> Api<()> {
    let current = db.get_cursor(aid)?.map_or(0, |cursor| cursor.last_seq);
    if current + 1 == seq {
        advance_cursor(app, db, id, aid, seq)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn system_post(
    app: &App,
    db: &mut Store,
    group_id: GroupId,
    event: &str,
    body: String,
    mentions: Vec<String>,
    woke_agent_ids: Vec<AgentId>,
    material_ids: Vec<MaterialId>,
) -> Api<Post> {
    let post = db.append_post(Post {
        id: PostId::new(),
        seq: 0,
        group_id,
        author_agent_id: None,
        author_label: "System".into(),
        origin: PostOrigin::System,
        system_event: Some(event.to_string()),
        body,
        mentions,
        woke_agent_ids,
        material_ids,
        created_at: Clock::now_utc(),
    })?;
    app.emit(db, Some(group_id), EventPayload::PostCreated(post.clone()))?;
    Ok(post)
}

pub(super) async fn enqueue_wake(
    app: &App,
    id: GroupId,
    post: &Post,
    targets: Vec<AgentId>,
    materials: Vec<(MaterialId, String)>,
    task: Option<inbox::TaskNotice>,
) {
    let queued_at = std::time::Instant::now();
    for aid in targets {
        app.inbox.enqueue(
            aid,
            inbox::Item {
                group_id: id,
                seq: post.seq,
                author: post.author_label.clone(),
                body: post.body.clone(),
                queued_at,
                task: task.clone(),
            },
            materials.clone(),
        );
        inbox::flush(app, aid).await;
    }
}

pub async fn publish(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(m): Json<Message>,
) -> Created {
    let (post, targets, materials) = {
        let mut db = app.db.lock().await;
        let lease = mode.scope_or_parent_leader(&db, id)?;
        crate::routes::group::ensure_active(&db, id)?;
        let cross_group = lease.as_ref().filter(|lease| lease.group_id != id);
        let author_agent_id = if cross_group.is_some() {
            None
        } else {
            author(lease.clone(), m.author_agent_id)?
        };
        let origin = if lease.is_some() || author_agent_id.is_some() {
            PostOrigin::Agent
        } else {
            PostOrigin::Human
        };
        let raw_label = m.author_label.as_deref().unwrap_or("");
        let author_label = if let Some(lease) = cross_group {
            let parent = db.get_group(lease.group_id)?.ok_or(StatusCode::NOT_FOUND)?;
            if mode.is_secretary_for_l1(&db, &crate::routes::group::ensure_active(&db, id)?)? {
                format!("Secretary · {}", parent.title)
            } else {
                format!("Parent · {}", parent.title)
            }
        } else {
            resolve_label(&db, id, author_agent_id, raw_label.into())?
        };
        let materials = validate(&db, id, &m.material_ids)?;
        let targets = if m.wake && !m.mentions.is_empty() {
            wake_targets(&db.list_agents(id)?, &m.mentions, author_agent_id)
        } else {
            Vec::new()
        };
        let p = db.append_post(Post {
            id: PostId::new(),
            seq: 0,
            group_id: id,
            author_agent_id,
            author_label,
            origin,
            system_event: None,
            body: m.body,
            mentions: m.mentions,
            woke_agent_ids: targets.clone(),
            material_ids: m.material_ids,
            created_at: Clock::now_utc(),
        })?;
        app.emit(&db, Some(id), EventPayload::PostCreated(p.clone()))?;
        if let Some(aid) = author_agent_id {
            advance_cursor_contiguous(&app, &db, id, aid, p.seq)?;
        }
        if origin == PostOrigin::Human {
            crate::routes::group::reset_human_hint(&app, &db, id)?;
        }
        (p, targets, materials)
    };
    enqueue_wake(&app, id, &post, targets, materials, None).await;
    if post.mentions.iter().any(|m| is_human_mention(m)) {
        let group = app.db.lock().await.get_group(id)?;
        if let Some(group) = group.filter(|g| !g.is_child() && !g.is_retired()) {
            let app = app.clone();
            let body = post.body.clone();
            tokio::spawn(async move {
                inbox::secretary::notify_decision(&app, "operator_mention", &group, &body).await;
            });
        }
    }
    Ok((StatusCode::CREATED, Json(json!({"post": post}))))
}

#[derive(Deserialize)]
pub struct Read {
    last_seq: i64,
}

pub async fn cursor(
    State(app): State<App>,
    mode: Mode,
    Path((id, aid)): Path<(GroupId, AgentId)>,
    Json(input): Json<Read>,
) -> Api {
    let db = app.db.lock().await;
    author(mode.scope_or_parent_leader(&db, id)?, Some(aid))?;
    agent(&db, id, aid)?;
    if input.last_seq < 0 {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    db.upsert_cursor(&Cursor {
        agent_id: aid,
        last_seq: input.last_seq,
        updated_at: Clock::now_utc(),
    })?;
    let saved = db.get_cursor(aid)?;
    if let Some(ref c) = saved {
        app.emit(&db, Some(id), EventPayload::CursorUpdated(c.clone()))?;
    }
    Ok(Json(json!({"cursor": saved})))
}

#[derive(Default, Deserialize)]
pub struct Materialfilter {
    name: Option<String>,
    kind: Option<MaterialKind>,
    #[serde(flatten)]
    page: PageQuery,
}

pub async fn materials(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Query(q): Query<Materialfilter>,
) -> Api {
    let db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    let mut items = db.list_materials(id)?;
    if let Some(name) = q.name.as_deref() {
        items.retain(|m| m.name.eq_ignore_ascii_case(name));
    }
    if let Some(kind) = q.kind {
        items.retain(|m| m.kind == kind);
    }
    crate::routes::system::page::materials_response(items, &q.page)
}

#[derive(Deserialize)]
pub struct Draft {
    name: String,
    kind: MaterialKind,
    content: String,
    author_agent_id: Option<AgentId>,
}

pub async fn material(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(m): Json<Draft>,
) -> Created {
    let mut db = app.db.lock().await;
    let author_agent_id = author(mode.scope_or_parent_leader(&db, id)?, m.author_agent_id)?;
    if let Some(aid) = m.author_agent_id {
        agent(&db, id, aid)?;
    }
    let item = db.create_material(Material {
        id: MaterialId::new(),
        group_id: id,
        name: m.name,
        version: 0,
        kind: m.kind,
        content: m.content,
        author_agent_id,
        created_at: Clock::now_utc(),
    })?;
    app.emit(&db, Some(id), EventPayload::MaterialCreated(item.clone()))?;
    Ok((StatusCode::CREATED, Json(json!({"material": item}))))
}

#[cfg(test)]
mod tests;
