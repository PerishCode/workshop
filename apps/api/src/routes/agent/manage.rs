use super::*;
use std::path::PathBuf;
fn ensure_active(target: &Agent) -> Api<()> {
    if target.is_retired() {
        return Err(Failure(StatusCode::CONFLICT, "agent is retired".into()));
    }
    Ok(())
}
fn bad_request(msg: &str) -> Failure {
    Failure(StatusCode::BAD_REQUEST, msg.into())
}
fn bad_gateway(msg: &str) -> Failure {
    Failure(StatusCode::BAD_GATEWAY, msg.into())
}
fn clean_reason(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}
fn secretary_scout(mode: &Mode, db: &Store, id: GroupId, target: &Agent) -> bool {
    let owned = deputy::can_manage_leaf(mode, db, id, target);
    let scout = matches!(mode.secretary_member(db), Ok(Some((_, g))) if g.id == id)
        && !target.is_leader()
        && target.tags.iter().any(|tag| tag == "scout")
        && target.tags.iter().any(|tag| tag == "read-only");
    owned || scout
}
fn mark_retired(
    app: &App,
    db: &mut Store,
    id: GroupId,
    aid: AgentId,
    reason: Option<String>,
) -> Api<Agent> {
    let mut updated = agent(db, id, aid)?;
    let now = Clock::now_utc();
    updated.retired_at = Some(now);
    updated.retire_reason = reason.clone();
    db.update_agent(&updated)?;
    let _ = db.expire_timers_for_agent(aid, now);
    app.emit(db, Some(id), EventPayload::AgentChanged(updated.clone()))?;
    crate::bridge::alert::tool::on_agent_retire(aid);
    let body = match reason {
        Some(r) => format!("Session @{} retired ({r})", updated.name),
        None => format!("Session @{} retired", updated.name),
    };
    board::system_post(app, db, id, "session_retired", body, vec![], vec![], vec![])?;
    Ok(updated)
}
pub use super::rename::tags;
#[derive(Deserialize)]
pub struct Rebind {
    template_id: Option<TemplateId>,
    template: Option<String>,
    #[serde(
        default = "template::missing_opt",
        deserialize_with = "template::present_opt"
    )]
    provider_id: Option<Option<ProviderId>>,
    provider: Option<String>,
    #[serde(default)]
    clear_provider: bool,
    harness: Option<HarnessKind>,
    tier: Option<Tier>,
    model: Option<String>,
    effort: Option<Effort>,
    #[serde(default, alias = "primer")]
    context: Option<String>,
    cwd: Option<PathBuf>,
    #[serde(default)]
    resume: bool,
}
fn apply_rebind(db: &Store, a: &mut Agent, tpl: Option<Template>, input: Rebind) -> Api<()> {
    let tpl_provider = tpl.as_ref().and_then(|t| t.provider_id);
    let has_tpl = tpl.is_some();
    if let Some(t) = tpl {
        a.template_id = Some(t.id);
        a.harness = input.harness.unwrap_or(t.harness);
        a.tier = input.tier.unwrap_or(t.tier);
        a.model = input.model.unwrap_or(t.model);
        a.effort = input.effort.unwrap_or(t.effort);
        a.context = input
            .context
            .or_else(|| (!t.context.is_empty()).then_some(t.context));
    } else {
        a.harness = input.harness.unwrap_or(a.harness);
        a.tier = input.tier.unwrap_or(a.tier);
        if let Some(model) = input.model {
            a.model = model;
        }
        a.effort = input.effort.unwrap_or(a.effort);
        if input.context.is_some() {
            a.context = input.context;
        }
    }
    if input.cwd.is_some() {
        a.cwd = input.cwd;
    }
    if input.clear_provider || matches!(input.provider_id, Some(None)) {
        a.provider_id = None;
    } else if let Some(Some(pid)) = input.provider_id {
        a.provider_id = template::provider::resolve(db, Some(pid), None, a.harness)?;
    } else if input.provider.is_some() {
        a.provider_id =
            template::provider::resolve(db, None, input.provider.as_deref(), a.harness)?;
    } else if has_tpl {
        a.provider_id = match tpl_provider {
            Some(pid) => template::provider::resolve(db, Some(pid), None, a.harness)?,
            None => None,
        };
    } else if let Some(pid) = a.provider_id {
        template::provider::resolve(db, Some(pid), None, a.harness)?;
    }
    a.harness.validate_model(&a.model).map_err(bad_request)?;
    Ok(())
}
pub async fn rebind(
    State(app): State<App>,
    mode: Mode,
    Path((id, aid)): Path<(GroupId, AgentId)>,
    Json(input): Json<Rebind>,
) -> Api {
    let resume = input.resume;
    let (mut a, thread_ref) = {
        let db = app.db.lock().await;
        let caller = mode.operator_or_leader_or_parent_or_secretary_l1(&db, id)?;
        crate::routes::group::ensure_active(&db, id)?;
        let target_group = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
        let mut target = agent(&db, id, aid)?;
        ensure_active(&target)?;
        if caller.as_ref().is_some_and(|c| c.group_id == id) && target.is_leader() {
            return Err(StatusCode::FORBIDDEN.into());
        }
        let tpl = find_template(&db, input.template_id, input.template.as_deref())?;
        apply_rebind(&db, &mut target, tpl, input)?;
        routing::enforce_model_policy(&db, &target_group, &target.model, &target.tags)?;
        let thread_ref = if resume {
            Some(routing::resumable_thread(&db, id, aid, target.harness)?)
        } else {
            None
        };
        (target, thread_ref)
    };
    let _operation = app.operation(aid).await?;
    app.bridge.stop_agent(&a).await?;
    a.turn_state = TurnState::Queued;
    let bound = bind_resume(&app, a, thread_ref).await?;
    Ok(Json(json!({
        "agent": bound.agent, "lease": bound.lease, "lease_token": bound.token,
    })))
}
#[derive(Default, Deserialize)]
pub struct Stop {
    #[serde(default)]
    retire: bool,
    reason: Option<String>,
}
pub async fn stop(
    State(app): State<App>,
    mode: Mode,
    Path((id, aid)): Path<(GroupId, AgentId)>,
    input: Option<Json<Stop>>,
) -> Api {
    let opts = input.map(|Json(v)| v).unwrap_or_default();
    let a = {
        let db = app.db.lock().await;
        let target = agent(&db, id, aid)?;
        ensure_active(&target)?;
        let scout = secretary_scout(&mode, &db, id, &target);
        let caller = if scout {
            None
        } else {
            mode.operator_or_leader_or_parent(&db, id)?
        };
        if caller.as_ref().is_some_and(|c| c.group_id == id) && target.is_leader() {
            return Err(StatusCode::FORBIDDEN.into());
        }
        if opts.retire && target.is_leader() {
            return Err(bad_request("leader cannot retire itself"));
        }
        target
    };
    let _operation = app.operation(aid).await?;
    app.bridge.stop_agent(&a).await?;
    let mut db = app.db.lock().await;
    if let Some(lid) = a.active_lease {
        pump::retire(&app, &mut db, lid, false)?;
    }
    let updated = if opts.retire {
        mark_retired(&app, &mut db, id, aid, clean_reason(opts.reason))?
    } else {
        agent(&db, id, aid)?
    };
    Ok(Json(json!({
        "stopped": true, "retired": updated.is_retired(), "agent": updated,
    })))
}
#[derive(Default, Deserialize)]
pub struct Retire {
    reason: Option<String>,
}
pub async fn retire(
    State(app): State<App>,
    mode: Mode,
    Path((id, aid)): Path<(GroupId, AgentId)>,
    input: Option<Json<Retire>>,
) -> Api {
    let reason = clean_reason(input.and_then(|Json(v)| v.reason));
    let target = {
        let db = app.db.lock().await;
        let target = agent(&db, id, aid)?;
        if !secretary_scout(&mode, &db, id, &target) {
            mode.operator_or_leader(&db, id)?;
        }
        if target.is_leader() {
            return Err(bad_request("leader cannot retire itself"));
        }
        if target.is_retired() {
            return Ok(Json(json!({"retired": true, "agent": target})));
        }
        target
    };
    let _operation = app.operation(aid).await?;
    app.bridge.stop_agent(&target).await?;
    let mut db = app.db.lock().await;
    let current = agent(&db, id, aid)?;
    if current.is_retired() {
        return Ok(Json(json!({"retired": true, "agent": current})));
    }
    if let Some(lid) = current.active_lease {
        pump::retire(&app, &mut db, lid, false)?;
    }
    let updated = mark_retired(&app, &mut db, id, aid, reason)?;
    Ok(Json(json!({"retired": true, "agent": updated})))
}
pub struct Delivery {
    pub wire: String,
    pub display: String,
    pub origin: TurnOrigin,
    pub source_label: Option<String>,
    pub source_ref: Option<String>,
    pub trigger_task_id: Option<TaskId>,
    pub steer: bool,
}
fn resolve_trigger_task(delivery: &Delivery) -> Option<TaskId> {
    delivery.trigger_task_id.or_else(|| {
        delivery
            .source_ref
            .as_deref()
            .and_then(|r| r.strip_prefix("task:"))
            .and_then(|raw| raw.parse().ok())
    })
}
#[derive(Deserialize)]
pub struct Prompt {
    text: String,
    #[serde(default)]
    steer: bool,
}
fn push_steer(open: &mut Turn, delivery: &Delivery) {
    open.trigger_task_id = resolve_trigger_task(delivery).or(open.trigger_task_id);
    if open.prompt.is_empty() {
        open.origin = delivery.origin;
        open.source_label = delivery.source_label.clone();
        open.source_ref = delivery.source_ref.clone();
        open.prompt = delivery.display.clone();
        return;
    }
    let id = format!("s{}", open.steers.len() + 1);
    open.steers.push(TurnSteer {
        id,
        origin: delivery.origin,
        source_label: delivery.source_label.clone(),
        source_ref: delivery.source_ref.clone(),
        text: delivery.display.clone(),
        sent_at: Clock::now_utc(),
        tool_index: open.tools.len(),
        output_offset: Some(open.output.encode_utf16().count()),
    });
}
fn record_prompt(
    db: &Store,
    agent: &Agent,
    lease: &Lease,
    delivery: &Delivery,
    effective_steer: bool,
) -> Api<Turn> {
    if let Some(mut open) = db.open_turn(lease.id)?
        && open.ended_at.is_none()
        && (effective_steer || open.prompt.is_empty())
    {
        push_steer(&mut open, delivery);
        open.state = agent.turn_state;
        db.update_turn(&open)?;
        return Ok(open);
    }
    let fresh = Turn {
        id: TurnId::new(),
        group_id: lease.group_id,
        agent_id: agent.id,
        lease_id: lease.id,
        template_id: agent.template_id,
        harness: lease.harness,
        model: lease.model.clone(),
        state: agent.turn_state,
        origin: delivery.origin,
        source_label: delivery.source_label.clone(),
        source_ref: delivery.source_ref.clone(),
        trigger_task_id: resolve_trigger_task(delivery),
        prompt: delivery.display.clone(),
        steers: Vec::new(),
        output: String::new(),
        tools: Vec::new(),
        tool_outputs: Vec::new(),
        tool_count: 0,
        stdout_bytes: 0,
        usage: TokenUsage::default(),
        started_at: Clock::now_utc(),
        ended_at: None,
        ops_summary: None,
        error: None,
    };
    db.create_turn(&fresh)?;
    Ok(fresh)
}

fn active_with_lease(db: &Store, id: GroupId, aid: AgentId, lid: LeaseId, msg: &str) -> Api<Agent> {
    let a = agent(db, id, aid)?;
    ensure_active(&a)?;
    if a.active_lease != Some(lid) {
        return Err(bad_gateway(msg));
    }
    Ok(a)
}
pub async fn deliver_prompt(
    app: &App,
    id: GroupId,
    aid: AgentId,
    delivery: Delivery,
) -> Api<TurnState> {
    let _operation = app.operation(aid).await?;
    let lid = {
        let db = app.db.lock().await;
        crate::routes::group::ensure_active(&db, id)?;
        let a = agent(&db, id, aid)?;
        ensure_active(&a)?;
        a.active_lease
            .ok_or_else(|| bad_gateway("agent has no active session"))?
    };
    let _prompt_guard = app.prompt_lock(lid).await;
    let mut effective_steer = delivery.steer;
    let a = {
        let db = app.db.lock().await;
        let a = active_with_lease(&db, id, aid, lid, "agent session ended before prompt")?;
        if effective_steer && (crate::inbox::idle(a.turn_state) || db.open_turn(lid)?.is_none()) {
            effective_steer = false;
        }
        a
    };
    let next_state = match app
        .bridge
        .prompt(&a, delivery.wire.clone(), effective_steer)
        .await
    {
        Ok(state) => state,
        Err(error) if effective_steer => {
            effective_steer = false;
            app.bridge
                .prompt(&a, delivery.wire.clone(), false)
                .await
                .map_err(|_| error)?
        }
        Err(error) => return Err(error),
    };
    let db = app.db.lock().await;
    let mut a = active_with_lease(&db, id, aid, lid, "agent session ended during prompt")?;
    app.inbox.touch(aid);
    a.turn_state = next_state;
    db.update_agent(&a)?;
    if let Some(lease) = db.get_lease(lid)? {
        let turn = record_prompt(&db, &a, &lease, &delivery, effective_steer)?;
        crate::inbox::secretary::link_wake_alarm(&app, &db, id, &turn)?;
        app.emit(&db, Some(id), EventPayload::TurnChanged(turn))?;
    }
    if delivery.origin == TurnOrigin::Human {
        crate::routes::group::reset_human_hint(app, &db, id)?;
    }
    app.emit(&db, Some(id), EventPayload::AgentChanged(a.clone()))?;
    Ok(a.turn_state)
}

pub async fn prompt(
    State(app): State<App>,
    mode: Mode,
    Path((id, aid)): Path<(GroupId, AgentId)>,
    Json(input): Json<Prompt>,
) -> Api {
    let (origin, source_label) = {
        let db = app.db.lock().await;
        let secretary =
            mode.is_secretary_for_l1(&db, &crate::routes::group::ensure_active(&db, id)?)?;
        let caller = if secretary {
            None
        } else {
            mode.operator_or_parent_leader(&db, id)?
        };
        let target_group = crate::routes::group::ensure_active(&db, id)?;
        let target = agent(&db, id, aid)?;
        ensure_active(&target)?;
        if secretary {
            if target_group.is_child() || !target.is_leader() {
                return Err(StatusCode::FORBIDDEN.into());
            }
            let sec = db
                .get_secretary_config()?
                .group_id
                .and_then(|gid| db.get_group(gid).ok().flatten())
                .ok_or(StatusCode::FORBIDDEN)?;
            (
                TurnOrigin::Board,
                Some(format!("Secretary · {}", sec.title)),
            )
        } else if let Some(parent_leader) = caller {
            let parent = db
                .get_group(parent_leader.group_id)?
                .ok_or(StatusCode::NOT_FOUND)?;
            (
                TurnOrigin::Board,
                Some(format!("Parent · {}", parent.title)),
            )
        } else {
            (TurnOrigin::Human, Some("Operator".into()))
        }
    };
    let delivery = Delivery {
        wire: input.text.clone(),
        display: input.text,
        origin,
        source_label,
        source_ref: None,
        trigger_task_id: None,
        steer: input.steer,
    };
    let state = deliver_prompt(&app, id, aid, delivery).await?;
    Ok(Json(json!({"accepted": true, "turn_state": state})))
}
fn close_cancelled_turn(app: &App, db: &Store, id: GroupId, lid: LeaseId) -> Api<()> {
    if let Some(mut turn) = db.open_turn(lid)? {
        let now = Clock::now_utc();
        turn.state = TurnState::Cancelled;
        turn.ended_at = Some(now);
        turn.ops_summary = Some(db.summarize_turn_ops(lid, turn.started_at, now)?);
        db.update_turn(&turn)?;
        app.emit(db, Some(id), EventPayload::TurnChanged(turn))?;
    }
    Ok(())
}
pub async fn cancel(
    State(app): State<App>,
    mode: Mode,
    Path((id, aid)): Path<(GroupId, AgentId)>,
) -> Api {
    {
        let db = app.db.lock().await;
        let caller = mode.operator_or_leader_or_parent(&db, id)?;
        let target = agent(&db, id, aid)?;
        ensure_active(&target)?;
        if caller.as_ref().is_some_and(|c| c.group_id == id) && target.is_leader() {
            return Err(StatusCode::FORBIDDEN.into());
        }
    }
    {
        let _operation = app.operation(aid).await?;
        let a = agent(&*app.db.lock().await, id, aid)?;
        ensure_active(&a)?;
        let original_lease = a.active_lease;
        app.bridge.cancel(&a).await?;
        let _prompt_guard = if let Some(lid) = original_lease {
            Some(app.prompt_lock(lid).await)
        } else {
            None
        };
        let db = app.db.lock().await;
        let mut a = agent(&db, id, aid)?;
        if let Some(lid) = original_lease {
            close_cancelled_turn(&app, &db, id, lid)?;
        }
        if a.active_lease == original_lease || !inbox::idle(a.turn_state) {
            a.turn_state = TurnState::Cancelled;
            db.update_agent(&a)?;
            app.emit(&db, Some(id), EventPayload::AgentChanged(a))?;
        }
    }
    if app.inbox.has_items(aid) {
        let app = app.clone();
        tokio::spawn(async move { inbox::flush(&app, aid).await });
    }
    Ok(Json(json!({"cancelled": true})))
}
