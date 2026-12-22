use super::*;
pub(crate) use guidance::record_tool;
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
            "agy-neon-standard is reserved for Group Leaders and Secretary Deputies; use --template agy-standard or --template codex-standard for leaf workers",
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
    _group: &Group,
    input: &Spawn,
    quota: &QuotaSnapshot,
) -> Option<String> {
    if input.template_id.is_some() || input.model.is_some() || input.harness.is_some() {
        return None;
    }
    let preferred = if input.tier == Some(Tier::Micro) {
        ["pi-light", "pi-light", "pi-light"]
    } else if matches!(
        input.task_kind,
        Some(TaskKind::Investigate | TaskKind::Verify)
    ) {
        ["pi-light", "agy-light", "codex-light"]
    } else if input.tier == Some(Tier::Light) {
        guidance::light_pool(quota)
    } else {
        let remaining = |id: &str| guidance::quota_remaining(quota, id);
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

pub(crate) fn spawn_contract(quota: &QuotaSnapshot) -> String {
    let weekly = |id: &str| {
        quota_weekly(quota, id)
            .map(|value| format!("{value:.0}"))
            .unwrap_or_else(|| "?".into())
    };
    format!(
        "micro: pi-light (1x, single-hop grep/watch) | light: codex-light (gpt-6.2-sol, ~3x) ⇄ agy-light (gemini-helium-medium, ~3x) [bounded edits/verify/reasoning investigate; live 7d remaining: Codex {}% vs AGY {}%] | standard: agy-standard (gemini-helium-high, ~8x, multi-module) | heavy: codex-standard (gpt-6.3-astra, ~25x, heavy surgery — requires --tier-reason)",
        weekly("codex"),
        weekly("antigravity")
    )
}

fn quota_weekly(quota: &QuotaSnapshot, id: &str) -> Option<f64> {
    let provider = quota.providers.iter().find(|provider| provider.id == id)?;
    let values = provider
        .buckets
        .iter()
        .filter(|bucket| {
            bucket.window.eq_ignore_ascii_case("7d") || bucket.window.eq_ignore_ascii_case("weekly")
        })
        .map(|bucket| bucket.remaining_pct);
    values.reduce(f64::min)
}

pub(crate) fn validate_spawn_contract(db: &Store, input: &Spawn, quota: &QuotaSnapshot) -> Api<()> {
    let exempt = input
        .tags
        .iter()
        .any(|tag| tag == SYSTEM_LEADER || tag.starts_with("secretary:") || tag == "scout");
    if exempt {
        return Ok(());
    }
    let contract = spawn_contract(quota);
    let has_template = input.template_id.is_some()
        || input
            .template
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
        || input
            .model
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty());
    if !has_template {
        return Err(bad_request(&format!(
            "ordinary leaf spawns require explicit --template or --model and --task-kind. Selection contract: {contract}"
        )));
    }
    if input.task_kind.is_none() {
        return Err(bad_request(&format!(
            "ordinary leaf spawns require explicit --task-kind. Selection contract: {contract}"
        )));
    }
    let reason_ok = input
        .tier_reason
        .as_deref()
        .is_some_and(|value| value.trim().chars().count() >= 12);
    let codex_standard = input.template.as_deref() == Some("codex-standard")
        || input.model.as_deref() == Some("gpt-6.3-astra");
    if codex_standard && !reason_ok {
        return Err(bad_request(
            "codex-standard requires --tier-reason with at least 12 trimmed characters explaining why 3x sol / 8x helium cannot handle it",
        ));
    }
    let resolved_tier = input
        .template
        .as_deref()
        .and_then(|name| db.find_template(name).ok().flatten())
        .map(|template| template.tier);
    let micro = input.template.as_deref() == Some("pi-light")
        || input.model.as_deref() == Some("deepseek-flash")
        || input.tier == Some(Tier::Micro)
        || resolved_tier == Some(Tier::Micro);
    let light = input.tier == Some(Tier::Light)
        || matches!(input.template.as_deref(), Some("codex-light" | "agy-light"))
        || matches!(
            input.model.as_deref(),
            Some("gpt-6.2-sol" | "gemini-helium-medium")
        )
        || resolved_tier == Some(Tier::Light);
    if micro
        && matches!(
            input.task_kind,
            Some(TaskKind::Implement | TaskKind::Repair | TaskKind::Verify)
        )
        && !reason_ok
    {
        return Err(bad_request(
            "micro pi-light is limited to single-hop grep/watch and status polling. Use ~3x codex-light (gpt-6.2-sol) or agy-light (gemini-helium-medium), or provide --tier-reason with at least 12 trimmed characters explaining the pure single-command poll",
        ));
    }
    if input.task_kind == Some(TaskKind::Investigate) && !micro && !light && !reason_ok {
        return Err(bad_request(
            "standard or heavy investigate requires --tier-reason with at least 12 trimmed characters. Prefer workshop scout (1x pi-light) or a light worker",
        ));
    }
    Ok(())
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

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::bridge::log::tests::test_app;

    fn seed_tpl(db: &Store, name: &str, harness: HarnessKind, tier: Tier, model: &str) {
        if db.find_template(name).unwrap().is_some() {
            return;
        }
        db.create_template(&Template {
            id: TemplateId::new(),
            name: name.into(),
            description: name.into(),
            provider_id: None,
            harness,
            tier,
            model: model.into(),
            effort: Effort::Medium,
            context: String::new(),
            builtin: false,
            created_at: Clock::now_utc(),
            updated_at: Clock::now_utc(),
        })
        .unwrap();
    }

    pub(in crate::routes::agent) fn test_group(labels: Vec<&str>) -> Group {
        let now = Clock::now_utc();
        Group {
            id: GroupId::new(),
            parent_group_id: None,
            title: "Route".into(),
            goal: None,
            scope: None,
            bylaws_rev: 0,
            labels: labels.into_iter().map(str::to_string).collect(),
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
        }
    }

    fn provider(id: &str, bucket_id: &str, window: &str, pct: f64) -> QuotaProvider {
        QuotaProvider {
            id: id.into(),
            label: id.into(),
            status: "ok".into(),
            buckets: vec![QuotaBucket {
                id: bucket_id.into(),
                label: window.into(),
                window: window.into(),
                remaining_pct: pct,
                used_pct: 100.0 - pct,
                reset_at: None,
                detail: None,
            }],
            ..Default::default()
        }
    }

    fn quota(codex_7d: f64, agy_7d: f64) -> QuotaSnapshot {
        QuotaSnapshot {
            providers: vec![
                provider("codex", "c-7d", "7d", codex_7d),
                provider("antigravity", "gemini-weekly", "weekly", agy_7d),
            ],
            refreshed_at: None,
            refreshing: false,
        }
    }

    fn spawn_input(tier: Option<Tier>, kind: Option<TaskKind>) -> Spawn {
        Spawn {
            template_id: None,
            template: None,
            provider_id: None,
            provider: None,
            name: "w".into(),
            tags: Vec::new(),
            harness: None,
            tier,
            model: None,
            effort: None,
            context: None,
            cwd: None,
            repo_root: None,
            base_branch: None,
            worktree: false,
            branch: None,
            worktree_item: None,
            worktree_target: None,
            item_id: None,
            checkout_id: None,
            task_kind: kind,
            tier_reason: None,
        }
    }

    #[test]
    fn dual_pool_light_routing_balances_and_never_downgrades_standard() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let db = app.db.blocking_lock();
        seed_tpl(
            &db,
            "codex-light",
            HarnessKind::Codex,
            Tier::Light,
            "gpt-6.2-sol",
        );
        seed_tpl(
            &db,
            "agy-light",
            HarnessKind::Antigravity,
            Tier::Light,
            "gemini-helium-medium",
        );
        seed_tpl(
            &db,
            "codex-standard",
            HarnessKind::Codex,
            Tier::Standard,
            "gpt-6.3-astra",
        );
        seed_tpl(
            &db,
            "agy-standard",
            HarnessKind::Antigravity,
            Tier::Standard,
            "gemini-helium-high",
        );
        let plain = test_group(vec![]);
        let canary = test_group(vec!["routing:light-canary"]);
        let core = test_group(vec!["routing:light-canary", "core-business"]);

        let light = spawn_input(Some(Tier::Light), Some(TaskKind::Implement));
        assert_eq!(
            resolve_template(&db, &plain, &light, &quota(50.0, 50.0)).as_deref(),
            Some("codex-light")
        );
        assert_eq!(
            resolve_template(&db, &plain, &light, &quota(60.0, 40.0)).as_deref(),
            Some("codex-light")
        );
        assert_eq!(
            resolve_template(&db, &plain, &light, &quota(30.0, 70.0)).as_deref(),
            Some("agy-light")
        );

        let impl_auto = spawn_input(None, Some(TaskKind::Implement));
        assert_eq!(
            resolve_template(&db, &canary, &impl_auto, &quota(30.0, 70.0)).as_deref(),
            Some("agy-standard")
        );
        assert_eq!(
            resolve_template(&db, &canary, &impl_auto, &quota(70.0, 30.0)).as_deref(),
            Some("codex-standard")
        );
        assert_eq!(
            resolve_template(&db, &core, &impl_auto, &quota(70.0, 30.0)).as_deref(),
            Some("codex-standard")
        );
        let explicit_std = spawn_input(Some(Tier::Standard), Some(TaskKind::Implement));
        assert_eq!(
            resolve_template(&db, &canary, &explicit_std, &quota(70.0, 30.0)).as_deref(),
            Some("codex-standard")
        );

        let mut with_harness = spawn_input(Some(Tier::Light), Some(TaskKind::Implement));
        with_harness.harness = Some(HarnessKind::Codex);
        assert!(resolve_template(&db, &plain, &with_harness, &quota(70.0, 30.0)).is_none());
    }
}
