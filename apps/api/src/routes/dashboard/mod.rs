use super::*;
use std::collections::HashMap;

pub(crate) mod alert;
mod probe;
pub(crate) mod quota;
pub(crate) mod telemetry;
pub(crate) mod timer;

#[derive(Deserialize)]
pub struct Filter {
    group_id: Option<GroupId>,
    window: Option<String>,
}

pub async fn quota(State(app): State<App>, _mode: Mode) -> Api {
    quota::show(app).await
}

pub async fn refresh(State(app): State<App>, _mode: Mode) -> Api {
    quota::refresh(app).await
}

pub async fn harnesses(State(app): State<App>, _mode: Mode) -> Api {
    let (counts, providers) = {
        let db = app.db.lock().await;
        let mut map: HashMap<HarnessKind, usize> = HashMap::new();
        let mut active_by_provider: HashMap<ProviderId, usize> = HashMap::new();
        for agent in db.all_agents()? {
            if agent.active_lease.is_none() {
                continue;
            }
            *map.entry(agent.harness).or_default() += 1;
            let Some(provider) = agent.provider_id else {
                continue;
            };
            *active_by_provider.entry(provider).or_default() += 1;
        }
        let providers = db
            .list_providers()?
            .into_iter()
            .map(|provider| {
                let active = active_by_provider.get(&provider.id).copied().unwrap_or(0);
                provider_summary(provider, active)
            })
            .collect::<Vec<_>>();
        (map, providers)
    };
    let list = app.bridge.probe_harnesses(counts).await;
    Ok(Json(json!({"harnesses": list, "providers": providers})))
}

fn provider_summary(provider: Provider, active_agents: usize) -> Value {
    json!({
        "id": provider.id,
        "name": provider.name,
        "harness": provider.harness,
        "active_agents": active_agents,
    })
}

pub async fn dashboard(State(app): State<App>, mode: Mode, Query(q): Query<Filter>) -> Api {
    let window = parse_window(q.window.as_deref())?;
    let db = app.db.lock().await;
    let group_id = if let Some(id) = q.group_id {
        mode.read_scope(&db, id)?;
        Some(id)
    } else if let Some(lease) = mode.lease(&db)? {
        mode.secretary_member(&db)
            .map_or(Some(lease.group_id), |_| None)
    } else {
        None
    };
    let data = db.dashboard_in_window(group_id, window)?;
    Ok(Json(json!({"dashboard": data})))
}

pub async fn telemetry(State(app): State<App>, mode: Mode, Query(q): Query<Filter>) -> Api {
    let window = parse_window(q.window.as_deref())?;
    let db = app.db.lock().await;
    if !matches!(mode, Mode::Operator) && mode.secretary_member(&db).is_err() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    let group_id = if let Some(id) = q.group_id {
        mode.read_scope(&db, id)?;
        Some(id)
    } else {
        None
    };
    let data = db.dashboard_in_window(group_id, window)?;
    let generated_at = Clock::now_utc()
        .to_offset(time::UtcOffset::UTC)
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    let breakdown = data.usage.breakdown.clone();
    Ok(Json(json!({
        "window": data.window,
        "generated_at": generated_at,
        "usage": data.usage,
        "breakdown": breakdown,
    })))
}

fn parse_window(raw: Option<&str>) -> Api<DashboardWindow> {
    match raw {
        None => Ok(DashboardWindow::All),
        Some(val) => DashboardWindow::parse(val).ok_or_else(|| StatusCode::BAD_REQUEST.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;

    fn seed_seat(
        db: &mut Store,
        group_id: GroupId,
        name: &str,
        tags: Vec<&str>,
        model: &str,
        now: Clock,
    ) -> (Agent, String) {
        let agent = Agent {
            id: AgentId::new(),
            group_id,
            template_id: None,
            provider_id: None,
            name: name.into(),
            tags: tags.into_iter().map(Into::into).collect(),
            harness: HarnessKind::Antigravity,
            tier: Tier::Heavy,
            model: model.into(),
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
        db.create_agent(&agent).unwrap();
        let lid = LeaseId::new();
        let token = format!("{lid}.secret");
        db.issue_lease(Lease {
            id: lid,
            agent_id: agent.id,
            group_id,
            generation: 1,
            harness: agent.harness,
            model: model.into(),
            token_hash: auth::hash(&token),
            thread_ref: None,
            charter_rev: 0,
            bylaws_rev: 0,
            active: true,
            started_at: now,
            ended_at: None,
        })
        .unwrap();
        let mut updated = agent;
        updated.active_lease = Some(lid);
        db.update_agent(&updated).unwrap();
        (updated, token)
    }

    fn seed_group(db: &Store, title: &str, now: Clock) -> Group {
        let group = Group {
            id: GroupId::new(),
            parent_group_id: None,
            title: title.into(),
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
        };
        db.create_group(&group).unwrap();
        group
    }

    async fn get_json(app: App, uri: &str, token: Option<&str>) -> (StatusCode, Value) {
        let mut req = Request::builder().uri(uri).header("host", "127.0.0.1:1");
        if let Some(tok) = token {
            req = req.header("authorization", format!("Bearer {tok}"));
        }
        let resp = routes::router(app)
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, body)
    }

    async fn seed_tokens(app: &App) -> (String, String) {
        let now = Clock::now_utc();
        let mut db = app.db.lock().await;
        let sec = seed_group(&db, "Secretary", now);
        let team = seed_group(&db, "Team", now);
        db.save_secretary_config(&SecretaryConfig {
            group_id: Some(sec.id),
            alert_on_decide: true,
        })
        .unwrap();
        let (root, sec_token) = seed_seat(
            &mut db,
            sec.id,
            "Root",
            vec![SYSTEM_LEADER],
            "gemini-4-neon-high",
            now,
        );
        let (_, leaf_token) = seed_seat(
            &mut db,
            team.id,
            "Leaf",
            vec![SYSTEM_WORKER],
            "gemini-helium-medium",
            now,
        );
        let usage = TokenUsage {
            input: 1000,
            cached: 700,
            output: 50,
            total: 1050,
            ..Default::default()
        };
        db.create_turn(&Turn {
            id: TurnId::new(),
            group_id: sec.id,
            agent_id: root.id,
            lease_id: root.active_lease.unwrap(),
            template_id: None,
            harness: root.harness,
            model: root.model.clone(),
            state: TurnState::Completed,
            origin: TurnOrigin::Human,
            source_label: Some("Operator".into()),
            source_ref: None,
            trigger_task_id: None,
            prompt: String::new(),
            steers: Vec::new(),
            output: String::new(),
            tools: Vec::new(),
            tool_outputs: Vec::new(),
            tool_count: 1,
            stdout_bytes: 0,
            usage,
            started_at: now - time::Duration::minutes(2),
            ended_at: Some(now),
            ops_summary: Some(TurnOpsSummary::default()),
            error: None,
        })
        .unwrap();
        (sec_token, leaf_token)
    }

    #[tokio::test]
    async fn dashboard_and_telemetry_routes_expose_breakdown_and_auth() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::bridge::log::tests::test_app(dir.path());
        let (sec_token, leaf_token) = seed_tokens(&app).await;

        let (st, dash) = get_json(app.clone(), "/api/v1/dashboard?window=24h", None).await;
        assert_eq!(st, StatusCode::OK);
        let usage = &dash["dashboard"]["usage"];
        assert_eq!(usage["breakdown"]["by_role"].as_array().unwrap().len(), 4);
        assert_eq!(usage["by_model"][0]["billable_tokens"], 350);
        assert_eq!(usage["by_model"][0]["weighted_quota_units"], 8750);
        assert_eq!(usage["by_model"][0]["effective_weight"], 25.0);
        assert_eq!(usage["exact_quota_units"], 8750);
        assert_eq!(usage["by_model"][0]["cache_hit_pct"], 70.0);
        assert_eq!(usage["by_model"][0]["coord_turns"], 1);
        assert_eq!(usage["by_model"][0]["one_tool_turns"], 1);
        assert!(dash["dashboard"]["command"]["alerts"].is_object());
        assert!(dash["dashboard"]["command"]["initiatives"].is_object());

        let (st, tel) = get_json(app.clone(), "/api/v1/dashboard/telemetry?window=24h", None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(tel["window"], "24h");
        assert!(tel["generated_at"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(
            tel["breakdown"]["coordination_by_origin"][0]["origin"],
            "operator"
        );
        assert_eq!(tel["usage"]["breakdown"], tel["breakdown"]);

        let (st, _) = get_json(
            app.clone(),
            "/api/v1/dashboard/telemetry?window=bogus",
            None,
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST);

        let (st, _) = get_json(
            app.clone(),
            "/api/v1/dashboard/telemetry?window=24h",
            Some(&sec_token),
        )
        .await;
        assert_eq!(st, StatusCode::OK);

        let (st, _) = get_json(
            app.clone(),
            "/api/v1/dashboard/telemetry?window=24h",
            Some(&leaf_token),
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN);

        let (st, ui) = get_json(app, "/api/v1/telemetry", None).await;
        assert_eq!(st, StatusCode::OK);
        assert!(ui.get("events").is_some());
    }

    #[test]
    fn lathe_provider_summary_preserves_kind_and_active_count() {
        let provider = Provider {
            id: ProviderId::new(),
            name: "Local Lathe".into(),
            harness: HarnessKind::Pi,
            base_url: "https://example.test".into(),
            wire_api: WireApi::Chat,
            has_api_key: false,
            api_key_hint: String::new(),
            created_at: Clock::now_utc(),
            updated_at: Clock::now_utc(),
        };
        let summary = provider_summary(provider, 3);
        assert_eq!(summary["harness"], "pi");
        assert_eq!(summary["active_agents"], 3);
    }
}
