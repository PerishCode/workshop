use super::{HierarchyHint, RuntimeBridge};
use crate::*;
use std::{
    collections::HashSet,
    sync::{Mutex as SyncMutex, OnceLock},
};
use time::format_description::well_known::Rfc3339;
use workshop_runtime::profile::{DEFAULT_AGY_COMPACT, NON_LEAF_AGY_COMPACT};

pub const MILESTONE_COMPACT_THRESHOLD: u64 = 100_000;
pub const MILESTONE_COOLDOWN_SECS: i64 = 300;
pub const AUTO_COMPACT_LABEL: &str = "auto_compact";
pub const MILESTONE_COMPACT_REASON: &str = "milestone_wave_idle";
pub const MILESTONE_COMPACT_PROMPT: &str = "/compact Preserve active goals, open decisions, task states, material references, and exact identifiers.";

static IN_FLIGHT: OnceLock<SyncMutex<HashSet<AgentId>>> = OnceLock::new();

struct Claim(AgentId);

impl Claim {
    fn take(agent_id: AgentId) -> Option<Self> {
        let mut set = IN_FLIGHT
            .get_or_init(|| SyncMutex::new(HashSet::new()))
            .lock()
            .unwrap();
        set.insert(agent_id).then_some(Self(agent_id))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        if let Some(set) = IN_FLIGHT.get() {
            set.lock().unwrap().remove(&self.0);
        }
    }
}

pub fn is_non_leaf_seat(agent: &Agent) -> bool {
    agent.is_leader()
        || agent
            .tags
            .iter()
            .any(|t| matches!(t.as_str(), "secretary:deputy" | "secretary:envoy"))
}

pub fn default_for(agent: &Agent, hierarchy: &HierarchyHint) -> String {
    if is_non_leaf_seat(agent) || !matches!(hierarchy, HierarchyHint::None) {
        NON_LEAF_AGY_COMPACT.into()
    } else {
        DEFAULT_AGY_COMPACT.into()
    }
}

fn is_compact_prompt(prompt: &str) -> bool {
    let trimmed = prompt.trim_start().to_ascii_lowercase();
    trimmed == "/compact" || trimmed.starts_with("/compact ") || trimmed.starts_with("/compact\n")
}

fn is_compact_turn(turn: &Turn) -> bool {
    turn.source_label.as_deref() == Some(AUTO_COMPACT_LABEL)
        || turn.source_ref.as_deref() == Some(MILESTONE_COMPACT_REASON)
        || is_compact_prompt(&turn.prompt)
}

fn has_reentry_block(turns: &[Turn], latest: &Turn, now: Clock) -> bool {
    if is_compact_turn(latest) {
        return true;
    }
    let cooldown = time::Duration::seconds(MILESTONE_COOLDOWN_SECS);
    for prior in turns.iter().rev().skip(1) {
        if !is_compact_turn(prior) {
            continue;
        }
        let ref_at = prior.ended_at.unwrap_or(prior.started_at);
        if now - ref_at < cooldown {
            return true;
        }
        if prior.lease_id == latest.lease_id
            && prior.usage.context_used > 0
            && latest.usage.context_used <= prior.usage.context_used
        {
            return true;
        }
    }
    false
}

struct Candidate {
    agent: Agent,
    lease_id: LeaseId,
}

fn check_candidate(
    db: &Store,
    inbox: &inbox::Inbox,
    agent_id: AgentId,
    now: Clock,
) -> Option<Candidate> {
    if inbox.has_items(agent_id) {
        return None;
    }
    let agent = db.get_agent(agent_id).ok().flatten()?;
    if agent.is_retired() || agent.turn_state != TurnState::Completed || !is_non_leaf_seat(&agent) {
        return None;
    }
    let lease_id = agent.active_lease?;
    if db.open_turn(lease_id).ok().flatten().is_some() {
        return None;
    }
    let turns = db
        .list_turns_page(agent.group_id, Some(agent_id), None, None, 20)
        .ok()?
        .items;
    if turns.iter().any(|t| t.ended_at.is_none()) {
        return None;
    }
    let latest = turns.last()?;
    if latest.lease_id != lease_id
        || latest.state != TurnState::Completed
        || latest.usage.context_used <= MILESTONE_COMPACT_THRESHOLD
        || has_reentry_block(&turns, latest, now)
    {
        return None;
    }
    let tasks = db.list_tasks(agent.group_id).ok()?;
    if tasks.iter().any(|t| t.status.is_open_work()) {
        return None;
    }
    Some(Candidate { agent, lease_id })
}

fn record_compact_turn(db: &Store, agent: &Agent, lease: &Lease, now: Clock) -> Api<Turn> {
    let fresh = Turn {
        id: TurnId::new(),
        group_id: lease.group_id,
        agent_id: agent.id,
        lease_id: lease.id,
        template_id: agent.template_id,
        harness: lease.harness,
        model: lease.model.clone(),
        state: agent.turn_state,
        origin: TurnOrigin::System,
        source_label: Some(AUTO_COMPACT_LABEL.into()),
        source_ref: Some(MILESTONE_COMPACT_REASON.into()),
        trigger_task_id: None,
        prompt: MILESTONE_COMPACT_PROMPT.into(),
        steers: Vec::new(),
        output: String::new(),
        tools: Vec::new(),
        tool_outputs: Vec::new(),
        tool_count: 0,
        stdout_bytes: 0,
        usage: TokenUsage::default(),
        started_at: now,
        ended_at: None,
        ops_summary: None,
        error: None,
    };
    db.create_turn(&fresh)?;
    Ok(fresh)
}

fn record_telemetry(db: &mut Store, agent: &Agent, now: Clock) {
    let ts = now.format(&Rfc3339).unwrap_or_default();
    let event = TelemetryEvent {
        ts,
        component: "runtime".into(),
        action: AUTO_COMPACT_LABEL.into(),
        label: Some(MILESTONE_COMPACT_REASON.into()),
        track: Some(agent.id.to_string()),
        surface: Some(agent.harness.slug().into()),
        group_id: Some(agent.group_id.to_string()),
        duration_ms: None,
    };
    let _ = db.insert_telemetry(&[event]);
}

pub async fn maybe_trigger_milestone(app: &App, agent_id: AgentId) -> bool {
    let Some(_claim) = Claim::take(agent_id) else {
        return false;
    };
    let lease_hint = {
        let db = app.db.lock().await;
        check_candidate(&db, &app.inbox, agent_id, Clock::now_utc()).map(|c| c.lease_id)
    };
    let Some(lease_id) = lease_hint else {
        return false;
    };
    let Ok(_operation) = app.operation(agent_id).await else {
        return false;
    };
    let _prompt_guard = app.prompt_lock(lease_id).await;
    let candidate = {
        let db = app.db.lock().await;
        check_candidate(&db, &app.inbox, agent_id, Clock::now_utc())
    };
    let Some(candidate) = candidate else {
        return false;
    };
    if candidate.lease_id != lease_id || app.inbox.has_items(agent_id) {
        return false;
    }
    let Ok(next_state) = app
        .bridge
        .prompt(&candidate.agent, MILESTONE_COMPACT_PROMPT.into(), false)
        .await
    else {
        return false;
    };
    let mut db = app.db.lock().await;
    let Ok(Some(mut agent)) = db.get_agent(agent_id) else {
        return false;
    };
    if agent.is_retired() || agent.active_lease != Some(lease_id) {
        return false;
    }
    let now = Clock::now_utc();
    app.inbox.touch(agent_id);
    agent.turn_state = next_state;
    if db.update_agent(&agent).is_err() {
        return false;
    }
    if let Ok(Some(lease)) = db.get_lease(lease_id)
        && let Ok(turn) = record_compact_turn(&db, &agent, &lease, now)
    {
        record_telemetry(&mut db, &agent, now);
        let _ = app.emit(&db, Some(agent.group_id), EventPayload::TurnChanged(turn));
    }
    let _ = app.emit(
        &db,
        Some(agent.group_id),
        EventPayload::AgentChanged(agent.clone()),
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::log::tests::test_app;

    fn seed_seat(app: &App, tags: &[&str]) -> (GroupId, AgentId, LeaseId) {
        let now = Clock::now_utc().format(&Rfc3339).unwrap();
        let (gid, aid, lid) = (GroupId::new(), AgentId::new(), LeaseId::new());
        let g: Group = serde_json::from_value(json!({
            "id": gid, "title": "CompactTest", "status": "active",
            "created_at": now, "updated_at": now
        }))
        .unwrap();
        let a: Agent = serde_json::from_value(json!({
            "id": aid, "group_id": gid, "name": "Seat", "tags": tags,
            "harness": "antigravity", "tier": "standard", "model": "gemini-4-neon-high",
            "effort": "high", "turn_state": "completed", "created_at": now
        }))
        .unwrap();
        let l: Lease = serde_json::from_value(json!({
            "id": lid, "agent_id": aid, "group_id": gid, "generation": 1,
            "harness": "antigravity", "model": "gemini-4-neon-high", "token_hash": "hash",
            "thread_ref": "thr-1", "active": true, "started_at": now, "ended_at": null
        }))
        .unwrap();
        let mut db = app.db.try_lock().unwrap();
        db.create_group(&g).unwrap();
        db.create_agent(&a).unwrap();
        let issued = db.issue_lease(l).unwrap();
        (gid, aid, issued.id)
    }

    fn seed_turn(
        app: &App,
        ids: (GroupId, AgentId, LeaseId),
        ctx: u64,
        age_secs: i64,
        origin: TurnOrigin,
        compact: bool,
    ) {
        let (gid, aid, lid) = ids;
        let end = Clock::now_utc() - time::Duration::seconds(age_secs);
        let ended = origin != TurnOrigin::Human;
        let turn = Turn {
            id: TurnId::new(),
            group_id: gid,
            agent_id: aid,
            lease_id: lid,
            template_id: None,
            harness: HarnessKind::Antigravity,
            model: "gemini-4-neon-high".into(),
            state: if ended {
                TurnState::Completed
            } else {
                TurnState::Started
            },
            origin,
            source_label: compact.then(|| AUTO_COMPACT_LABEL.into()),
            source_ref: compact.then(|| MILESTONE_COMPACT_REASON.into()),
            trigger_task_id: None,
            prompt: if compact {
                MILESTONE_COMPACT_PROMPT
            } else {
                "work"
            }
            .into(),
            steers: Vec::new(),
            output: String::new(),
            tools: Vec::new(),
            tool_outputs: Vec::new(),
            tool_count: 0,
            stdout_bytes: 0,
            usage: TokenUsage {
                context_used: ctx,
                ..Default::default()
            },
            started_at: end - time::Duration::seconds(5),
            ended_at: ended.then_some(end),
            ops_summary: None,
            error: None,
        };
        app.db.try_lock().unwrap().create_turn(&turn).unwrap();
    }

    fn seed_task(app: &App, gid: GroupId, assignee: AgentId, status: TaskStatus) {
        let now = Clock::now_utc();
        let mut task = Task {
            id: TaskId::new(),
            group_id: gid,
            kind: TaskKind::Implement,
            assignee_agent_id: assignee,
            issuer_agent_id: None,
            status: TaskStatus::Open,
            repair_budget: 1,
            repair_count: 0,
            title: "work".into(),
            summary: None,
            material_ids: Vec::new(),
            verdict: None,
            item_id: None,
            parent_task_id: None,
            phase: TaskPhase::Working,
            progress: None,
            status_note: None,
            steps: Vec::new(),
            started_at: Some(now),
            submitted_at: None,
            settled_at: None,
            created_at: now,
            updated_at: now,
        };
        let db = app.db.try_lock().unwrap();
        db.create_task(&task).unwrap();
        if status != TaskStatus::Open {
            task.status = status;
            db.overwrite_task(&task).unwrap();
        }
    }

    #[test]
    fn default_compact_tightens_non_leaf_and_keeps_leaf() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let (_, leader, _) = seed_seat(&app, &[SYSTEM_LEADER]);
        let (_, deputy, _) = seed_seat(&app, &[SYSTEM_WORKER, "secretary:deputy"]);
        let (_, envoy, _) = seed_seat(&app, &[SYSTEM_WORKER, "secretary:envoy"]);
        let (_, leaf, _) = seed_seat(&app, &[SYSTEM_WORKER]);
        let db = app.db.try_lock().unwrap();
        for id in [leader, deputy, envoy] {
            let a = db.get_agent(id).unwrap().unwrap();
            assert_eq!(default_for(&a, &HierarchyHint::None), "120K");
        }
        let leaf_a = db.get_agent(leaf).unwrap().unwrap();
        assert_eq!(default_for(&leaf_a, &HierarchyHint::None), "180K");
        assert_eq!(default_for(&leaf_a, &HierarchyHint::L1Leader), "120K");
        assert_eq!(default_for(&leaf_a, &HierarchyHint::Secretary), "120K");
    }

    #[tokio::test]
    async fn milestone_triggers_for_idle_non_leaf_and_records_telemetry() {
        for tags in [
            vec![SYSTEM_LEADER],
            vec![SYSTEM_WORKER, "secretary:deputy"],
            vec![SYSTEM_WORKER, "secretary:envoy"],
        ] {
            let dir = tempfile::tempdir().unwrap();
            let app = test_app(dir.path());
            let ids = seed_seat(&app, &tags);
            seed_task(&app, ids.0, ids.1, TaskStatus::Settled);
            seed_turn(&app, ids, 100_001, 2, TurnOrigin::Board, false);
            assert!(maybe_trigger_milestone(&app, ids.1).await);
            let db = app.db.lock().await;
            let turns = db
                .list_turns_page(ids.0, Some(ids.1), None, None, 10)
                .unwrap()
                .items;
            assert_eq!(turns.len(), 2);
            let compact = turns.last().unwrap();
            assert_eq!(compact.source_label.as_deref(), Some(AUTO_COMPACT_LABEL));
            assert_eq!(
                compact.source_ref.as_deref(),
                Some(MILESTONE_COMPACT_REASON)
            );
            assert!(compact.prompt.starts_with("/compact "));
            let summary = db
                .telemetry_summary(Some("24h"), None, Some(&ids.0.to_string()))
                .unwrap();
            assert_eq!(summary.actions.get(AUTO_COMPACT_LABEL).copied(), Some(1));
            let target = (AUTO_COMPACT_LABEL, Some(MILESTONE_COMPACT_REASON));
            let has_reason = summary
                .top_controls
                .iter()
                .any(|c| (c.action.as_str(), c.label.as_deref()) == target);
            assert!(has_reason);
        }
    }

    #[tokio::test]
    async fn milestone_blocks_leaf_threshold_open_task_inbox_and_human_turn() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let leaf = seed_seat(&app, &[SYSTEM_WORKER]);
        seed_turn(&app, leaf, 150_000, 2, TurnOrigin::Board, false);
        assert!(!maybe_trigger_milestone(&app, leaf.1).await);

        let exact = seed_seat(&app, &[SYSTEM_LEADER]);
        seed_turn(&app, exact, 100_000, 2, TurnOrigin::Board, false);
        assert!(!maybe_trigger_milestone(&app, exact.1).await);

        let busy = seed_seat(&app, &[SYSTEM_LEADER]);
        seed_task(&app, busy.0, busy.1, TaskStatus::Open);
        seed_turn(&app, busy, 120_000, 2, TurnOrigin::Board, false);
        assert!(!maybe_trigger_milestone(&app, busy.1).await);

        let queued = seed_seat(&app, &[SYSTEM_LEADER]);
        seed_turn(&app, queued, 120_000, 2, TurnOrigin::Board, false);
        app.inbox.enqueue(
            queued.1,
            inbox::Item {
                group_id: queued.0,
                seq: 1,
                author: "Worker".into(),
                body: "waiting".into(),
                queued_at: std::time::Instant::now(),
                task: None,
            },
            Vec::new(),
        );
        assert!(!maybe_trigger_milestone(&app, queued.1).await);

        let human = seed_seat(&app, &[SYSTEM_LEADER]);
        seed_turn(&app, human, 120_000, 10, TurnOrigin::Board, false);
        seed_turn(&app, human, 0, 1, TurnOrigin::Human, false);
        assert!(!maybe_trigger_milestone(&app, human.1).await);
    }

    #[tokio::test]
    async fn milestone_anti_reentry_prevents_compact_loops() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let s1 = seed_seat(&app, &[SYSTEM_LEADER]);
        seed_turn(&app, s1, 130_000, 600, TurnOrigin::System, true);
        assert!(!maybe_trigger_milestone(&app, s1.1).await);

        seed_turn(&app, s1, 120_000, 10, TurnOrigin::Board, false);
        assert!(!maybe_trigger_milestone(&app, s1.1).await);

        let s2 = seed_seat(&app, &[SYSTEM_LEADER]);
        seed_turn(&app, s2, 120_000, 60, TurnOrigin::System, true);
        seed_turn(&app, s2, 140_000, 1, TurnOrigin::Board, false);
        assert!(!maybe_trigger_milestone(&app, s2.1).await);

        let s3 = seed_seat(&app, &[SYSTEM_LEADER]);
        seed_turn(&app, s3, 25_000, 600, TurnOrigin::System, true);
        seed_turn(&app, s3, 110_000, 1, TurnOrigin::Board, false);
        assert!(maybe_trigger_milestone(&app, s3.1).await);
    }
}
