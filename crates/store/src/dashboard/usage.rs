use super::*;

pub(super) fn task_at(
    map: &mut BTreeMap<String, UsageBucket>,
    key: String,
    label: String,
    task: &Task,
) {
    let entry = map.entry(key.clone()).or_insert_with(|| UsageBucket {
        key,
        label,
        ..Default::default()
    });
    task_bucket(entry, task);
}

pub(super) fn task_bucket(bucket: &mut UsageBucket, task: &Task) {
    if task.status == TaskStatus::Settled {
        bucket.settled_tasks = bucket.settled_tasks.saturating_add(1);
        if task.repair_count == 0 {
            bucket.first_pass_tasks = bucket.first_pass_tasks.saturating_add(1);
        }
    }
    bucket.repair_tasks = bucket.repair_tasks.saturating_add(task.repair_count as u64);
}

pub(super) fn lane(agent: Option<&Agent>, turn: Option<&Turn>) -> (&'static str, &'static str) {
    let external = match turn {
        Some(t) => t.harness == HarnessKind::Pi,
        None => agent.is_some_and(|a| a.provider_id.is_some()),
    };
    if external {
        ("external_api", "External API")
    } else {
        ("subscription", "Subscription")
    }
}

pub(super) fn bucket_provider(
    map: &mut BTreeMap<String, UsageBucket>,
    agent: Option<&Agent>,
    turn: Option<&Turn>,
    names: &HashMap<ProviderId, String>,
    item: Option<(&Turn, &TokenUsage, u64)>,
) {
    let Some(key) = provider_key(agent, turn) else {
        return;
    };
    let label = provider_label(agent, &key, names);
    if let Some((turn, usage, dur)) = item {
        bucket(map, key, label, turn, usage, dur);
    }
}

pub(super) fn provider_label(
    agent: Option<&Agent>,
    key: &str,
    names: &HashMap<ProviderId, String>,
) -> String {
    if key == "pi:direct" {
        return "Pi Direct".into();
    }
    agent
        .and_then(|a| a.provider_id)
        .and_then(|id| names.get(&id))
        .cloned()
        .unwrap_or_else(|| key.into())
}

pub(super) fn bucket_lane_tier(
    map: &mut BTreeMap<String, UsageBucket>,
    lane_key: &str,
    lane_label: &str,
    tier: Tier,
    turn: &Turn,
    usage: &TokenUsage,
    dur: u64,
) {
    bucket(
        map,
        format!("{lane_key}:{}", tier.slug()),
        format!("{lane_label} · {}", tier_label(tier)),
        turn,
        usage,
        dur,
    );
}

pub(super) fn provider_key(agent: Option<&Agent>, turn: Option<&Turn>) -> Option<String> {
    if turn.is_some_and(|t| t.harness != HarnessKind::Pi) || lane(agent, turn).0 != "external_api" {
        return None;
    }
    Some(
        agent
            .and_then(|a| a.provider_id)
            .map_or_else(|| "pi:direct".into(), |id| id.to_string()),
    )
}

pub(super) fn sort_buckets(map: BTreeMap<String, UsageBucket>) -> Vec<UsageBucket> {
    let mut rows: Vec<UsageBucket> = map.into_values().collect();
    rows.sort_by(|a, b| {
        b.usage
            .total
            .cmp(&a.usage.total)
            .then_with(|| b.turns.cmp(&a.turns))
            .then_with(|| a.key.cmp(&b.key))
    });
    rows
}

pub(super) fn resolve_task_turn<'a>(
    task: &Task,
    by_agent: &HashMap<AgentId, Vec<&'a Turn>>,
    now: OffsetDateTime,
) -> Option<&'a Turn> {
    let turns = by_agent.get(&task.assignee_agent_id)?;
    let start = task.started_at.unwrap_or(task.created_at);
    let end = task.settled_at.unwrap_or(task.updated_at);
    turns
        .iter()
        .copied()
        .filter(|turn| turn.ended_at.unwrap_or(now) >= start && turn.started_at <= end)
        .max_by_key(|turn| turn.started_at)
}

pub(super) fn lane_sort_key(bucket: &UsageBucket) -> (u8, u8) {
    let lane = if bucket.key.starts_with("subscription") {
        0
    } else {
        1
    };
    (
        lane,
        tier_order(bucket.key.rsplit(':').next().unwrap_or(&bucket.key)),
    )
}
