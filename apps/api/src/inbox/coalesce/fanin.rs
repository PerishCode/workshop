use super::*;

pub(super) const DEFAULT_MS: u64 = 60_000;
pub(super) const CAP_MS: u64 = 120_000;
const MAX_MS: u64 = 120_000;
const MAX_CAP_MS: u64 = 240_000;

pub(in crate::inbox) struct EntryMeta {
    pub group_id: GroupId,
    pub seq: i64,
    pub body: String,
    pub task_id: Option<TaskId>,
    pub action: Option<String>,
    pub title: Option<String>,
    pub detail: Option<String>,
}

impl EntryMeta {
    pub(in crate::inbox) fn from_entry(entry: &Entry) -> Self {
        let task = entry.item.task.as_ref();
        Self {
            group_id: entry.item.group_id,
            seq: entry.item.seq,
            body: entry.item.body.clone(),
            task_id: task.map(|t| t.id),
            action: task.map(|t| t.action.clone()),
            title: task.map(|t| t.title.clone()),
            detail: task.and_then(|t| t.detail.clone()),
        }
    }
}

pub(super) fn window(coalesce_zero: bool) -> (Duration, Duration) {
    let raw_win = std::env::var("WORKSHOP_WAVE_FANIN_MS")
        .ok()
        .filter(|v| !v.trim().is_empty());
    let win_ms = match raw_win {
        Some(raw) => raw.trim().parse::<u64>().unwrap_or(DEFAULT_MS).min(MAX_MS),
        None if coalesce_zero => 0,
        None => DEFAULT_MS,
    };
    let raw_cap = std::env::var("WORKSHOP_WAVE_FANIN_CAP_MS")
        .ok()
        .filter(|v| !v.trim().is_empty());
    let default_cap = if win_ms == DEFAULT_MS {
        CAP_MS
    } else {
        win_ms.saturating_mul(2)
    };
    let cap_ms = raw_cap
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(default_cap)
        .min(MAX_CAP_MS)
        .max(win_ms);
    (Duration::from_millis(win_ms), Duration::from_millis(cap_ms))
}

pub(super) fn delay(
    first_at: Instant,
    last_at: Instant,
    now: Instant,
    window: Duration,
    cap: Duration,
) -> Option<Duration> {
    if window.is_zero() {
        return None;
    }
    let quiet = last_at.checked_add(window)?;
    let max_at = first_at.checked_add(cap.max(window))?;
    quiet
        .min(max_at)
        .checked_duration_since(now)
        .filter(|d| !d.is_zero())
}

pub(super) fn is_exempt_text(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    if [
        "[urgent]",
        "[p0]",
        "priority=\"high\"",
        "priority=high",
        "priority=\"urgent\"",
        "priority=urgent",
        "priority=\"critical\"",
        "priority=critical",
        "[blocked]",
        "[failed]",
        "[escalat",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        return true;
    }
    lower.lines().any(|line| {
        let trimmed = line.trim();
        matches!(trimmed, "blocked" | "failed")
            || [
                "blocked:",
                "failed:",
                "escalate:",
                "escalation:",
                "status: blocked",
                "status: failed",
                "verdict: blocked",
                "verdict: failed",
                "outcome: blocked",
                "outcome: failed",
            ]
            .iter()
            .any(|prefix| trimmed.starts_with(prefix))
    })
}

pub(super) fn is_exempt_event(event: &str) -> bool {
    let lower = event.to_ascii_lowercase();
    lower.contains("blocked") || lower.contains("failed") || lower.contains("escalat")
}

fn task_is_exempt(db: &Store, task_id: TaskId) -> bool {
    db.get_task(task_id)
        .ok()
        .flatten()
        .is_some_and(|task| task.phase == TaskPhase::Blocked || task.status == TaskStatus::Rejected)
}

pub(super) fn has_exempt_entry(db: &Store, items: &[EntryMeta]) -> bool {
    items.iter().any(|item| {
        is_exempt_text(&item.body)
            || item.title.as_deref().is_some_and(is_exempt_text)
            || item.detail.as_deref().is_some_and(is_exempt_text)
            || item.task_id.is_some_and(|tid| task_is_exempt(db, tid))
    })
}

fn is_dispatch_item_done(item: &EntryMeta) -> bool {
    let body = item.body.as_str();
    body.contains("event=\"dispatch_item_done\"")
        || body.starts_with("[Dispatch item_done]")
        || body.starts_with("[Dispatch item_integrated]")
}

fn is_wave_entry(agent: &Agent, item: &EntryMeta) -> bool {
    agent.is_leader()
        && ((item.group_id == agent.group_id
            && item.task_id.is_some()
            && item.action.as_deref() == Some("submitted"))
            || is_dispatch_item_done(item))
}

pub(super) fn has_wave_entry(agent: &Agent, items: &[EntryMeta]) -> bool {
    items.iter().any(|item| is_wave_entry(agent, item))
}

pub(super) fn has_active_leaf_tasks(db: &Store, group_id: GroupId, leader_id: AgentId) -> bool {
    let Ok(tasks) = db.list_tasks(group_id) else {
        return false;
    };
    let Ok(agents) = db.list_agents(group_id) else {
        return false;
    };
    tasks
        .iter()
        .any(|task| is_active_leaf_task(task, group_id, leader_id, &agents))
}

fn is_active_leaf_task(
    task: &Task,
    group_id: GroupId,
    leader_id: AgentId,
    agents: &[Agent],
) -> bool {
    if task.group_id != group_id
        || task.assignee_agent_id == leader_id
        || task.kind == TaskKind::Decide
        || task.phase == TaskPhase::Blocked
        || !matches!(task.status, TaskStatus::Open | TaskStatus::Repairing)
    {
        return false;
    }
    agents
        .iter()
        .find(|a| a.id == task.assignee_agent_id)
        .is_some_and(|a| !a.is_retired())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_60s_sliding_and_120s_cap() {
        assert_eq!(DEFAULT_MS, 60_000);
        assert_eq!(CAP_MS, 120_000);
        assert!(DEFAULT_MS <= MAX_MS);
        assert!(CAP_MS <= MAX_CAP_MS);
    }

    #[test]
    fn delay_slides_up_to_hard_cap() {
        let start = Instant::now();
        let win = Duration::from_secs(60);
        let cap = Duration::from_secs(120);
        assert_eq!(delay(start, start, start, win, cap), Some(win));
        let second = start + Duration::from_secs(45);
        assert_eq!(
            delay(start, second, start + Duration::from_secs(60), win, cap),
            Some(Duration::from_secs(45))
        );
        let third = start + Duration::from_secs(90);
        assert_eq!(
            delay(start, third, start + Duration::from_secs(105), win, cap),
            Some(Duration::from_secs(15))
        );
        assert_eq!(
            delay(start, third, start + Duration::from_secs(120), win, cap),
            None
        );
        assert_eq!(delay(start, start, start, Duration::ZERO, cap), None);
    }

    #[test]
    fn exempt_markers_match_without_false_positives() {
        for text in [
            "[blocked] waiting for token",
            "[FAILED] tests red",
            "blocked: missing credentials",
            "failed: timeout",
            "status: blocked",
            "verdict: failed",
            "outcome: blocked",
            "blocked",
            "failed",
            "[escalate] need human",
            "escalate: prod incident",
            "[P0] stop",
            "[urgent] check",
        ] {
            assert!(is_exempt_text(text), "expected exempt: {text}");
        }
        for text in [
            "Implemented wave fan-in barrier",
            "Resolved failed lint check cleanly",
            "Unblocked CI pipeline and submitted patch",
        ] {
            assert!(!is_exempt_text(text), "unexpected exempt: {text}");
        }
    }

    #[test]
    fn dispatch_item_done_joins_wave_barrier() {
        let now = Clock::now_utc();
        let gid = GroupId::new();
        let leader = Agent {
            id: AgentId::new(),
            group_id: gid,
            template_id: None,
            provider_id: None,
            name: "Leader".into(),
            tags: vec![SYSTEM_LEADER.into()],
            harness: HarnessKind::Codex,
            tier: Tier::Heavy,
            model: "gpt".into(),
            effort: Effort::Medium,
            context: None,
            cwd: None,
            repo_root: None,
            base_branch: None,
            worktree_path: None,
            branch: None,
            active_lease: None,
            turn_state: TurnState::Completed,
            created_at: now,
            retired_at: None,
            retire_reason: None,
        };
        let meta = EntryMeta {
            group_id: gid,
            seq: 1,
            body: "[Dispatch item_done] Target".into(),
            task_id: None,
            action: None,
            title: None,
            detail: None,
        };
        assert!(has_wave_entry(&leader, &[meta]));
    }
}
