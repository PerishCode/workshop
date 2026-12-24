mod breakdown;
#[cfg(test)]
mod tests;
mod weight;

use super::*;
pub(super) use breakdown::*;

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
    item: Option<(&Turn, &TokenUsage, u64, &TurnMeta)>,
) {
    let Some(key) = provider_key(agent, turn) else {
        return;
    };
    let label = provider_label(agent, &key, names);
    if let Some((turn, usage, dur, meta)) = item {
        let weight = quota_weight(Some(&key), Some(&label), None, None);
        bucket(map, key, label, turn, usage, dur, meta, weight);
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
    meta: &TurnMeta,
) {
    let key = format!("{lane_key}:{}", tier.slug());
    let label = format!("{lane_label} · {}", tier_label(tier));
    let weight = quota_weight(Some(&key), Some(&label), None, Some(tier.slug()));
    bucket(map, key, label, turn, usage, dur, meta, weight);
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

#[derive(Default)]
pub(super) struct UsageMaps {
    pub harness: BTreeMap<String, UsageBucket>,
    pub model: BTreeMap<String, UsageBucket>,
    pub group: BTreeMap<String, UsageBucket>,
    pub role: BTreeMap<String, UsageBucket>,
    pub tier: BTreeMap<String, UsageBucket>,
    pub lane: BTreeMap<String, UsageBucket>,
    pub lane_tier: BTreeMap<String, UsageBucket>,
    pub provider: BTreeMap<String, UsageBucket>,
}

impl UsageMaps {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn record_turn(
        &mut self,
        turn: &Turn,
        usage: &TokenUsage,
        dur: u64,
        agent: Option<&Agent>,
        group: Option<&Group>,
        titles: &BTreeMap<GroupId, String>,
        provider_names: &HashMap<ProviderId, String>,
        secretary_group_id: Option<GroupId>,
        meta: &TurnMeta,
    ) {
        let hkey = turn.harness.slug().to_string();
        let hweight = quota_weight(Some(&hkey), None, Some(&hkey), None);
        bucket(
            &mut self.harness,
            hkey.clone(),
            hkey,
            turn,
            usage,
            dur,
            meta,
            hweight,
        );
        let mkey = format!("{}:{}", turn.harness.slug(), turn.model);
        let mweight = quota_weight(
            Some(&mkey),
            Some(&turn.model),
            Some(turn.harness.slug()),
            None,
        );
        bucket(
            &mut self.model,
            mkey,
            turn.model.clone(),
            turn,
            usage,
            dur,
            meta,
            mweight,
        );
        let gkey = turn.group_id.to_string();
        let glabel = titles
            .get(&turn.group_id)
            .cloned()
            .unwrap_or_else(|| gkey.clone());
        bucket(
            &mut self.group,
            gkey,
            glabel,
            turn,
            usage,
            dur,
            meta,
            meta.weight,
        );
        let (rkey, rlabel) = role_of(agent, group, secretary_group_id);
        bucket(
            &mut self.role,
            rkey.into(),
            rlabel.into(),
            turn,
            usage,
            dur,
            meta,
            meta.weight,
        );
        let (lkey, llabel) = lane(agent, Some(turn));
        bucket(
            &mut self.lane,
            lkey.into(),
            llabel.into(),
            turn,
            usage,
            dur,
            meta,
            meta.weight,
        );
        let Some(a) = agent else { return };
        let tier = a.tier;
        bucket_lane_tier(
            &mut self.lane_tier,
            lkey,
            llabel,
            tier,
            turn,
            usage,
            dur,
            meta,
        );
        bucket_provider(
            &mut self.provider,
            agent,
            Some(turn),
            provider_names,
            Some((turn, usage, dur, meta)),
        );
        let tkey = tier.slug().to_string();
        let tlabel = tier_label(tier).to_string();
        let tweight = quota_weight(Some(&tkey), Some(&tlabel), None, Some(tier.slug()));
        bucket(
            &mut self.tier,
            tkey,
            tlabel,
            turn,
            usage,
            dur,
            meta,
            tweight,
        );
    }

    pub(super) fn record_task(
        &mut self,
        task: &Task,
        agent: &Agent,
        group: Option<&Group>,
        matched: Option<&Turn>,
        titles: &BTreeMap<GroupId, String>,
        provider_names: &HashMap<ProviderId, String>,
        secretary_group_id: Option<GroupId>,
    ) {
        let harness = matched.map_or(agent.harness, |t| t.harness);
        let model = matched.map_or(&agent.model, |t| &t.model);
        let hkey = harness.slug().to_string();
        task_at(&mut self.harness, hkey.clone(), hkey, task);
        let mkey = format!("{}:{}", harness.slug(), model);
        task_at(&mut self.model, mkey, model.clone(), task);
        let gkey = task.group_id.to_string();
        let glabel = titles
            .get(&task.group_id)
            .cloned()
            .unwrap_or_else(|| gkey.clone());
        task_at(&mut self.group, gkey, glabel, task);
        let (rkey, rlabel) = role_of(Some(agent), group, secretary_group_id);
        task_at(&mut self.role, rkey.into(), rlabel.into(), task);
        let tkey = agent.tier.slug().to_string();
        task_at(&mut self.tier, tkey, tier_label(agent.tier).into(), task);
        let (lkey, llabel) = lane(Some(agent), matched);
        task_at(&mut self.lane, lkey.into(), llabel.into(), task);
        let ltkey = format!("{lkey}:{}", agent.tier.slug());
        let ltlabel = format!("{llabel} · {}", tier_label(agent.tier));
        task_at(&mut self.lane_tier, ltkey, ltlabel, task);
        if let Some(pkey) = provider_key(Some(agent), matched) {
            let plabel = provider_label(Some(agent), &pkey, provider_names);
            task_at(&mut self.provider, pkey, plabel, task);
        }
    }
}
