struct DispatchBucket {
    group_id: GroupId,
    preauthorized: bool,
    agent_ids: Vec<AgentId>,
    dispatch_ids: Vec<DispatchId>,
    ingress_ids: Vec<IngressId>,
}

fn is_active_leased(agent: &Agent) -> bool {
    !agent.is_retired() && agent.active_lease.is_some()
}

fn resolve_ingress_channel(db: &Store, ingress_id: IngressId) -> Option<ChannelId> {
    if let Ok(Some(live)) = workshop_store::channel::live::get_live_status(db, ingress_id) {
        return Some(live.channel_id);
    }
    db.get_ingress(ingress_id)
        .ok()
        .flatten()
        .map(|ev| ev.channel_id)
}

fn channel_alert_agent(db: &Store, ingress_id: IngressId) -> Option<AgentId> {
    let channel_id = resolve_ingress_channel(db, ingress_id)?;
    db.get_channel(channel_id)
        .ok()
        .flatten()
        .and_then(|c| c.alert_agent_id)
}

fn resolve_reply_agent(db: &Store, dispatch: &Dispatch) -> Option<AgentId> {
    if let Some(explicit) = dispatch.reply_agent_id
        && let Ok(Some(agent)) = db.get_agent(explicit)
        && is_active_leased(&agent)
    {
        return Some(agent.id);
    }
    let ingress_id = dispatch.source_ingress_id?;
    let alert_id = channel_alert_agent(db, ingress_id)?;
    let agent = db.get_agent(alert_id).ok().flatten()?;
    is_active_leased(&agent).then_some(agent.id)
}

fn resolve_group_leader(db: &Store, gid: GroupId) -> Option<AgentId> {
    db.get_group(gid)
        .ok()
        .flatten()
        .and_then(|g| g.leader_agent_id)
        .and_then(|id| db.get_agent(id).ok().flatten())
        .filter(|a| is_active_leased(a))
        .map(|a| a.id)
}

fn active_dispatch_recipient(db: &Store, gid: GroupId, aid: Option<AgentId>) -> Option<AgentId> {
    let direct = aid
        .and_then(|id| db.get_agent(id).ok().flatten())
        .filter(|a| is_active_leased(a));
    if let Some(agent) = direct {
        return Some(agent.id);
    }
    resolve_group_leader(db, gid)
}

fn resolve_dispatch_target(
    db: &Store,
    kind: &str,
    dispatch: &Dispatch,
    igid: GroupId,
) -> (Option<AgentId>, bool) {
    if kind == "done" && dispatch.preauthorized_reply {
        if let Some(aid) = resolve_reply_agent(db, dispatch) {
            return (Some(aid), true);
        }
        return (resolve_group_leader(db, igid), false);
    }
    (
        active_dispatch_recipient(db, igid, dispatch.issuer_agent_id),
        false,
    )
}

fn push_unique<T: PartialEq>(items: &mut Vec<T>, value: T) {
    if !items.contains(&value) {
        items.push(value);
    }
}

fn collect_suppressed(
    db: &Store,
    dispatch: &Dispatch,
    igid: GroupId,
    reply_aid: AgentId,
    out: &mut Vec<AgentId>,
) {
    if let Some(leader) = resolve_group_leader(db, igid)
        && leader != reply_aid
    {
        push_unique(out, leader);
    }
    if let Some(issuer) = dispatch.issuer_agent_id
        && issuer != reply_aid
    {
        push_unique(out, issuer);
    }
    if let Some(ingress_id) = dispatch.source_ingress_id
        && let Some(alert_id) = channel_alert_agent(db, ingress_id)
        && alert_id != reply_aid
    {
        push_unique(out, alert_id);
    }
}

fn dispatch_body(
    kind: &str,
    title: &str,
    target_group_id: GroupId,
    bucket: &DispatchBucket,
    summary: &str,
    detail: Option<&str>,
) -> String {
    let refs = bucket
        .dispatch_ids
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let tag = if bucket.preauthorized {
        let ingress = bucket
            .ingress_ids
            .iter()
            .map(|id| format!("source_ingress_id={id}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!(" [Preauthorized Reply -> direct responder] {ingress}")
    } else {
        String::new()
    };
    match detail.filter(|v| !v.trim().is_empty()) {
        Some(extra) => {
            format!(
                "[Dispatch {kind}] {title} ({target_group_id}) [{refs}]{tag}\n{summary}\n\n{extra}"
            )
        }
        None => format!("[Dispatch {kind}] {title} ({target_group_id}) [{refs}]{tag}\n{summary}"),
    }
}

fn bucket_index(
    buckets: &mut Vec<DispatchBucket>,
    group_id: GroupId,
    preauthorized: bool,
) -> usize {
    if let Some(pos) = buckets
        .iter()
        .position(|b| b.group_id == group_id && b.preauthorized == preauthorized)
    {
        return pos;
    }
    buckets.push(DispatchBucket {
        group_id,
        preauthorized,
        agent_ids: Vec::new(),
        dispatch_ids: Vec::new(),
        ingress_ids: Vec::new(),
    });
    buckets.len() - 1
}

fn collect_dispatch_material_ids(item: &Dispatch) -> Vec<MaterialId> {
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
    source_ids
}

fn clone_materials_between(
    db: &mut Store,
    from_group: GroupId,
    to_group: GroupId,
    source_ids: &[MaterialId],
) -> Api<Vec<MaterialId>> {
    let mut out = Vec::new();
    for material_id in source_ids {
        let Some(source) = db.get_material(*material_id)? else {
            continue;
        };
        if source.group_id != from_group {
            continue;
        }
        let mut clone = source;
        clone.id = MaterialId::new();
        clone.group_id = to_group;
        clone.author_agent_id = None;
        out.push(db.create_material(clone)?.id);
    }
    Ok(out)
}

fn is_intermediate_dispatch_kind(
    db: &Store,
    kind: &str,
    target_group_id: GroupId,
    dispatch_id: Option<DispatchId>,
    mark_done: bool,
) -> bool {
    if matches!(kind, "dispatch_item_done" | "progress" | "dispatched") {
        return true;
    }
    matches!(kind, "item_done" | "item_integrated")
        && !mark_done
        && crate::bridge::channel::ack::callback::has_open_siblings(
            db,
            target_group_id,
            dispatch_id,
        )
}
