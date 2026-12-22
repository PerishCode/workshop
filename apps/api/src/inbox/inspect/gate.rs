use crate::*;
use std::time::Duration;

pub const DEFAULT_INSPECT_INTERVAL_SECS: i64 = 14_400;
pub const QUOTA_FLOOR_PCT: f64 = 25.0;
const TICK_SECS: u64 = 60;

const INSPECTOR_CONTEXT: &str = "You are an ephemeral read-only meta-inspector running inside the Secretary group. Inspect ONLY Observability Blind Spots, Alert Health, and Efficiency Bottlenecks. NEVER edit files, commit, push, mutate tasks, or post/mention/wake the target group. Return a concise Markdown report directly in your final response.";

pub fn tick_interval() -> Duration {
    std::env::var("WORKSHOP_INSPECT_TICK_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(|v| Duration::from_millis(v.max(50)))
        .unwrap_or_else(|| Duration::from_secs(TICK_SECS))
}

pub fn inspect_interval() -> time::Duration {
    let secs = std::env::var("WORKSHOP_INSPECT_INTERVAL_SECS")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_INSPECT_INTERVAL_SECS);
    time::Duration::seconds(secs)
}

pub fn quota_healthy(snapshot: &QuotaSnapshot) -> bool {
    let min = snapshot
        .providers
        .iter()
        .filter(|p| matches!(p.status.as_str(), "ok" | "stale"))
        .flat_map(|p| p.buckets.iter())
        .map(|b| b.remaining_pct)
        .filter(|v| v.is_finite())
        .reduce(f64::min);
    min.is_none_or(|pct| pct >= QUOTA_FLOOR_PCT)
}

pub struct EligibilityInput<'a> {
    pub group: &'a Group,
    pub secretary_group_id: Option<GroupId>,
    pub draining: bool,
    pub has_running: bool,
    pub latest_started_at: Option<Clock>,
    pub has_activity: bool,
    pub quota_healthy: bool,
    pub now: Clock,
    pub interval: time::Duration,
}

pub fn eligible_for_inspection(input: &EligibilityInput<'_>) -> bool {
    let blocked = input.draining
        || !input.quota_healthy
        || input.has_running
        || input.group.is_retired()
        || input.group.is_child()
        || input.secretary_group_id == Some(input.group.id);
    if blocked || !input.has_activity {
        return false;
    }
    if !(input.group.has_label("resident") || input.group.has_label("inspect:auto")) {
        return false;
    }
    input
        .latest_started_at
        .is_none_or(|last| input.now - last >= input.interval)
}

fn harness_rank(kind: HarnessKind) -> u8 {
    match kind {
        HarnessKind::Pi => 0,
        HarnessKind::Codex => 1,
        HarnessKind::Antigravity => 2,
    }
}

fn pick_template(db: &Store, secretary: &Group) -> Api<Option<Template>> {
    let templates = db.list_templates()?;
    if let Some(pi) = templates
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case("pi-light"))
    {
        return Ok(Some(pi.clone()));
    }
    let best = templates
        .iter()
        .filter(|t| t.tier == Tier::Light)
        .min_by(|a, b| {
            harness_rank(a.harness)
                .cmp(&harness_rank(b.harness))
                .then_with(|| a.name.cmp(&b.name))
        });
    if let Some(t) = best {
        return Ok(Some(t.clone()));
    }
    let leader_tpl = secretary
        .leader_agent_id
        .and_then(|id| db.get_agent(id).ok().flatten())
        .and_then(|a| a.template_id)
        .and_then(|tid| db.get_template(tid).ok().flatten());
    Ok(leader_tpl.or_else(|| templates.into_iter().next()))
}

pub(super) fn build_inspector(db: &Store, secretary: &Group, inspection_id: &str) -> Api<Agent> {
    let spec = if let Some(t) = pick_template(db, secretary)? {
        (
            Some(t.id),
            t.provider_id,
            t.harness,
            t.tier,
            t.model,
            t.effort,
        )
    } else if let Some(l) = secretary
        .leader_agent_id
        .and_then(|id| db.get_agent(id).ok().flatten())
    {
        (
            l.template_id,
            l.provider_id,
            l.harness,
            l.tier,
            l.model,
            l.effort,
        )
    } else {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "no template or leader for inspector".into(),
        ));
    };
    let tags = merge_tags(
        &[SYSTEM_WORKER],
        vec!["inspector".into(), "read-only".into(), "ephemeral".into()],
    )
    .map_err(|e| Failure(StatusCode::BAD_REQUEST, e.to_string()))?;
    let suffix: String = inspection_id
        .chars()
        .filter(|c| *c != '-')
        .rev()
        .take(8)
        .collect();
    Ok(Agent {
        id: AgentId::new(),
        group_id: secretary.id,
        template_id: spec.0,
        provider_id: spec.1,
        name: format!("inspect-{suffix}"),
        tags,
        harness: spec.2,
        tier: spec.3,
        model: spec.4,
        effort: spec.5,
        context: Some(INSPECTOR_CONTEXT.into()),
        cwd: None,
        repo_root: None,
        base_branch: None,
        worktree_path: None,
        branch: None,
        active_lease: None,
        turn_state: TurnState::Completed,
        created_at: Clock::now_utc(),
        retired_at: None,
        retire_reason: None,
    })
}

pub(super) fn build_prompt(target: &Group) -> String {
    let labels = if target.labels.is_empty() {
        "none".into()
    } else {
        target.labels.join(", ")
    };
    let scope = target.scope.as_deref().unwrap_or("(unspecified)");
    format!(
        "Meta-Inspection Target: {} ({})\nLabels: {}\nScope: {}\n\nRead-only telemetry commands:\n- `workshop group show --group {} --brief`\n- `workshop board read --group {} --limit 30`\n- `workshop task list --group {}`\n\nAudit strictly 3 meta-dimensions:\n1. Observability Blind Spots: silent error swallowing, missing structured error codes/context, unpersisted logs, trace gaps.\n2. Alert Health: duplicate or double-counted alerts, false positives or misleading names, stale unclosed alerts, chronic self-healing noise.\n3. Efficiency Bottlenecks: slow CI/guard paths, repeated task repair loops, non-brief bloat causing Auto-Compact, stale leases/worktrees, automatable toil.\n\nStrict Boundaries:\n- Read-only inspection only; do NOT edit files, mutate tasks, or commit/push.\n- Do NOT micromanage business features or product choices.\n- Do NOT post to, mention, wake, or interrupt the target group.\n- Output a concise Markdown report directly in your final response (findings with concrete evidence or \"No blind spots detected\").",
        target.title, target.id, labels, scope, target.id, target.id, target.id
    )
}

pub fn extract_summary(text: &str, max_chars: usize) -> String {
    let lines = text.lines().map(str::trim).collect::<Vec<_>>();
    let preamble = |line: &str| {
        let lower = line.to_ascii_lowercase();
        [
            "i\'ll ",
            "i will ",
            "let me ",
            "i\'m going to ",
            "i am going to ",
            "first, i\'ll",
            "now i\'ll",
            "sure,",
            "okay,",
            "here is ",
            "here\'s ",
        ]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
    };
    let substantive = |line: &str| {
        !line.is_empty()
            && !matches!(line, "---" | "***")
            && !line.chars().all(|c| c == '-' || c == '*' || c == ' ')
            && !preamble(line)
    };
    let heading = lines.iter().position(|line| line.starts_with('#'));
    if let Some(index) = heading {
        if let Some(finding) = lines[index + 1..]
            .iter()
            .find(|line| substantive(line) && !line.starts_with('#'))
        {
            let finding = finding
                .strip_prefix("- ")
                .or_else(|| finding.strip_prefix("* "))
                .unwrap_or(finding);
            return clip(finding, max_chars);
        }
    }
    if let Some(line) = lines.iter().find(|line| substantive(line)) {
        return clip(line, max_chars);
    }
    clip(text, max_chars)
}

pub(super) fn clip(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    format!(
        "{}…",
        flat.chars().take(max.saturating_sub(1)).collect::<String>()
    )
}
