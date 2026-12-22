use super::*;

fn material_row(m: Material, strip: bool) -> Value {
    if !strip {
        return serde_json::to_value(m).unwrap();
    }
    json!({
        "id": m.id,
        "group_id": m.group_id,
        "name": m.name,
        "kind": m.kind,
        "version": m.version,
        "author_agent_id": m.author_agent_id,
        "content": "",
        "content_bytes": m.content.len(),
        "created_at": stamp(m.created_at),
    })
}

pub(super) fn materials(
    db: &Store,
    id: GroupId,
    slim: bool,
    full: bool,
    include: bool,
) -> Api<Vec<Value>> {
    let strip = slim && !full && !include;
    Ok(db
        .list_materials(id)?
        .into_iter()
        .map(|m| material_row(m, strip))
        .collect())
}

fn stamp(value: Clock) -> String {
    value
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

fn line(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let mut cut: String = flat.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

pub(super) fn show(
    db: &Store,
    id: GroupId,
    posts_limit: Option<usize>,
    turns_limit: Option<usize>,
) -> Api {
    let group = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let posts = db.list_posts_page(id, None, None, posts_limit.unwrap_or(5).min(200))?;
    let turns = db.list_turns_page(id, None, None, None, turns_limit.unwrap_or(3).min(100))?;
    let all = db.list_agents(id)?;
    let total_agents = all.len();
    let agents: Vec<Value> = all
        .into_iter()
        .filter(|a| !a.is_retired())
        .map(|a| {
            json!({"id":a.id,"name":a.name,"harness":a.harness,"model":a.model,"tier":a.tier,"turn_state":a.turn_state,"active_lease":a.active_lease,"tags":a.tags,"branch":a.branch,"cwd":a.cwd})
        })
        .collect();
    let tasks: Vec<Value> = db
        .list_tasks(id)?
        .into_iter()
        .filter(|t| t.status.is_open_work())
        .map(|t| {
            json!({"id":t.id,"title":t.title,"kind":t.kind,"status":t.status,"phase":t.phase,"progress":t.progress,"assignee_agent_id":t.assignee_agent_id,"item_id":t.item_id,"updated_at":stamp(t.updated_at)})
        })
        .collect();
    let children: Vec<Value> = db
        .list_child_groups(id)?
        .into_iter()
        .map(|c| json!({"id":c.id,"title":c.title,"status":c.status,"retired_at":c.retired_at.map(stamp)}))
        .collect();
    let posts_out: Vec<Value> = posts
        .items
        .iter()
        .map(|p| {
            json!({"seq":p.seq,"id":p.id,"author_label":p.author_label,"origin":p.origin,"mentions":p.mentions,"created_at":stamp(p.created_at),"body":line(&p.body, 200)})
        })
        .collect();
    let turns_out: Vec<Value> = turns
        .items
        .iter()
        .map(|t| {
            json!({"id":t.id,"agent_id":t.agent_id,"state":t.state,"origin":t.origin,"prompt":line(&t.prompt, 160),"output_chars":t.output.chars().count(),"tool_count":t.effective_tool_count(),"started_at":stamp(t.started_at),"ended_at":t.ended_at.map(stamp)})
        })
        .collect();
    let sync = charter::group_sync(db, &group, db.get_charter()?.rev)?;
    let counts = json!({
        "active_agents": agents.len(),
        "total_agents": total_agents,
        "open_tasks": tasks.len(),
        "materials": db.list_materials(id)?.len(),
        "in_sync_leases": sync.in_sync,
        "stale_leases": sync.stale,
        "detached_agents": sync.detached,
    });
    let last_human_at = db.group_last_human_at(id)?.map(stamp);
    Ok(Json(json!({
        "brief": true,
        "group": {"id":group.id,"title":group.title,"goal":group.goal,"scope":group.scope,"bylaws_rev":group.bylaws_rev,"labels":group.labels,"status":group.status,"parent_group_id":group.parent_group_id,"leader_agent_id":group.leader_agent_id,"retired_at":group.retired_at.map(stamp),"hint_interval_mins":group.hint_interval_mins,"hint_muted":group.hint_muted,"updated_at":stamp(group.updated_at),"last_human_at":last_human_at},
        "children": children,
        "agents": agents,
        "tasks": tasks,
        "posts": posts_out,
        "turns": turns_out,
        "posts_has_older": posts.has_older,
        "turns_has_older": turns.has_older,
        "counts": counts,
    })))
}
