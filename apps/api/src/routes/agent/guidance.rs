use super::*;

const SUBMIT_GUIDANCE: &str = "Pricing: 1x workshop scout (pi-light) read-only/watch; ~3x codex-light ⇄ agy-light bounded deterministic edits; ~8x omit --template / agy-standard (gemini-helium-high) cross-module; ~25x codex-standard (gpt-6.3-astra) heavy engineering. Split tip: run 1x scout -> focused Material -> --from-material into a clean short-context 3x~8x leaf for higher first-pass rate and ~70% quota savings.";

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

fn fatigue_limit(harness: HarnessKind) -> u64 {
    match harness {
        HarnessKind::Antigravity => 180_000,
        HarnessKind::Codex => 130_000,
        HarnessKind::Pi => 80_000,
    }
}

pub(crate) fn context_fatigue(harness: HarnessKind, usage: &TokenUsage) -> Option<String> {
    if usage.context_used == 0 {
        return None;
    }
    let ratio = if usage.context_limit > 0 {
        usage.context_used as f64 / usage.context_limit as f64
    } else {
        0.0
    };
    if ratio < 0.55 && usage.context_used < fatigue_limit(harness) {
        return None;
    }
    let metric = if usage.context_limit > 0 {
        format!(
            "{}/{} ({:.0}%)",
            usage.context_used,
            usage.context_limit,
            ratio * 100.0
        )
    } else {
        format!("{} tokens", usage.context_used)
    };
    Some(format!(
        "Context is getting heavy ({metric}). Solidify stage findings into a Material, submit cleanly, retire this seat, and hand off to a fresh clean 3x~8x leaf via --from-material."
    ))
}

pub(crate) fn submit_meta(db: &Store, lease: &Lease) -> Api<(&'static str, Option<String>)> {
    let Some(worker) = db.get_agent(lease.agent_id)?.filter(is_ordinary_leaf) else {
        return Ok((submit_guidance(), None));
    };
    let turn = match db.open_turn(lease.id)? {
        Some(turn) => Some(turn),
        None => db.latest_turn(lease.id)?,
    };
    let hint = turn.and_then(|item| context_fatigue(worker.harness, &item.usage));
    Ok((submit_guidance(), hint))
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

fn evaluate_steer(db: &Store, agent: Option<Agent>, turn: &mut Turn) -> Option<(Agent, String)> {
    if !matches!(turn.state, TurnState::Started | TurnState::Streaming) {
        return None;
    }
    let agent = agent?;
    if !is_ordinary_leaf(&agent) {
        if has_steer(turn, "guard:step_budget") || turn.effective_tool_count() < 6 {
            return None;
        }
        let reminder = step_reminder(db, &agent);
        push_steer(turn, "Step Guard", "guard:step_budget", reminder.clone());
        return Some((agent, reminder));
    }
    if has_steer(turn, "guard:context_fatigue") {
        return None;
    }
    let reminder = context_fatigue(agent.harness, &turn.usage)?;
    push_steer(
        turn,
        "Context Guard",
        "guard:context_fatigue",
        reminder.clone(),
    );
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
    fn context_fatigue_uses_normalized_context_only() {
        let huge_cumulative = TokenUsage {
            input: 2_500_000,
            output: 90_000,
            cached: 1_200_000,
            total: 2_590_000,
            context_used: 40_000,
            context_limit: 200_000,
        };
        assert!(context_fatigue(HarnessKind::Codex, &huge_cumulative).is_none());

        let zero_context = TokenUsage {
            input: 999_999,
            context_used: 0,
            context_limit: 200_000,
            ..Default::default()
        };
        assert!(context_fatigue(HarnessKind::Pi, &zero_context).is_none());

        let ratio_hit = TokenUsage {
            context_used: 55_000,
            context_limit: 100_000,
            ..Default::default()
        };
        assert!(context_fatigue(HarnessKind::Antigravity, &ratio_hit).is_some());

        for (harness, below, at) in [
            (HarnessKind::Antigravity, 179_999, 180_000),
            (HarnessKind::Codex, 129_999, 130_000),
            (HarnessKind::Pi, 79_999, 80_000),
        ] {
            let low = TokenUsage {
                context_used: below,
                ..Default::default()
            };
            let high = TokenUsage {
                context_used: at,
                ..Default::default()
            };
            assert!(context_fatigue(harness, &low).is_none());
            assert!(context_fatigue(harness, &high).is_some());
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
    fn context_fatigue_steer_fires_once_for_leaf_only() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let (_, _, leaf) = seed_turn(&app, vec![SYSTEM_WORKER.into()], HarnessKind::Codex);
        let (_, _, leader) = seed_turn(&app, vec![SYSTEM_LEADER.into()], HarnessKind::Codex);
        let (_, _, deputy) = seed_turn(
            &app,
            vec![SYSTEM_WORKER.into(), "secretary:deputy".into()],
            HarnessKind::Codex,
        );
        let db = app.db.blocking_lock();
        let heavy = TokenUsage {
            input: 500_000,
            context_used: 140_000,
            context_limit: 200_000,
            ..Default::default()
        };
        for lid in [leaf, leader, deputy] {
            let mut turn = db.open_turn(lid).unwrap().unwrap();
            turn.usage = heavy.clone();
            db.update_turn(&turn).unwrap();
        }
        let (_, first) = record_tool(&db, leaf, "read_file", "a.rs").unwrap();
        assert!(first.unwrap().1.contains("--from-material"));
        let (_, second) = record_tool(&db, leaf, "read_file", "b.rs").unwrap();
        assert!(second.is_none());
        assert_eq!(
            db.open_turn(leaf)
                .unwrap()
                .unwrap()
                .steers
                .iter()
                .filter(|s| s.source_ref.as_deref() == Some("guard:context_fatigue"))
                .count(),
            1
        );
        for lid in [leader, deputy] {
            let (_, steer) = record_tool(&db, lid, "read_file", "x.rs").unwrap();
            assert!(steer.is_none());
            assert!(db.open_turn(lid).unwrap().unwrap().steers.is_empty());
        }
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
