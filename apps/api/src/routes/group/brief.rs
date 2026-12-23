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
    include_material_refs: bool,
    compact: bool,
    include_retired: bool,
) -> Api {
    let group = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let posts = db.list_posts_page(id, None, None, posts_limit.unwrap_or(5).min(5))?;
    let turns = db.list_turns_page(id, None, None, None, turns_limit.unwrap_or(3).min(3))?;
    let all = db.list_agents(id)?;
    let total_agents = all.len();
    let active_agents = all.iter().filter(|a| !a.is_retired()).count();
    let retired_agent_count = total_agents.saturating_sub(active_agents);
    let agents: Vec<Value> = all
        .into_iter()
        .filter(|a| include_retired || !a.is_retired())
        .take(5)
        .map(|a| {
            json!({"id":a.id,"name":line(&a.name, 48),"model":line(&a.model, 48),"tier":a.tier,"turn_state":a.turn_state,"retired_at":a.retired_at.map(stamp),"tags":a.tags.iter().take(8).map(|tag| line(tag, 32)).collect::<Vec<_>>()})
        })
        .collect();
    let all_tasks = db.list_tasks(id)?;
    let total_tasks = all_tasks.len();
    let open_tasks = all_tasks.iter().filter(|t| t.status.is_open_work()).count();
    let tasks: Vec<Value> = all_tasks
        .iter()
        .filter(|t| t.status.is_open_work())
        .take(5)
        .map(|t| {
            json!({"id":t.id,"title":line(&t.title, 64),"status":t.status,"assignee_id":t.assignee_agent_id})
        })
        .collect();
    let all_children = db.list_child_groups(id)?;
    let children: Vec<Value> = all_children
        .iter()
        .take(5)
        .into_iter()
        .map(|c| json!({"id":c.id,"title":line(&c.title, 64)}))
        .collect();
    let posts_out: Vec<Value> = posts
        .items
        .iter()
        .map(|p| {
            let mut post = json!({"seq":p.seq,"author_label":line(&p.author_label, 48),"preview":line(&p.body, 100)});
            if !include_material_refs {
                post["body"] = json!(line(&p.body, 200));
            }
            post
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
    let materials = db.list_materials(id)?;
    let items = db.list_items(id)?;
    let open_items = items
        .iter()
        .filter(|i| i.lane != workshop_core::ItemLane::Done)
        .count();
    let open_materials = materials.len();
    let material_refs: Vec<Value> = materials
        .iter()
        .rev()
        .take(5)
        .map(|m| json!({"id":m.id,"name":line(&m.name, 48),"kind":m.kind,"version":m.version}))
        .collect();
    let post_count = db.list_posts(id, 0)?.len();
    let turn_count = db.list_turns(Some(id))?.len();
    let counts = json!({
        "children": all_children.len(),
        "agents_total": total_agents,
        "active_agents": active_agents,
        "total_agents": total_agents,
        "agents_active": active_agents,
        "tasks_total": total_tasks,
        "tasks_open": open_tasks,
        "items_total": items.len(),
        "items_open": open_items,
        "materials_total": open_materials,
        "posts_total": post_count,
        "turns_total": turn_count,
        "open_tasks": open_tasks,
        "materials": open_materials,
        "in_sync_leases": sync.in_sync,
        "stale_leases": sync.stale,
        "detached_agents": sync.detached,
    });
    let last_human_at = db.group_last_human_at(id)?.map(stamp);
    let mut response = json!({
        "brief": true,
        "group": {"id":group.id,"title":line(&group.title, 80),"kind":group.status,"parent_group_id":group.parent_group_id,"leader_agent_id":group.leader_agent_id,"charter_rev":db.get_charter()?.rev,"bylaws_rev":group.bylaws_rev,"labels":group.labels,"scope":group.scope.as_deref().map(|v| if compact { line(v, 120) } else { v.to_string() }),"scope_bytes":group.scope.as_deref().map_or(0, str::len),"last_human_at":last_human_at,"created_at":stamp(group.created_at),"retired_at":group.retired_at.map(stamp),"goal":group.goal.as_deref().map(|v| if compact { line(v, 120) } else { v.to_string() }),"goal_preview":group.goal.as_deref().map(|v| line(v, 120)),"goal_bytes":group.goal.as_deref().map_or(0, str::len),"charter_bytes":db.get_charter()?.body.len(),"bylaws_bytes":group.goal.as_deref().map_or(0, str::len)},
        "children": children,
        "agents": agents,
        "retired_agent_count": retired_agent_count,
        "tasks": tasks,
        "materials": material_refs,
        "posts": posts_out,
        "turns": turns_out,
        "posts_has_older": posts.has_older,
        "turns_has_older": turns.has_older,
        "counts": counts,
    });
    if !include_material_refs {
        response.as_object_mut().unwrap().remove("materials");
    }
    Ok(Json(response))
}
