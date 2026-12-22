use super::*;
use std::{fs, path::PathBuf};

fn bad_request(msg: &str) -> Failure {
    Failure(StatusCode::BAD_REQUEST, msg.into())
}

pub(super) fn resumable_thread(
    db: &Store,
    group_id: GroupId,
    agent_id: AgentId,
    harness: HarnessKind,
) -> Api<String> {
    let latest =
        db.list_leases(group_id)?.into_iter().rev().find(|l| {
            l.agent_id == agent_id && l.thread_ref.as_deref().is_some_and(|s| !s.is_empty())
        });
    let Some(lease) = latest else {
        return Err(bad_request("no resumable thread for agent"));
    };
    if lease.harness != harness {
        return Err(bad_request("cannot resume thread across different harness"));
    }
    Ok(lease.thread_ref.unwrap())
}

pub(crate) fn enforce_model_policy(
    db: &Store,
    group: &Group,
    model: &str,
    tags: &[String],
) -> Api<()> {
    if !model.to_ascii_lowercase().contains("carbon-high") {
        return Ok(());
    }
    let secretary = db.get_secretary_config()?.group_id == Some(group.id)
        && tags.iter().any(|tag| tag == "system:leader");
    if secretary
        || group.has_label("research:frontier")
        || tags.iter().any(|tag| tag == "research:frontier")
    {
        return Ok(());
    }
    Err(bad_request(
        "carbon-high is restricted, use agy-neon-standard (gemini-4-neon-high) or add research:frontier",
    ))
}

pub(crate) fn enforce_leaf_template(
    db: &Store,
    template_id: Option<TemplateId>,
    tags: &[String],
) -> Api<()> {
    if tags
        .iter()
        .any(|t| t == SYSTEM_LEADER || t.starts_with("secretary:"))
    {
        return Ok(());
    }
    let Some(tid) = template_id else {
        return Ok(());
    };
    let Some(tpl) = db.get_template(tid)? else {
        return Ok(());
    };
    if tpl.name == "agy-neon-standard" {
        return Err(bad_request(
            "agy-neon-standard is reserved for Group Leaders and Secretary Deputies; omit --template or use agy-standard (gemini-helium-high) / codex-standard for leaf workers",
        ));
    }
    Ok(())
}

pub(crate) fn leader_name(value: Option<String>) -> String {
    value
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Leader".into())
}

pub(crate) fn source_thread(db: &Store, source: Option<&(Agent, Group)>) -> Api<Option<String>> {
    Ok(source
        .and_then(|(agent, _)| agent.active_lease)
        .and_then(|id| db.get_lease(id).ok().flatten())
        .and_then(|lease| lease.thread_ref))
}

pub(crate) fn sanitize_fork(agent: Option<&Agent>, implicit: bool, labels: &[String]) -> bool {
    agent.is_some_and(|value| value.model.to_ascii_lowercase().contains("carbon-high"))
        && implicit
        && !labels.iter().any(|label| label == "research:frontier")
}

pub(crate) fn parse_parent(value: &str) -> Api<GroupId> {
    value
        .parse::<GroupId>()
        .map_err(|_| StatusCode::BAD_REQUEST.into())
}

pub(crate) fn parent_label((_, group): &(Agent, Group)) -> String {
    format!("Parent · {}", group.title)
}
pub(crate) fn fork_prompt(
    boundary: Option<&str>,
    mode: Option<&str>,
    handoff: &str,
    mission: Option<&str>,
) -> Option<String> {
    let prefix = boundary?;
    Some(match (mode, mission) {
        (Some("snapshot"), Some(mission)) => format!("{prefix}\n{handoff}\n\n{mission}"),
        (_, Some(mission)) => format!("{prefix}\n\n{mission}"),
        (Some("snapshot"), None) => format!("{prefix}\n{handoff}"),
        (_, None) => prefix.to_string(),
    })
}

pub(super) fn baseline(db: &Store, group: GroupId, agent: AgentId) -> Api<()> {
    if let Some(post) = db.list_posts(group, 0)?.last() {
        db.upsert_cursor(&Cursor {
            agent_id: agent,
            last_seq: post.seq,
            updated_at: Clock::now_utc(),
        })?;
    }
    Ok(())
}

pub(super) fn resolve_cwd(app: &App, agent: &Agent) -> Api<PathBuf> {
    if let Some(dir) = agent.effective_dir() {
        return Ok(dir.to_path_buf());
    }
    let dir = app
        .config
        .dir
        .join("groups")
        .join(agent.group_id.to_string());
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub(super) fn resolve_template(
    db: &Store,
    group: &Group,
    input: &Spawn,
    quota: &QuotaSnapshot,
) -> Option<String> {
    if input.template_id.is_some() || input.model.is_some() {
        return None;
    }
    let preferred = if matches!(
        input.task_kind,
        Some(TaskKind::Investigate | TaskKind::Verify)
    ) {
        ["pi-light", "agy-light", "codex-light"]
    } else if group.has_label("routing:light-canary") && !group.has_label("core-business") {
        match input.task_kind {
            Some(TaskKind::Implement | TaskKind::Repair) => {
                ["codex-light", "agy-light", "agy-light"]
            }
            _ => ["agy-light", "agy-light", "agy-light"],
        }
    } else {
        let remaining = |id: &str| quota_remaining(quota, id);
        if remaining("antigravity") >= remaining("codex") {
            ["agy-standard", "codex-standard", "agy-standard"]
        } else {
            ["codex-standard", "agy-standard", "codex-standard"]
        }
    };
    preferred
        .into_iter()
        .find(|name| db.find_template(name).ok().flatten().is_some())
        .map(str::to_string)
}

pub(crate) fn provider_id(
    input: Option<ProviderId>,
    inherited: Option<&Agent>,
) -> Option<ProviderId> {
    input.or_else(|| inherited.and_then(|agent| agent.provider_id))
}

pub(crate) fn leader_template(
    db: &Store,
    source: bool,
    sanitize_fork: bool,
    template_id: Option<TemplateId>,
    template: Option<&str>,
    model: Option<&str>,
    harness: Option<HarnessKind>,
) -> Api<(Option<TemplateId>, Option<HarnessKind>, Option<String>)> {
    let implicit_new = !source
        && template_id.is_none()
        && template.is_none()
        && model.is_none()
        && harness.is_none();
    if !sanitize_fork && !implicit_new {
        return Ok((None, None, None));
    }
    if let Some(item) = db
        .find_template("agy-neon-standard")?
        .or(db.find_template("agy-standard")?)
    {
        return Ok((Some(item.id), None, None));
    }
    if sanitize_fork {
        return Ok((
            None,
            Some(HarnessKind::Antigravity),
            Some("gemini-4-neon-high".into()),
        ));
    }
    Ok((None, None, None))
}

fn quota_remaining(quota: &QuotaSnapshot, id: &str) -> f64 {
    quota
        .providers
        .iter()
        .find(|provider| provider.id == id)
        .map(|provider| {
            provider
                .buckets
                .iter()
                .map(|bucket| bucket.remaining_pct)
                .fold(100.0, f64::min)
        })
        .unwrap_or(0.0)
}

fn step_reminder(db: &Store, agent: &Agent) -> String {
    let secretary_group = db.get_secretary_config().ok().and_then(|c| c.group_id);
    let in_secretary = secretary_group == Some(agent.group_id)
        || agent.tags.iter().any(|t| t.starts_with("secretary:"));
    if in_secretary {
        "Step 6 reached. Use workshop scout for read-only investigation, and hand hands-on execution to a leaf worker or workshop secretary dispatch.".into()
    } else {
        "Step 6 reached. Spawn/assign a leaf worker via \"workshop agent spawn --template <codex-standard|agy-standard|pi-light>\" + \"workshop task create --assignee <name> --wake\", or run read-only \"workshop scout\".".into()
    }
}

pub(crate) fn record_tool(
    db: &Store,
    lease_id: LeaseId,
    tool: &str,
    detail: &str,
) -> Api<(bool, Option<(Agent, String)>)> {
    let target = match db.open_turn(lease_id)? {
        Some(turn) => Some(turn),
        None => db.latest_turn(lease_id)?,
    };
    let Some(mut turn) = target else {
        return Ok((false, None));
    };
    if turn
        .tools
        .last()
        .is_some_and(|last| last.tool == tool && last.detail == detail)
    {
        return Ok((false, None));
    }
    turn.tool_count = turn.effective_tool_count().saturating_add(1);
    if turn.tools.len() >= 64 {
        let excess = turn.tools.len() - 63;
        turn.tools.drain(0..excess);
    }
    turn.tools.push(ToolTrace {
        tool: tool.to_string(),
        detail: detail.to_string(),
    });
    let agent = db.get_agent(turn.agent_id)?;
    let should_steer = matches!(turn.state, TurnState::Started | TurnState::Streaming)
        && agent
            .as_ref()
            .is_some_and(|a| a.is_leader() || a.tags.iter().any(|tag| tag == "secretary:deputy"))
        && !turn
            .steers
            .iter()
            .any(|item| item.source_ref.as_deref() == Some("guard:step_budget"))
        && turn.effective_tool_count() >= 6;
    let steer = if should_steer {
        let Some(agent) = agent else {
            db.update_turn(&turn)?;
            return Ok((true, None));
        };
        let reminder = step_reminder(db, &agent);
        turn.steers.push(TurnSteer {
            id: TurnId::new().to_string(),
            origin: TurnOrigin::System,
            source_label: Some("Step Guard".into()),
            source_ref: Some("guard:step_budget".into()),
            text: reminder.clone(),
            sent_at: Clock::now_utc(),
            output_offset: Some(turn.output.encode_utf16().count()),
            tool_index: turn.tools.len(),
        });
        Some((agent, reminder))
    } else {
        None
    };
    db.update_turn(&turn)?;
    Ok((true, steer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::log::tests::test_app;

    fn seed_agent_turn(app: &App, tags: Vec<String>) -> (GroupId, AgentId, LeaseId) {
        let now = Clock::now_utc();
        let mut db = app.db.blocking_lock();
        let gid = GroupId::new();
        db.create_group(&Group {
            id: gid,
            parent_group_id: None,
            title: "Guard".into(),
            goal: None,
            scope: None,
            bylaws_rev: 0,
            labels: Vec::new(),
            leader_agent_id: None,
            status: GroupStatus::Active,
            sort_order: None,
            retired_at: None,
            retire_reason: None,
            hint_muted: false,
            hint_until_human: false,
            hint_snoozed_until: None,
            hint_interval_mins: None,
            hint_consecutive: 0,
            last_hint_at: None,
            created_at: now,
            updated_at: now,
        })
        .unwrap();
        let aid = AgentId::new();
        let lid = LeaseId::new();
        db.create_agent(&Agent {
            id: aid,
            group_id: gid,
            name: "Seat".into(),
            tags,
            template_id: None,
            provider_id: None,
            harness: HarnessKind::Codex,
            tier: Tier::Standard,
            model: "gpt-5.4".into(),
            effort: Effort::Medium,
            context: None,
            cwd: None,
            repo_root: None,
            branch: None,
            base_branch: None,
            worktree_path: None,
            active_lease: None,
            turn_state: TurnState::Streaming,
            retired_at: None,
            retire_reason: None,
            created_at: now,
        })
        .unwrap();
        db.issue_lease(Lease {
            id: lid,
            agent_id: aid,
            group_id: gid,
            generation: 0,
            harness: HarnessKind::Codex,
            model: "gpt-5.4".into(),
            token_hash: lid.to_string(),
            thread_ref: None,
            charter_rev: 1,
            bylaws_rev: 0,
            active: true,
            started_at: now,
            ended_at: None,
        })
        .unwrap();
        db.create_turn(&Turn {
            id: TurnId::new(),
            group_id: gid,
            agent_id: aid,
            lease_id: lid,
            template_id: None,
            harness: HarnessKind::Codex,
            model: "gpt-5.4".into(),
            state: TurnState::Streaming,
            origin: TurnOrigin::Human,
            source_label: None,
            source_ref: None,
            prompt: "work".into(),
            steers: Vec::new(),
            output: String::new(),
            tools: Vec::new(),
            tool_count: 0,
            usage: TokenUsage::default(),
            started_at: now,
            ended_at: None,
            ops_summary: None,
            error: None,
        })
        .unwrap();
        (gid, aid, lid)
    }

    #[test]
    fn record_tool_tracks_over_64_and_steers_non_leaf_once_at_step_6() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let (_, _, deputy_lease) =
            seed_agent_turn(&app, vec![SYSTEM_WORKER.into(), "secretary:deputy".into()]);
        let (_, _, leaf_lease) = seed_agent_turn(&app, vec![SYSTEM_WORKER.into()]);
        let db = app.db.blocking_lock();

        let mut steer_hits = 0;
        for step in 1..=70 {
            let (recorded, steer) =
                record_tool(&db, deputy_lease, "read_file", &format!("f{step}.rs")).unwrap();
            assert!(recorded);
            if step < 6 {
                assert!(steer.is_none());
            } else if step == 6 {
                let (_, msg) = steer.unwrap();
                assert!(msg.contains("workshop secretary dispatch"));
                assert!(msg.contains("workshop scout"));
                steer_hits += 1;
            } else {
                assert!(steer.is_none());
            }
        }
        assert_eq!(steer_hits, 1);
        let deputy_turn = db.open_turn(deputy_lease).unwrap().unwrap();
        assert_eq!(deputy_turn.tools.len(), 64);
        assert_eq!(deputy_turn.tool_count, 70);
        assert_eq!(deputy_turn.effective_tool_count(), 70);
        assert_eq!(
            deputy_turn
                .steers
                .iter()
                .filter(|s| s.source_ref.as_deref() == Some("guard:step_budget"))
                .count(),
            1
        );

        for step in 1..=10 {
            let (_, steer) =
                record_tool(&db, leaf_lease, "read_file", &format!("l{step}.rs")).unwrap();
            assert!(steer.is_none());
        }
        let leaf_turn = db.open_turn(leaf_lease).unwrap().unwrap();
        assert_eq!(leaf_turn.tool_count, 10);
        assert!(leaf_turn.steers.is_empty());
    }

    #[test]
    fn step_budget_reminder_splits_group_leader_and_secretary_seat() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let (_, _, regular_leader) = seed_agent_turn(&app, vec![SYSTEM_LEADER.into()]);
        let (sec_gid, _, sec_leader) = seed_agent_turn(&app, vec![SYSTEM_LEADER.into()]);
        let db = app.db.blocking_lock();
        db.save_secretary_config(&SecretaryConfig {
            group_id: Some(sec_gid),
            ..Default::default()
        })
        .unwrap();

        let mut regular_msg = String::new();
        let mut secretary_msg = String::new();
        for step in 1..=6 {
            let reg = record_tool(&db, regular_leader, "read_file", &format!("r{step}.rs"));
            if let Some((_, msg)) = reg.unwrap().1 {
                regular_msg = msg;
            }
            let sec = record_tool(&db, sec_leader, "read_file", &format!("s{step}.rs"));
            if let Some((_, msg)) = sec.unwrap().1 {
                secretary_msg = msg;
            }
        }
        assert!(regular_msg.contains("workshop agent spawn"));
        assert!(regular_msg.contains("workshop scout"));
        assert!(!regular_msg.contains("secretary dispatch"));
        assert!(secretary_msg.contains("workshop secretary dispatch"));
        assert!(secretary_msg.contains("workshop scout"));
    }
}
