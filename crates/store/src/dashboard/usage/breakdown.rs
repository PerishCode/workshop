pub(crate) use super::weight::*;
use std::collections::BTreeMap;
use workshop_core::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RoleSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub category: &'static str,
}

pub(crate) const ROLE_SPECS: [RoleSpec; 4] = [
    RoleSpec {
        key: "coord:root_leader",
        label: "Root Secretary Leader",
        category: "coordination",
    },
    RoleSpec {
        key: "coord:sec_deputy",
        label: "Secretary Deputy",
        category: "coordination",
    },
    RoleSpec {
        key: "coord:group_leader",
        label: "Group Leader",
        category: "coordination",
    },
    RoleSpec {
        key: "exec:leaf_worker",
        label: "Leaf Worker",
        category: "execution",
    },
];

#[derive(Clone, Copy, Debug)]
pub(crate) struct TurnMeta {
    pub role: RoleSpec,
    pub origin: (&'static str, &'static str),
    pub billable: u64,
    pub weight: f64,
    pub units: u64,
    pub tools: u64,
}

impl TurnMeta {
    pub(crate) fn from_turn(
        turn: &Turn,
        summary: &TurnOpsSummary,
        usage: &TokenUsage,
        agent: Option<&Agent>,
        group: Option<&Group>,
        secretary_group_id: Option<GroupId>,
    ) -> Self {
        let role = classify_role(agent, group, secretary_group_id);
        let origin = normalize_origin(turn.source_label.as_deref());
        let billable = billable_of(usage);
        let tier = agent.map(|a| a.tier.slug());
        let weight = quota_weight(None, Some(&turn.model), Some(turn.harness.slug()), tier);
        let units = weighted_units(billable, weight);
        let tools = turn.effective_tool_count().max(summary.total_ops);
        Self {
            role,
            origin,
            billable,
            weight,
            units,
            tools,
        }
    }

    pub(crate) fn is_coord(self) -> bool {
        self.role.category == "coordination"
    }
}

pub(crate) fn billable_of(usage: &TokenUsage) -> u64 {
    usage
        .input
        .saturating_sub(usage.cached)
        .saturating_add(usage.output)
}

pub(crate) fn cache_hit_pct(input: u64, cached: u64) -> f64 {
    if input == 0 {
        return 0.0;
    }
    (100.0 * cached.min(input) as f64 / input as f64 * 10.0).round() / 10.0
}

pub(crate) fn is_seat_leader(agent: &Agent, group: Option<&Group>) -> bool {
    agent.is_leader() || group.is_some_and(|g| g.leader_agent_id == Some(agent.id))
}

pub(crate) fn has_secretary_tag(agent: &Agent) -> bool {
    agent.tags.iter().any(|t| t.starts_with("secretary:"))
}

pub(crate) fn role_short(spec: RoleSpec) -> (&'static str, &'static str) {
    match spec.key {
        "coord:root_leader" => ("chief", "Chief"),
        "coord:sec_deputy" => ("deputy", "Deputy"),
        "coord:group_leader" => ("leader", "Leader"),
        _ => ("worker", "Worker"),
    }
}

pub(crate) fn classify_role(
    agent: Option<&Agent>,
    group: Option<&Group>,
    secretary_group_id: Option<GroupId>,
) -> RoleSpec {
    let Some(a) = agent else {
        return ROLE_SPECS[3];
    };
    let in_sec = secretary_group_id == Some(a.group_id);
    let leader = is_seat_leader(a, group);
    if in_sec && leader {
        ROLE_SPECS[0]
    } else if in_sec && has_secretary_tag(a) {
        ROLE_SPECS[1]
    } else if leader {
        ROLE_SPECS[2]
    } else {
        ROLE_SPECS[3]
    }
}

fn strip_board_prefix(raw: &str) -> Option<&str> {
    let rest = raw.strip_prefix("board #")?;
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    rest[digits..]
        .strip_prefix(" · ")
        .or_else(|| rest[digits..].strip_prefix(" - "))
        .or_else(|| rest[digits..].strip_prefix(": "))
}

fn has_prefix(text: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| text.starts_with(p))
}

pub(crate) fn normalize_origin(source_label: Option<&str>) -> (&'static str, &'static str) {
    let raw = source_label.unwrap_or("").trim().to_ascii_lowercase();
    if raw.is_empty() {
        return ("other", "Other");
    }
    if raw == "auto_compact" || raw.starts_with("auto_compact") || raw.contains("auto compact") {
        return ("auto_compact", "Auto Compact");
    }
    if raw == "idle_hint" || raw.starts_with("idle_hint") || raw.contains("idle hint") {
        return ("idle_hint", "Idle Hint");
    }
    if raw == "scheduled_wake"
        || raw.starts_with("scheduled_wake")
        || raw.contains("scheduled wake")
    {
        return ("scheduled_wake", "Scheduled Wake");
    }
    if raw == "operator" {
        return ("operator", "Operator");
    }
    if raw == "board_batch" || raw.starts_with("board inbox") {
        return ("board_batch", "Board Batch");
    }
    let body = strip_board_prefix(&raw).unwrap_or(&raw);
    if has_prefix(body, &["task_system", "task ·", "task:"]) || body == "task" {
        return ("task_system", "Task System");
    }
    if has_prefix(
        body,
        &[
            "dispatch_relay",
            "dispatch ·",
            "dispatch:",
            "dispatch_ready",
            "secretary ·",
            "parent ·",
        ],
    ) || body == "dispatch"
    {
        return ("dispatch_relay", "Dispatch Relay");
    }
    if has_prefix(
        body,
        &["ingress callback", "channel ·", "channel alert", "channel:"],
    ) || body == "channel"
    {
        return ("channel", "Channel");
    }
    if has_prefix(body, &["internal alert", "alert ·", "alert:"]) || body == "alert" {
        return ("alert", "Alert");
    }
    if has_prefix(body, &["timer ·", "timer:", "timer_fired"]) || body == "timer" {
        return ("timer", "Timer");
    }
    if has_prefix(body, &["interact ·", "interact:", "interaction"]) || body == "interact" {
        return ("interact", "Interact");
    }
    if raw == "board_single" || raw.starts_with("board #") {
        return ("board_single", "Board Single");
    }
    ("other", "Other")
}

pub(crate) fn record_bucket_meta(entry: &mut UsageBucket, meta: &TurnMeta, bucket_weight: f64) {
    entry.cache_hit_pct = cache_hit_pct(entry.usage.input, entry.usage.cached);
    entry.quota_weight = bucket_weight;
    entry.weighted_quota_units = entry.weighted_quota_units.saturating_add(meta.units);
    if meta.is_coord() {
        entry.coord_turns += 1;
        entry.coord_billable = entry.coord_billable.saturating_add(meta.billable);
    } else {
        entry.exec_turns += 1;
        entry.exec_billable = entry.exec_billable.saturating_add(meta.billable);
    }
    if meta.tools == 0 {
        entry.zero_tool_turns += 1;
    } else if meta.tools == 1 {
        entry.one_tool_turns += 1;
    }
}

pub(crate) struct BreakdownAcc {
    roles: [RoleUsageBucket; 4],
    coord_origins: BTreeMap<&'static str, OriginUsageBucket>,
    heavy_origins: BTreeMap<&'static str, OriginUsageBucket>,
}

impl Default for BreakdownAcc {
    fn default() -> Self {
        Self {
            roles: ROLE_SPECS.map(|spec| RoleUsageBucket {
                key: spec.key.into(),
                label: spec.label.into(),
                category: spec.category.into(),
                ..Default::default()
            }),
            coord_origins: BTreeMap::new(),
            heavy_origins: BTreeMap::new(),
        }
    }
}

impl BreakdownAcc {
    pub(crate) fn record(&mut self, meta: &TurnMeta, usage: &TokenUsage) {
        if let Some(role) = self.roles.iter_mut().find(|r| r.key == meta.role.key) {
            role.turns += 1;
            role.usage.add(usage);
            role.billable_tokens = role.billable_tokens.saturating_add(meta.billable);
            role.weighted_quota_units = role.weighted_quota_units.saturating_add(meta.units);
            if meta.tools == 0 {
                role.zero_tool_turns += 1;
                role.zero_tool_billable = role.zero_tool_billable.saturating_add(meta.billable);
            } else if meta.tools == 1 {
                role.one_tool_turns += 1;
                role.one_tool_billable = role.one_tool_billable.saturating_add(meta.billable);
            }
        }
        if meta.is_coord() {
            add_origin(&mut self.coord_origins, meta, usage.total);
        }
        if meta.weight >= HEAVY_WEIGHT {
            add_origin(&mut self.heavy_origins, meta, usage.total);
        }
    }

    pub(crate) fn finish(self) -> TelemetryBreakdown {
        TelemetryBreakdown {
            by_role: self.roles.into(),
            coordination_by_origin: sort_origins(self.coord_origins),
            heavy_by_origin: sort_origins(self.heavy_origins),
        }
    }
}

fn add_origin(
    map: &mut BTreeMap<&'static str, OriginUsageBucket>,
    meta: &TurnMeta,
    raw_tokens: u64,
) {
    let (origin, label) = meta.origin;
    let entry = map.entry(origin).or_insert_with(|| OriginUsageBucket {
        origin: origin.into(),
        label: label.into(),
        ..Default::default()
    });
    entry.turns += 1;
    entry.raw_tokens = entry.raw_tokens.saturating_add(raw_tokens);
    entry.billable_tokens = entry.billable_tokens.saturating_add(meta.billable);
    entry.weighted_quota_units = entry.weighted_quota_units.saturating_add(meta.units);
    if meta.tools <= 1 {
        entry.zero_or_one_tool_turns += 1;
        entry.zero_or_one_tool_billable = entry
            .zero_or_one_tool_billable
            .saturating_add(meta.billable);
    }
}

fn sort_origins(map: BTreeMap<&'static str, OriginUsageBucket>) -> Vec<OriginUsageBucket> {
    let mut rows: Vec<OriginUsageBucket> = map.into_values().collect();
    rows.sort_by(|a, b| {
        b.weighted_quota_units
            .cmp(&a.weighted_quota_units)
            .then_with(|| b.billable_tokens.cmp(&a.billable_tokens))
            .then_with(|| b.turns.cmp(&a.turns))
            .then_with(|| a.origin.cmp(&b.origin))
    });
    rows
}
