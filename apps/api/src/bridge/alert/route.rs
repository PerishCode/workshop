use workshop_core::{Agent, AgentId, AlertKind, GroupId};
use workshop_store::Store;

fn is_live(agent: &Agent) -> bool {
    !agent.is_retired() && agent.active_lease.is_some()
}

fn is_live_deputy(agent: &Agent, exclude: Option<AgentId>) -> bool {
    is_live(agent) && !agent.is_leader() && Some(agent.id) != exclude
}

fn has_tag(agent: &Agent, tag: &str) -> bool {
    agent.tags.iter().any(|t| t == tag)
}

fn find_deputy_by_tag(agents: &[Agent], tag: &str, exclude: Option<AgentId>) -> Option<AgentId> {
    agents
        .iter()
        .find(|a| is_live_deputy(a, exclude) && has_tag(a, tag))
        .map(|a| a.id)
}

fn live_leader(db: &Store, secretary: GroupId, agents: &[Agent]) -> Option<AgentId> {
    let leader_id = db
        .get_group(secretary)
        .ok()
        .flatten()
        .and_then(|g| g.leader_agent_id);
    if let Some(id) = leader_id
        && agents.iter().any(|a| a.id == id && is_live(a))
    {
        return Some(id);
    }
    agents
        .iter()
        .find(|a| is_live(a) && a.is_leader())
        .map(|a| a.id)
}

fn resolve_channel(agents: &[Agent], preferred_agent_id: Option<AgentId>) -> Option<AgentId> {
    if let Some(pref) = preferred_agent_id
        && agents
            .iter()
            .any(|a| a.id == pref && is_live_deputy(a, None))
    {
        return Some(pref);
    }
    find_deputy_by_tag(agents, "secretary:envoy", None)
        .or_else(|| find_deputy_by_tag(agents, "domain:diplomacy", None))
}

fn resolve_dispatch_issuer(
    db: &Store,
    agents: &[Agent],
    source_group_id: GroupId,
    exclude: Option<AgentId>,
) -> Option<AgentId> {
    let dispatches = db
        .list_dispatches(None, Some(source_group_id), 50)
        .unwrap_or_default();
    for dispatch in dispatches {
        let Some(issuer) = dispatch.issuer_agent_id else {
            continue;
        };
        if agents
            .iter()
            .any(|a| a.id == issuer && is_live_deputy(a, exclude))
        {
            return Some(issuer);
        }
    }
    None
}

fn resolve_runtime(
    db: &Store,
    secretary: GroupId,
    agents: &[Agent],
    source_group_id: Option<GroupId>,
    source_agent_id: Option<AgentId>,
) -> Option<AgentId> {
    if let Some(group_id) = source_group_id
        && group_id != secretary
        && let Some(issuer) = resolve_dispatch_issuer(db, agents, group_id, source_agent_id)
    {
        return Some(issuer);
    }
    find_deputy_by_tag(agents, "domain:platform", source_agent_id)
}

pub(crate) fn resolve_target(
    db: &Store,
    kind: AlertKind,
    source_group_id: Option<GroupId>,
    source_agent_id: Option<AgentId>,
    preferred_agent_id: Option<AgentId>,
) -> Option<AgentId> {
    let secretary = db.get_secretary_config().ok()?.group_id?;
    let agents = db.list_agents(secretary).ok()?;
    let routed = match kind {
        AlertKind::ChannelIngressUnreplied | AlertKind::ChannelLiveStatusStalled => {
            resolve_channel(&agents, preferred_agent_id)
        }
        AlertKind::ToolCallOversizedArgs | AlertKind::ToolCallRepeatedPrefix => {
            resolve_runtime(db, secretary, &agents, source_group_id, source_agent_id)
        }
    };
    routed.or_else(|| live_leader(db, secretary, &agents))
}
