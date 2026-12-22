use super::*;

const SUBMIT_GUIDANCE: &str = "Pricing: 1x micro pi-light for single-hop grep/watch; ~3x codex-light ⇄ agy-light bounded edits and reasoning investigate; ~8x agy-standard cross-module; ~25x codex-standard heavy engineering. Spawn leaves with explicit --template and --task-kind. Add --tier-reason for heavy tiers or micro implement, repair, or verify. Split tip: run 1x scout -> focused Material -> --from-material into a clean short-context 3x~8x leaf for ~70% quota savings.";

pub(crate) fn submit_guidance() -> &'static str {
    SUBMIT_GUIDANCE
}

pub(crate) fn quota_remaining(quota: &QuotaSnapshot, id: &str) -> f64 {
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

pub(crate) fn weekly_remaining(quota: &QuotaSnapshot, id: &str) -> f64 {
    let Some(provider) = quota.providers.iter().find(|provider| provider.id == id) else {
        return 0.0;
    };
    let weekly: Vec<f64> = provider
        .buckets
        .iter()
        .filter(|bucket| {
            bucket.window.eq_ignore_ascii_case("7d") || bucket.window.eq_ignore_ascii_case("weekly")
        })
        .map(|bucket| bucket.remaining_pct)
        .collect();
    if !weekly.is_empty() {
        return weekly.into_iter().fold(100.0, f64::min);
    }
    if provider.buckets.is_empty() {
        return 0.0;
    }
    provider
        .buckets
        .iter()
        .map(|bucket| bucket.remaining_pct)
        .fold(100.0, f64::min)
}

pub(crate) fn light_pool(quota: &QuotaSnapshot) -> [&'static str; 3] {
    if weekly_remaining(quota, "codex") >= weekly_remaining(quota, "antigravity") {
        ["codex-light", "agy-light", "codex-light"]
    } else {
        ["agy-light", "codex-light", "agy-light"]
    }
}

pub(crate) fn is_ordinary_leaf(agent: &Agent) -> bool {
    !agent.is_leader() && !agent.tags.iter().any(|tag| tag.starts_with("secretary:"))
}

fn step_reminder(db: &Store, agent: &Agent, step: u64) -> String {
    let lead = if step == 6 {
        "Reminder"
    } else {
        "Strong reminder"
    };
    let secretary_group = db.get_secretary_config().ok().and_then(|c| c.group_id);
    let in_secretary = secretary_group == Some(agent.group_id)
        || agent.tags.iter().any(|t| t.starts_with("secretary:"));
    if in_secretary {
        format!(
            "{lead}: step {step} reached. Hand off via workshop scout or workshop secretary dispatch with explicit --template and --task-kind."
        )
    } else {
        format!(
            "{lead}: step {step} reached. Hand off via workshop scout or workshop agent spawn --template <codex-light|agy-light|agy-standard> --task-kind <kind>, then assign the task."
        )
    }
}

fn push_steer(turn: &mut Turn, label: &str, source_ref: &str, text: String) {
    turn.steers.push(TurnSteer {
        id: TurnId::new().to_string(),
        origin: TurnOrigin::System,
        source_label: Some(label.into()),
        source_ref: Some(source_ref.into()),
        text,
        sent_at: Clock::now_utc(),
        output_offset: Some(turn.output.encode_utf16().count()),
        tool_index: turn.tools.len(),
    });
}

fn has_steer(turn: &Turn, source_ref: &str) -> bool {
    turn.steers
        .iter()
        .any(|item| item.source_ref.as_deref() == Some(source_ref))
}

#[cfg(test)]
fn is_guard_steer(steer: &TurnSteer) -> bool {
    steer
        .source_ref
        .as_deref()
        .unwrap_or("")
        .starts_with("guard:step_budget")
}

fn evaluate_steer(db: &Store, agent: Option<Agent>, turn: &mut Turn) -> Option<(Agent, String)> {
    if !matches!(turn.state, TurnState::Started | TurnState::Streaming) {
        return None;
    }
    let agent = agent?;
    let step = turn.effective_tool_count();
    if is_ordinary_leaf(&agent) || (step < 6) || (step > 6 && (step < 10 || (step - 10) % 4 != 0)) {
        return None;
    }
    let source_ref = if step == 6 {
        "guard:step_budget".into()
    } else {
        format!("guard:step_budget:{step}")
    };
    if has_steer(turn, &source_ref) {
        return None;
    }
    let reminder = step_reminder(db, &agent, step);
    push_steer(turn, "Step Guard", &source_ref, reminder.clone());
    Some((agent, reminder))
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
    let steer = evaluate_steer(db, agent, &mut turn);
    db.update_turn(&turn)?;
    Ok((true, steer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::log::tests::test_app;

    fn bucket(id: &str, window: &str, remaining_pct: f64) -> QuotaBucket {
        QuotaBucket {
            id: id.into(),
            label: id.into(),
            window: window.into(),
            remaining_pct,
            used_pct: 100.0 - remaining_pct,
            reset_at: None,
            detail: None,
        }
    }

    fn provider(id: &str, buckets: Vec<QuotaBucket>) -> QuotaProvider {
        QuotaProvider {
            id: id.into(),
            label: id.into(),
            status: "ok".into(),
            buckets,
            ..Default::default()
        }
    }

    fn snapshot(codex: Vec<QuotaBucket>, agy: Vec<QuotaBucket>) -> QuotaSnapshot {
        QuotaSnapshot {
            providers: vec![provider("codex", codex), provider("antigravity", agy)],
            ..Default::default()
        }
    }

    fn seed_turn(
        app: &App,
        tags: Vec<String>,
        harness: HarnessKind,
    ) -> (GroupId, AgentId, LeaseId) {
        let now = Clock::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap();
        let mut db = app.db.blocking_lock();
        let group = super::super::routing::tests::test_group(vec![]);
        let gid = group.id;
        db.create_group(&group).unwrap();
        let aid = AgentId::new();
        let lid = LeaseId::new();
        let agent = serde_json::from_value(json!({
            "id": aid, "group_id": gid, "name": "Seat", "tags": tags, "harness": harness,
            "tier": "standard", "model": "gpt-5.4", "effort": "medium", "turn_state": "streaming",
            "created_at": now
        }))
        .unwrap();
        db.create_agent(&agent).unwrap();
        let lease = serde_json::from_value(json!({
            "id": lid, "agent_id": aid, "group_id": gid, "generation": 0, "harness": harness,
            "model": "gpt-5.4", "token_hash": lid.to_string(), "charter_rev": 1, "bylaws_rev": 0,
            "active": true, "started_at": now, "ended_at": null
        }))
        .unwrap();
        db.issue_lease(lease).unwrap();
        let turn = serde_json::from_value(json!({
            "id": TurnId::new(), "group_id": gid, "agent_id": aid, "lease_id": lid,
            "harness": harness, "model": "gpt-5.4", "state": "streaming", "origin": "human",
            "prompt": "work", "steers": [], "output": "", "tools": [], "tool_count": 0,
            "usage": TokenUsage::default(), "started_at": now, "ended_at": null
        }))
        .unwrap();
        db.create_turn(&turn).unwrap();
        (gid, aid, lid)
    }

    #[test]
    fn weekly_remaining_and_light_pool_balance() {
        let codex_wins = snapshot(
            vec![bucket("c-5h", "5h", 10.0), bucket("c-7d", "7d", 60.0)],
            vec![
                bucket("gemini-5h", "5h", 95.0),
                bucket("gemini-weekly", "weekly", 45.0),
            ],
        );
        assert_eq!(weekly_remaining(&codex_wins, "codex"), 60.0);
        assert_eq!(weekly_remaining(&codex_wins, "antigravity"), 45.0);
        assert_eq!(light_pool(&codex_wins)[0], "codex-light");

        let tie = snapshot(
            vec![bucket("c-7d", "7d", 50.0)],
            vec![bucket("gemini-weekly", "weekly", 50.0)],
        );
        assert_eq!(light_pool(&tie)[0], "codex-light");

        let agy_wins = snapshot(
            vec![bucket("c-7d", "7d", 30.0)],
            vec![bucket("gemini-weekly", "weekly", 70.0)],
        );
        assert_eq!(light_pool(&agy_wins)[0], "agy-light");
    }

    #[test]
    fn submit_guidance_keeps_pricing_without_fatigue_language() {
        let guide = submit_guidance();
        for needle in [
            "1x",
            "~3x",
            "~8x",
            "~25x",
            "codex-light",
            "agy-light",
            "--from-material",
        ] {
            assert!(guide.contains(needle), "missing {needle}");
        }
        let lower = guide.to_ascii_lowercase();
        for forbidden in ["context is getting heavy", "55%", "retire", "fatigue"] {
            assert!(!lower.contains(forbidden), "unexpected {forbidden}");
        }
    }

    #[test]
    fn high_context_never_triggers_fatigue_steer_for_any_seat() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let (_, _, leaf) = seed_turn(&app, vec![SYSTEM_WORKER.into()], HarnessKind::Codex);
        let (_, _, resident) = seed_turn(
            &app,
            vec![SYSTEM_WORKER.into(), "scout".into(), "read-only".into()],
            HarnessKind::Pi,
        );
        let (_, _, leader) = seed_turn(&app, vec![SYSTEM_LEADER.into()], HarnessKind::Codex);
        let (_, _, deputy) = seed_turn(
            &app,
            vec![SYSTEM_WORKER.into(), "secretary:deputy".into()],
            HarnessKind::Antigravity,
        );
        let db = app.db.blocking_lock();
        let heavy = TokenUsage {
            input: 900_000,
            context_used: 190_000,
            context_limit: 200_000,
            ..Default::default()
        };
        for lid in [leaf, resident, leader, deputy] {
            let mut turn = db.open_turn(lid).unwrap().unwrap();
            turn.usage = heavy.clone();
            db.update_turn(&turn).unwrap();
        }
        let call = |lid, name: &str| record_tool(&db, lid, "read_file", name).unwrap().1;
        for lid in [leaf, resident] {
            for step in 1..=8 {
                assert!(call(lid, &format!("f{step}.rs")).is_none());
            }
            assert!(db.open_turn(lid).unwrap().unwrap().steers.is_empty());
        }
        for lid in [leader, deputy] {
            for step in 1..=5 {
                assert!(call(lid, &format!("n{step}.rs")).is_none());
            }
            assert!(call(lid, "n6.rs").is_some());
            let steers = db.open_turn(lid).unwrap().unwrap().steers;
            assert_eq!(steers.len(), 1);
            assert_eq!(steers[0].source_ref.as_deref(), Some("guard:step_budget"));
        }
    }

    #[test]
    fn record_tool_tracks_over_64_and_steers_non_leaf_once_at_step_6() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let (_, _, deputy_lease) = seed_turn(
            &app,
            vec![SYSTEM_WORKER.into(), "secretary:deputy".into()],
            HarnessKind::Codex,
        );
        let (_, _, leaf_lease) = seed_turn(&app, vec![SYSTEM_WORKER.into()], HarnessKind::Codex);
        let db = app.db.blocking_lock();

        let mut steer_hits = 0;
        for step in 1..=70 {
            let (recorded, steer) =
                record_tool(&db, deputy_lease, "read_file", &format!("f{step}.rs")).unwrap();
            assert!(recorded);
            if step < 6 {
                assert!(steer.is_none());
            } else if step == 6 || (step >= 10 && (step - 10) % 4 == 0) {
                let (_, msg) = steer.unwrap();
                assert!(msg.contains("workshop secretary dispatch"));
                assert!(msg.contains("workshop scout"));
                steer_hits += 1;
            } else {
                assert!(steer.is_none());
            }
        }
        assert_eq!(steer_hits, 17);
        let deputy_turn = db.open_turn(deputy_lease).unwrap().unwrap();
        assert_eq!(deputy_turn.tools.len(), 64);
        assert_eq!(deputy_turn.tool_count, 70);
        assert_eq!(deputy_turn.effective_tool_count(), 70);
        let guard_count = deputy_turn
            .steers
            .iter()
            .filter(|steer| is_guard_steer(steer))
            .count();
        assert_eq!(guard_count, 17);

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
        let (_, _, regular_leader) =
            seed_turn(&app, vec![SYSTEM_LEADER.into()], HarnessKind::Codex);
        let (sec_gid, _, sec_leader) =
            seed_turn(&app, vec![SYSTEM_LEADER.into()], HarnessKind::Codex);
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
