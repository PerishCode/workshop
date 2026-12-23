use crate::{inbox::format, routes::agent::Delivery, *};
use std::time::Duration;

pub fn tick_interval() -> Duration {
    std::env::var("WORKSHOP_HINT_TICK_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(|ms| Duration::from_millis(ms.max(10)))
        .unwrap_or_else(|| Duration::from_secs(30))
}

fn interval_override_ms() -> Option<u64> {
    std::env::var("WORKSHOP_HINT_INTERVAL_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(|ms| ms.max(1))
}

fn effective_interval(cfg: &HintConfig, group: &Group, override_ms: Option<u64>) -> time::Duration {
    if let Some(ms) = override_ms {
        return time::Duration::milliseconds(ms.min(i64::MAX as u64) as i64);
    }
    let mins = group
        .effective_cadence(cfg.interval_mins)
        .minutes()
        .unwrap_or_else(|| {
            HintCadence::snap_minutes(group.hint_interval_mins.unwrap_or(cfg.interval_mins))
                .minutes()
                .unwrap_or(30)
        });
    time::Duration::minutes(i64::from(mins))
}

fn hint_message(cfg: &HintConfig, group: &Group) -> String {
    let tier = group.effective_cadence(cfg.interval_mins);
    format!(
        "{}\n[cadence: {}; adjust with `workshop group hint cadence <15m|30m|1h|2h|6h|24h|off|until-human>`]",
        cfg.message, tier
    )
}

fn group_eligible(
    cfg: &HintConfig,
    group: &Group,
    leader: &Agent,
    has_open_work: bool,
    baseline: time::OffsetDateTime,
    now: time::OffsetDateTime,
    override_ms: Option<u64>,
) -> bool {
    if !cfg.enabled || group.is_retired() || group.hint_muted || group.hint_until_human {
        return false;
    }
    if group.hint_snoozed_until.is_some_and(|until| until > now) {
        return false;
    }
    if group.hint_consecutive >= cfg.max_consecutive {
        return false;
    }
    if leader.group_id != group.id
        || leader.is_retired()
        || leader.active_lease.is_none()
        || !super::idle(leader.turn_state)
    {
        return false;
    }
    if cfg.condition == HintCondition::OpenWork && !has_open_work {
        return false;
    }
    let baseline = group.last_hint_at.map_or(baseline, |h| baseline.max(h));
    now - baseline >= effective_interval(cfg, group, override_ms)
}

fn collect_due(
    app: &App,
    db: &Store,
    now: time::OffsetDateTime,
) -> Vec<(GroupId, AgentId, String)> {
    let Ok(cfg) = db.get_hint_config() else {
        return Vec::new();
    };
    if !cfg.enabled {
        return Vec::new();
    }
    let Ok(groups) = db.list_groups() else {
        return Vec::new();
    };
    let override_ms = interval_override_ms();
    let mut due = Vec::new();
    for group in groups {
        if let Some((gid, aid)) = check_group(app, db, &cfg, &group, now, override_ms) {
            due.push((gid, aid, hint_message(&cfg, &group)));
        }
    }
    due
}

fn check_group(
    app: &App,
    db: &Store,
    cfg: &HintConfig,
    group: &Group,
    now: time::OffsetDateTime,
    override_ms: Option<u64>,
) -> Option<(GroupId, AgentId)> {
    let leader_id = group.leader_agent_id?;
    if app.inbox.has_items(leader_id) {
        return None;
    }
    let leader = db.get_agent(leader_id).ok().flatten()?;
    let has_open_work = match cfg.condition {
        HintCondition::OpenWork => db.group_has_open_work(group.id).unwrap_or(false),
        HintCondition::Always => true,
    };
    let baseline = db.group_last_activity(group).unwrap_or(group.created_at);
    group_eligible(
        cfg,
        group,
        &leader,
        has_open_work,
        baseline,
        now,
        override_ms,
    )
    .then_some((group.id, leader_id))
}

async fn deliver_hint(app: &App, group_id: GroupId, agent_id: AgentId, message: String) {
    let wire = format::format_system_xml("idle_hint", &message);
    let delivery = Delivery {
        wire,
        display: message,
        origin: TurnOrigin::System,
        source_label: Some("idle_hint".into()),
        source_ref: None,
        trigger_task_id: None,
        steer: false,
    };
    if routes::agent::deliver_prompt(app, group_id, agent_id, delivery)
        .await
        .is_err()
    {
        return;
    }
    let db = app.db.lock().await;
    let Ok(Some(mut latest)) = db.get_group(group_id) else {
        return;
    };
    if latest.is_retired() {
        return;
    }
    let now = Clock::now_utc();
    latest.hint_consecutive += 1;
    latest.last_hint_at = Some(now);
    latest.updated_at = now;
    if db.update_group(&latest).is_ok() {
        let _ = app.emit(&db, Some(group_id), EventPayload::GroupChanged(latest));
    }
}

pub async fn tick(app: &App) {
    if app.upgrade.draining().await {
        return;
    }
    let due = {
        let db = app.db.lock().await;
        collect_due(app, &db, Clock::now_utc())
    };
    for (group_id, agent_id, message) in due {
        deliver_hint(app, group_id, agent_id, message).await;
    }
    super::secretary::tick_wakes_and_dispatches(app).await;
    super::stall::tick(app).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(now: time::OffsetDateTime) -> (HintConfig, Group, Agent) {
        let gid = GroupId::new();
        let aid = AgentId::new();
        let cfg = HintConfig::default();
        let group = Group {
            id: gid,
            parent_group_id: None,
            title: "Test".into(),
            goal: None,
            scope: None,
            bylaws_rev: 0,
            labels: Vec::new(),
            leader_agent_id: Some(aid),
            status: GroupStatus::Active,
            sort_order: None,
            hint_muted: false,
            hint_snoozed_until: None,
            hint_until_human: false,
            hint_interval_mins: None,
            hint_consecutive: 0,
            last_hint_at: None,
            retired_at: None,
            retire_reason: None,
            created_at: now - time::Duration::hours(2),
            updated_at: now - time::Duration::hours(2),
        };
        let leader = Agent {
            id: aid,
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
            active_lease: Some(LeaseId::new()),
            turn_state: TurnState::Completed,
            created_at: now - time::Duration::hours(2),
            retired_at: None,
            retire_reason: None,
        };
        (cfg, group, leader)
    }

    #[test]
    fn eligibility_respects_kill_switch_silencers_open_work_and_cap() {
        let now = Clock::now_utc();
        let old = now - time::Duration::minutes(35);
        let (mut cfg, mut group, mut leader) = fixture(now);

        assert!(group_eligible(&cfg, &group, &leader, true, old, now, None));

        cfg.enabled = false;
        assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
        cfg.enabled = true;

        assert!(!group_eligible(
            &cfg, &group, &leader, false, old, now, None
        ));
        cfg.condition = HintCondition::Always;
        assert!(group_eligible(&cfg, &group, &leader, false, old, now, None));
        cfg.condition = HintCondition::OpenWork;

        group.hint_muted = true;
        assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
        group.hint_muted = false;

        group.hint_until_human = true;
        assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
        group.hint_until_human = false;

        group.hint_snoozed_until = Some(now + time::Duration::minutes(5));
        assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
        group.hint_snoozed_until = Some(now - time::Duration::minutes(1));
        assert!(group_eligible(&cfg, &group, &leader, true, old, now, None));

        group.hint_consecutive = cfg.max_consecutive;
        assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
        group.hint_consecutive = 0;

        leader.turn_state = TurnState::Streaming;
        assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
        leader.turn_state = TurnState::Completed;

        let recent = now - time::Duration::minutes(20);
        assert!(!group_eligible(
            &cfg, &group, &leader, true, recent, now, None
        ));
        group.hint_interval_mins = Some(5);
        assert_eq!(
            effective_interval(&cfg, &group, None),
            time::Duration::minutes(15)
        );
        assert!(group_eligible(
            &cfg, &group, &leader, true, recent, now, None
        ));
        group.last_hint_at = Some(now - time::Duration::minutes(10));
        assert!(!group_eligible(
            &cfg, &group, &leader, true, recent, now, None
        ));
        group.last_hint_at = Some(now - time::Duration::minutes(16));
        assert!(group_eligible(
            &cfg, &group, &leader, true, recent, now, None
        ));

        let msg = hint_message(&cfg, &group);
        assert!(msg.contains("cadence: 15m"));
        assert!(msg.contains("workshop group hint cadence <15m|30m|1h|2h|6h|24h|off|until-human>"));

        group.retired_at = Some(now);
        assert!(!group_eligible(&cfg, &group, &leader, true, old, now, None));
    }
}
