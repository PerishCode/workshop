use super::*;

pub(crate) type Hop = (InteractionTarget, Option<GroupId>);

fn secretary_group(db: &Store, besides: GroupId) -> Api<Option<GroupId>> {
    let Some(id) = db.get_secretary_config()?.group_id else {
        return Ok(None);
    };
    let live = db.get_group(id)?.is_some_and(|g| !g.is_retired());
    Ok((live && id != besides).then_some(id))
}

pub(crate) fn above(db: &Store, group: &Group) -> Api<Hop> {
    if let Some(parent_id) = group.parent_group_id {
        let live = db.get_group(parent_id)?.is_some_and(|g| !g.is_retired());
        if live {
            return Ok((InteractionTarget::Leader, Some(parent_id)));
        }
    }
    match secretary_group(db, group.id)? {
        Some(_) => Ok((InteractionTarget::Secretary, None)),
        None => Ok((InteractionTarget::Operator, None)),
    }
}

pub(crate) fn next_hop(db: &Store, item: &Interaction) -> Api<Option<Hop>> {
    match item.target {
        InteractionTarget::Operator => Ok(None),
        InteractionTarget::External(_) => Ok(None),
        InteractionTarget::Secretary => Ok(Some((InteractionTarget::Operator, None))),
        InteractionTarget::Leader => {
            let holder = item.holder_group_id.unwrap_or(item.source_group_id);
            let group = db.get_group(holder)?.ok_or(StatusCode::NOT_FOUND)?;
            Ok(Some(above(db, &group)?))
        }
    }
}

pub(crate) struct Start {
    pub(crate) target: Option<InteractionTarget>,
    pub(crate) route: Option<InteractionRoute>,
    pub(crate) priority: InteractionPriority,
}

pub(crate) fn start(
    db: &Store,
    group: &Group,
    caller: Option<&Agent>,
    req: &Start,
) -> Api<(Hop, InteractionRoute)> {
    let explicit = matches!(
        req.target,
        Some(InteractionTarget::Secretary | InteractionTarget::Leader)
    ) || req.route == Some(InteractionRoute::Escalate);
    let direct = req.target == Some(InteractionTarget::Operator)
        || req.route == Some(InteractionRoute::Direct)
        || (req.priority == InteractionPriority::Critical && !explicit);
    if direct {
        return Ok((
            (InteractionTarget::Operator, None),
            InteractionRoute::Direct,
        ));
    }
    let route = req.route.unwrap_or_default();
    if req.target == Some(InteractionTarget::Secretary) {
        let hop = match secretary_group(db, group.id)? {
            Some(_) => (InteractionTarget::Secretary, None),
            None => (InteractionTarget::Operator, None),
        };
        return Ok((hop, route));
    }
    let own_leader = caller.is_some_and(|a| a.is_leader() && a.group_id == group.id);
    if own_leader {
        return Ok((above(db, group)?, route));
    }
    Ok(((InteractionTarget::Leader, Some(group.id)), route))
}

pub(crate) fn can_act(mode: &Mode, db: &Store, item: &Interaction) -> Api<()> {
    if matches!(mode, Mode::Operator) {
        return Ok(());
    }
    match item.target {
        InteractionTarget::Operator => Err(StatusCode::FORBIDDEN.into()),
        InteractionTarget::External(_) => Ok(()),
        InteractionTarget::Secretary => mode.secretary_executive(db).map(|_| ()),
        InteractionTarget::Leader => {
            let holder = item.holder_group_id.ok_or(StatusCode::FORBIDDEN)?;
            mode.operator_or_leader_or_parent(db, holder).map(|_| ())
        }
    }
}

pub(crate) fn visible(mode: &Mode, db: &Store, item: &Interaction) -> Api<bool> {
    let Some(lease) = mode.lease(db)? else {
        return Ok(true);
    };
    if mode.secretary_member(db).is_ok() {
        return Ok(true);
    }
    let holds = item.holder_group_id == Some(lease.group_id);
    Ok(lease.group_id == item.source_group_id
        || item.consumer_group_id == Some(lease.group_id)
        || holds)
}

pub(crate) fn holder_agent(db: &Store, item: &Interaction) -> Api<Option<(GroupId, AgentId)>> {
    let group_id = match item.target {
        InteractionTarget::Operator => return Ok(None),
        InteractionTarget::External(_) => return Ok(None),
        InteractionTarget::Secretary => db.get_secretary_config()?.group_id,
        InteractionTarget::Leader => item.holder_group_id,
    };
    let Some(group) = group_id.map(|id| db.get_group(id)).transpose()?.flatten() else {
        return Ok(None);
    };
    let leader = group
        .leader_agent_id
        .filter(|id| Some(*id) != item.source_agent_id);
    Ok(leader
        .filter(|_| !group.is_retired())
        .map(|id| (group.id, id)))
}

fn clean(title: &str) -> String {
    title.replace(['<', '>', '"'], "")
}

pub(crate) fn pending_body(item: &Interaction) -> String {
    format!(
        "<workshop-system event=\"interaction_pending\" interaction_id=\"{}\" priority=\"{}\" expires_at=\"{}\">{}. Inspect: workshop interact show {}; answer: workshop interact resolve {} --payload '{{...}}'</workshop-system>",
        item.id,
        serde_json::to_value(item.priority)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default(),
        item.expires_at
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
        clean(&item.title),
        item.id,
        item.id
    )
}

pub(crate) fn receipt_body(item: &Interaction) -> String {
    let status = serde_json::to_value(item.status)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    format!(
        "<workshop-system event=\"interaction_{status}\" interaction_id=\"{}\" status=\"{status}\">{}. Inspect: workshop interact get {} / workshop interact exec {}</workshop-system>",
        item.id,
        clean(&item.title),
        item.id,
        item.id
    )
}
