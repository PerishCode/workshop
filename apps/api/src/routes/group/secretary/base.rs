use super::*;
use axum::extract::{Path, Query};
#[derive(Deserialize)]
pub struct PatchConfig {
    #[serde(
        default = "template::missing_opt",
        deserialize_with = "template::present_opt"
    )]
    group_id: Option<Option<GroupId>>,
    alert_on_decide: Option<bool>,
}
pub async fn get_config(State(app): State<App>, mode: Mode) -> Api {
    let db = app.db.lock().await;
    mode.lease(&db)?;
    Ok(Json(json!({"secretary": db.get_secretary_config()?})))
}
pub async fn patch_config(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<PatchConfig>,
) -> Api {
    mode.operator()?;
    let db = app.db.lock().await;
    let mut cfg = db.get_secretary_config()?;
    let mut seeded = None;
    if let Some(value) = input.group_id {
        if let Some(id) = value {
            let mut group = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
            if group.is_retired() || group.is_child() {
                return Err(StatusCode::BAD_REQUEST.into());
            }
            if group.goal.as_deref().is_none_or(|g| g.trim().is_empty()) {
                group.goal = Some(default_secretary_bylaws().into());
                group.bylaws_rev = group.bylaws_rev.saturating_add(1);
                group.updated_at = Clock::now_utc();
                db.update_group(&group)?;
                seeded = Some(group);
            }
        }
        cfg.group_id = value;
    }
    if let Some(value) = input.alert_on_decide {
        cfg.alert_on_decide = value;
    }
    db.save_secretary_config(&cfg)?;
    app.emit(&db, None, EventPayload::SecretaryConfigChanged(cfg.clone()))?;
    if let Some(group) = seeded {
        app.emit(&db, Some(group.id), EventPayload::GroupChanged(group))?;
    }
    Ok(Json(json!({"secretary": cfg})))
}
fn agent_error(a: &Agent) -> bool {
    matches!(
        a.turn_state,
        TurnState::Failed | TurnState::Limited | TurnState::Auth
    )
}
fn operator_mention(p: &Post, since: Clock) -> bool {
    p.created_at >= since
        && p.mentions
            .iter()
            .any(|m| m.trim_start_matches('@').eq_ignore_ascii_case("operator"))
}
fn pending_decision(t: &Task) -> bool {
    t.kind == TaskKind::Decide
        && !matches!(
            t.status,
            TaskStatus::Verified
                | TaskStatus::Rejected
                | TaskStatus::Settled
                | TaskStatus::Cancelled
        )
}
fn rfc3339(value: Clock) -> String {
    value
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}
fn present_clock_opt<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Option<Clock>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    time::serde::rfc3339::option::deserialize(deserializer).map(Some)
}
fn decision_json(
    kind: &str,
    group: &Group,
    ref_id: impl std::fmt::Display,
    summary: String,
    at: Clock,
) -> Value {
    json!({"kind":kind,"group_id":group.id,"group_title":group.title,"ref_id":ref_id.to_string(),"summary":summary,"created_at":rfc3339(at)})
}
#[derive(Default, Deserialize)]
pub struct RadarQuery {
    #[serde(default)]
    pub include_quota: bool,
}
pub async fn radar(State(app): State<App>, mode: Mode, Query(q): Query<RadarQuery>) -> Api {
    let db = app.db.lock().await;
    mode.secretary_member(&db)?;
    let cfg = db.get_secretary_config()?;
    let charter = db.get_charter()?;
    let mut groups = Vec::new();
    let mut decisions = Vec::new();
    let now = Clock::now_utc();
    let timers = db.list_timers(None, false, 200)?;
    for group in db
        .list_groups()?
        .into_iter()
        .filter(|g| !g.is_child() && !g.is_retired())
    {
        let agents = db
            .list_agents(group.id)?
            .into_iter()
            .filter(|a| !a.is_retired())
            .collect::<Vec<_>>();
        let leader = group
            .leader_agent_id
            .and_then(|id| db.get_agent(id).ok().flatten());
        let human = db.group_last_human_at(group.id)?;
        let since = human.unwrap_or(now - time::Duration::hours(24));
        if cfg.group_id == Some(group.id) {
            continue;
        }
        let tasks = db.list_tasks(group.id)?;
        let pending = tasks.iter().filter(|t| pending_decision(t)).count();
        let posts = db.list_posts(group.id, 0)?;
        let mentions = posts.iter().filter(|p| operator_mention(p, since)).count();
        let errors = agents.iter().filter(|a| agent_error(a)).count();
        for task in tasks.iter().filter(|t| pending_decision(t)) {
            decisions.push(decision_json(
                "decide_task",
                &group,
                task.id,
                task.title.clone(),
                task.created_at,
            ));
        }
        for post in posts.iter().filter(|p| operator_mention(p, since)) {
            decisions.push(decision_json(
                "operator_mention",
                &group,
                post.id,
                post.body.clone(),
                post.created_at,
            ));
        }
        for agent in agents.iter().filter(|a| {
            matches!(
                a.turn_state,
                TurnState::Failed | TurnState::Limited | TurnState::Auth
            )
        }) {
            decisions.push(decision_json(
                "agent_alert",
                &group,
                agent.id,
                format!("{} is {:?}", agent.name, agent.turn_state),
                agent.created_at,
            ));
        }
        let child_count = db
            .list_child_groups(group.id)?
            .into_iter()
            .filter(|g| !g.is_retired())
            .count();
        let busy = agents
            .iter()
            .any(|a| a.active_lease.is_some() && !inbox::idle(a.turn_state));
        let active_seats = agents
            .iter()
            .map(|a| json!({"id":a.id,"name":a.name,"harness":a.harness,"model":a.model,"turn_state":a.turn_state}))
            .collect::<Vec<_>>();
        let sync = charter::group_sync(&db, &group, charter.rev)?;
        let active_timers = timers.iter().filter(|t| t.group_id == group.id).count();
        let next_timer_at = timers
            .iter()
            .filter(|t| t.group_id == group.id)
            .map(|t| t.next_fire_at)
            .min()
            .map(rfc3339);
        groups.push(json!({"id":group.id,"title":group.title,"goal":group.goal,"scope":group.scope,"bylaws_rev":group.bylaws_rev,"labels":group.labels,"in_sync_leases":sync.in_sync,"stale_leases":sync.stale,"status":group.status,"leader_agent_id":group.leader_agent_id,"leader_turn_state":leader.as_ref().map(|a|a.turn_state),"busy":busy,"active_seats":active_seats,"has_open_work":db.group_has_open_work(group.id)?,"last_activity_at":rfc3339(db.group_last_activity(&group)?),"last_human_at":human.map(rfc3339),"active_agents":agents.len(),"active_children":child_count,"queued_dispatches":db.list_dispatches(Some(DispatchStatus::Queued),Some(group.id),200)?.len(),"pending_decisions":pending,"operator_mentions":mentions,"error_agents":errors,"active_timers":active_timers,"next_timer_at":next_timer_at}));
    }
    decisions.sort_by(|a, b| b["created_at"].as_str().cmp(&a["created_at"].as_str()));
    let dispatches = db.list_dispatches(Some(DispatchStatus::Queued), None, 200)?;
    let alarms = cfg
        .group_id
        .map(|id| db.list_wake_alarms(Some(id), Some(WakeStatus::Pending), 200))
        .transpose()?
        .unwrap_or_default();
    let open_signals = db.list_signals(Some(SignalStatus::Open), None, 1000)?.len();
    let interactions = db
        .list_interactions(Some(InteractionStatus::Pending), None, None, 200)?
        .iter()
        .filter(|i| i.target != InteractionTarget::Leader || i.route == InteractionRoute::Direct)
        .map(crate::routes::board::interact::summary)
        .collect::<Vec<_>>();
    drop(db);
    let mut out = json!({"secretary_group_id":cfg.group_id,"charter_rev":charter.rev,"groups":groups,"decisions":decisions,"dispatches":dispatches,"alarms":alarms,"timers":timers,"open_signals":open_signals,"interactions":interactions});
    if q.include_quota {
        let Json(shown) = crate::routes::dashboard::quota::show(app).await?;
        out["quota"] = shown["quota"].clone();
    }
    Ok(Json(out))
}
#[derive(Default, Deserialize)]
pub struct DispatchQuery {
    status: Option<DispatchStatus>,
    target_group_id: Option<GroupId>,
    limit: Option<usize>,
}
pub async fn list_dispatches(
    State(app): State<App>,
    mode: Mode,
    Query(query): Query<DispatchQuery>,
) -> Api {
    let db = app.db.lock().await;
    mode.secretary_member(&db)?;
    Ok(Json(
        json!({"dispatches":db.list_dispatches(query.status, query.target_group_id, query.limit.unwrap_or(50))?}),
    ))
}
#[derive(Deserialize)]
pub struct CreateDispatch {
    target_group_id: GroupId,
    summary: String,
    body: String,
    source_ingress_id: Option<IngressId>,
    #[serde(default)]
    material_ids: Vec<MaterialId>,
    #[serde(default = "default_trigger")]
    trigger: DispatchTrigger,
    #[serde(default, with = "time::serde::rfc3339::option")]
    deliver_after: Option<Clock>,
    #[serde(default = "default_true")]
    auto_deliver: bool,
    #[serde(default = "default_true")]
    wake_target: bool,
    note: Option<String>,
    #[serde(default)]
    preauthorized_reply: bool,
    #[serde(default)]
    reply_agent_id: Option<AgentId>,
    #[serde(default)]
    direct_readonly: bool,
    #[serde(default)]
    readonly_template: Option<String>,
}
fn default_trigger() -> DispatchTrigger {
    DispatchTrigger::WhenIdle
}
fn default_true() -> bool {
    true
}
fn dispatch_json(db: &Store, item: &Dispatch) -> Api<Value> {
    let human = db.group_last_human_at(item.target_group_id)?;
    let active = human.is_some_and(|at| at >= Clock::now_utc() - time::Duration::minutes(10));
    Ok(json!({"dispatch":item,"last_human_at":human.map(rfc3339),"active_human_chat":active}))
}
fn author_label(db: &Store, mode: &Mode) -> Api<String> {
    Ok(match mode.secretary_executive(db)? {
        Some((_, a)) => format!("Secretary · {}", a.name),
        None => "Secretary · Operator".into(),
    })
}
async fn target_idle(app: &App, id: GroupId) -> bool {
    let db = app.db.lock().await;
    let Some(g) = db.get_group(id).ok().flatten() else {
        return false;
    };
    let Some(aid) = g.leader_agent_id else {
        return false;
    };
    db.get_agent(aid).ok().flatten().is_some_and(|a| {
        a.active_lease.is_some() && inbox::idle(a.turn_state) && !app.inbox.has_items(a.id)
    })
}
