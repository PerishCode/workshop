use super::*;
use std::collections::HashMap;

fn canary(group: &Group) -> bool {
    group.has_label("routing:light-canary") && !group.has_label("core-business")
}

fn billable(turn: &Turn) -> u64 {
    let usage = normalized_usage(turn);
    usage
        .input
        .saturating_sub(usage.cached)
        .saturating_add(usage.output)
}

fn cohort(tasks: &[&Task], turns: &[&Turn], settled: u64, now: OffsetDateTime) -> CanaryCohort {
    let first_pass = tasks.iter().filter(|t| t.repair_count == 0).count() as u64;
    let repairs = tasks.iter().map(|t| t.repair_count as u64).sum();
    let billable_tokens: u64 = turns.iter().map(|t| billable(t)).sum();
    let duration = turns
        .iter()
        .map(|t| duration_ms(t.started_at, t.ended_at.unwrap_or(now)))
        .sum::<u64>();
    CanaryCohort {
        settled_tasks: settled,
        first_pass_tasks: first_pass,
        first_pass_rate: ratio(first_pass, settled),
        repair_tasks: repairs,
        repair_rate: ratio(repairs, settled),
        avg_duration_ms: duration.checked_div(settled).unwrap_or(0),
        avg_billable_per_task: billable_tokens.checked_div(settled).unwrap_or(0),
        billable_tokens,
        ..Default::default()
    }
}

fn alert(
    group: &Group,
    kind: &str,
    agent: Option<&Agent>,
    detail: String,
) -> TierOverprovisioningAlert {
    TierOverprovisioningAlert {
        kind: kind.into(),
        group_id: group.id,
        group_title: group.title.clone(),
        agent_id: agent.map(|a| a.id),
        agent_name: agent.map(|a| a.name.clone()),
        detail,
    }
}

fn high_tier(agent: Option<&&Agent>) -> bool {
    agent.is_some_and(|a| !a.is_leader() && matches!(a.tier, Tier::Standard | Tier::Heavy))
}

fn share_detail(high: u64, settled: usize) -> String {
    format!("{high} of {settled} settled tasks use Standard or Heavy workers")
}

fn high_investigate(task: &Task, agents: &HashMap<AgentId, &Agent>) -> bool {
    matches!(task.kind, TaskKind::Investigate | TaskKind::Verify)
        && high_tier(agents.get(&task.assignee_agent_id))
}

fn investigate_alert(
    group: &Group,
    task: &Task,
    agents: &HashMap<AgentId, &Agent>,
) -> TierOverprovisioningAlert {
    let agent = agents.get(&task.assignee_agent_id).copied();
    alert(
        group,
        "investigate_verify_high_tier",
        agent,
        format!("{:#?} task assigned to a high-tier worker", task.kind),
    )
}

fn bare_alert(group: &Group, agent: &Agent) -> TierOverprovisioningAlert {
    alert(
        group,
        "bare_spawn",
        Some(agent),
        "active worker has no template".into(),
    )
}

fn is_ordinary_leaf(agent: &Agent) -> bool {
    !agent.is_leader() && !agent.tags.iter().any(|t| t.starts_with("secretary:"))
}

fn forbidden_leaf_model(group: &Group, agent: &Agent) -> Option<TierOverprovisioningAlert> {
    if agent.group_id != group.id || agent.is_retired() || !is_ordinary_leaf(agent) {
        return None;
    }
    let model = agent.model.to_ascii_lowercase();
    if model == "agy-neon-standard" || model.contains("gemini-4-neon-high") {
        return Some(alert(
            group,
            "leaf_non_leaf_model",
            Some(agent),
            format!("ordinary leaf seat uses reserved model {}", agent.model),
        ));
    }
    let frontier =
        group.has_label("research:frontier") || agent.tags.iter().any(|t| t == "research:frontier");
    if model.contains("carbon-high") && !frontier {
        return Some(alert(
            group,
            "leaf_carbon_high",
            Some(agent),
            format!(
                "ordinary leaf seat uses {} without research:frontier",
                agent.model
            ),
        ));
    }
    None
}

fn is_bare(group: &Group, agent: &Agent) -> bool {
    agent.group_id == group.id
        && !agent.is_leader()
        && !agent.is_retired()
        && agent.template_id.is_none()
}

fn turns_for<'a>(turns: &'a [&'a Turn], agent: AgentId) -> Vec<&'a Turn> {
    turns
        .iter()
        .copied()
        .filter(|t| t.agent_id == agent)
        .collect()
}

fn snowball_alert(
    group: &Group,
    agent: &Agent,
    turns: usize,
    billable: u64,
) -> TierOverprovisioningAlert {
    alert(
        group,
        "snowball_standard",
        Some(agent),
        format!("worker session has {turns} turns and {billable} billable tokens"),
    )
}

fn snowball_for(
    group: &Group,
    agent: &Agent,
    turns: &[&Turn],
) -> Option<TierOverprovisioningAlert> {
    let total: u64 = turns.iter().map(|t| billable(t)).sum();
    (agent.tier == Tier::Standard && turns.len() >= 6 && total >= 500_000)
        .then(|| snowball_alert(group, agent, turns.len(), total))
}

pub(super) fn aggregate(
    groups: &[Group],
    agents: &[Agent],
    tasks: &[Task],
    turns: &[Turn],
    now: OffsetDateTime,
) -> (CanaryComparison, Vec<TierOverprovisioningAlert>) {
    let agents_by_id: HashMap<AgentId, &Agent> = agents.iter().map(|a| (a.id, a)).collect();
    let mut comparison = CanaryComparison::default();
    let mut alerts = Vec::new();
    for group in groups.iter().filter(|g| !g.is_retired() && !g.is_child()) {
        let group_tasks: Vec<&Task> = tasks.iter().filter(|t| t.group_id == group.id).collect();
        let settled: Vec<&Task> = group_tasks
            .iter()
            .copied()
            .filter(|t| t.status == TaskStatus::Settled)
            .collect();
        let group_turns: Vec<&Turn> = turns.iter().filter(|t| t.group_id == group.id).collect();
        let is_canary = canary(group);
        let target = if is_canary {
            &mut comparison.canary
        } else {
            &mut comparison.control
        };
        target.groups += 1;
        let mut values = cohort(&settled, &group_turns, settled.len() as u64, now);
        values.groups = 1;
        target.settled_tasks += values.settled_tasks;
        target.first_pass_tasks += values.first_pass_tasks;
        target.repair_tasks += values.repair_tasks;
        target.billable_tokens += values.billable_tokens;
        target.avg_duration_ms += values.avg_duration_ms * values.settled_tasks;
        for agent in agents {
            alerts.extend(forbidden_leaf_model(group, agent));
        }
        if is_canary {
            let high = settled
                .iter()
                .filter(|t| high_tier(agents_by_id.get(&t.assignee_agent_id)))
                .count() as u64;
            if settled.len() >= 2 && high * 100 > settled.len() as u64 * 55 {
                let detail = share_detail(high, settled.len());
                alerts.push(alert(group, "standard_heavy_share", None, detail));
            }
            for task in group_tasks
                .iter()
                .filter(|t| high_investigate(t, &agents_by_id))
            {
                alerts.push(investigate_alert(group, task, &agents_by_id));
            }
            for agent in agents.iter().filter(|a| is_bare(group, a)) {
                alerts.push(bare_alert(group, agent));
            }
            for agent in agents
                .iter()
                .filter(|a| a.group_id == group.id && !a.is_leader() && !a.is_retired())
            {
                let agent_turns = turns_for(&group_turns, agent.id);
                alerts.extend(snowball_for(group, agent, &agent_turns));
            }
        }
    }
    for target in [&mut comparison.canary, &mut comparison.control] {
        target.first_pass_rate = ratio(target.first_pass_tasks, target.settled_tasks);
        target.repair_rate = ratio(target.repair_tasks, target.settled_tasks);
        target.avg_billable_per_task = target
            .billable_tokens
            .checked_div(target.settled_tasks)
            .unwrap_or(0);
    }
    (comparison, alerts)
}
