use super::*;
use crate::bridge::log::tests::test_app;

fn seed_tpl(db: &Store, name: &str, harness: HarnessKind, tier: Tier, model: &str, effort: Effort) {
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
        effort,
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

fn tpl_spawn(template: &str, kind: TaskKind) -> Spawn {
    let mut input = spawn_input(None, Some(kind));
    input.template = Some(template.into());
    input
}

#[test]
fn dual_pool_light_and_standard_balance_by_live_quota() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let db = app.db.blocking_lock();
    seed_tpl(
        &db,
        "codex-light",
        HarnessKind::Codex,
        Tier::Light,
        "gpt-6.2-sol",
        Effort::Medium,
    );
    seed_tpl(
        &db,
        "agy-light",
        HarnessKind::Antigravity,
        Tier::Light,
        "gemini-helium-medium",
        Effort::Medium,
    );
    seed_tpl(
        &db,
        "codex-sol-standard",
        HarnessKind::Codex,
        Tier::Standard,
        "gpt-6.2-sol",
        Effort::High,
    );
    seed_tpl(
        &db,
        "agy-standard",
        HarnessKind::Antigravity,
        Tier::Standard,
        "gemini-helium-high",
        Effort::High,
    );
    seed_tpl(
        &db,
        "codex-standard",
        HarnessKind::Codex,
        Tier::Standard,
        "gpt-6.3-astra",
        Effort::Medium,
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
        Some("codex-sol-standard")
    );
    assert_eq!(
        resolve_template(&db, &core, &impl_auto, &quota(70.0, 30.0)).as_deref(),
        Some("codex-sol-standard")
    );
    let explicit_std = spawn_input(Some(Tier::Standard), Some(TaskKind::Implement));
    assert_eq!(
        resolve_template(&db, &canary, &explicit_std, &quota(70.0, 30.0)).as_deref(),
        Some("codex-sol-standard")
    );

    let mut with_harness = spawn_input(Some(Tier::Light), Some(TaskKind::Implement));
    with_harness.harness = Some(HarnessKind::Codex);
    assert!(resolve_template(&db, &plain, &with_harness, &quota(70.0, 30.0)).is_none());
}

#[test]
fn codex_sol_standard_and_pi_check_spawn_gates() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let db = app.db.blocking_lock();
    let q = quota(60.0, 60.0);

    for kind in [TaskKind::Implement, TaskKind::Repair, TaskKind::Verify] {
        assert!(validate_spawn_contract(&db, &tpl_spawn("codex-sol-standard", kind), &q).is_ok());
    }
    assert!(
        validate_spawn_contract(
            &db,
            &tpl_spawn("codex-sol-standard", TaskKind::Investigate),
            &q
        )
        .is_err()
    );
    assert!(
        validate_spawn_contract(&db, &tpl_spawn("codex-standard", TaskKind::Implement), &q)
            .is_err()
    );
    let mut heavy = tpl_spawn("codex-standard", TaskKind::Implement);
    heavy.tier_reason = Some("heavy backend surgery".into());
    assert!(validate_spawn_contract(&db, &heavy, &q).is_ok());

    assert!(
        validate_spawn_contract(&db, &tpl_spawn("pi-check", TaskKind::Investigate), &q).is_ok()
    );
    assert!(validate_spawn_contract(&db, &tpl_spawn("pi-check", TaskKind::Verify), &q).is_ok());
    let mut pi_wt = tpl_spawn("pi-check", TaskKind::Verify);
    pi_wt.worktree = true;
    assert!(validate_spawn_contract(&db, &pi_wt, &q).is_err());

    for kind in [TaskKind::Implement, TaskKind::Repair] {
        assert!(validate_spawn_contract(&db, &tpl_spawn("pi-check", kind), &q).is_err());
    }
    assert!(validate_spawn_contract(&db, &tpl_spawn("pi-light", TaskKind::Verify), &q).is_err());

    let contract = spawn_contract(&q);
    assert!(contract.contains("codex-sol-standard"));
    assert!(contract.contains("pi-check"));
}
