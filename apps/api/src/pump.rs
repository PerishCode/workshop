use crate::{
    bridge::{RuntimeBridge, log::log_line},
    routes::agent::routing,
    *,
};
use std::collections::HashMap;
use tokio::sync::{broadcast::error::RecvError, mpsc, watch};
use workshop_runtime::RuntimeEvent as Event;

fn terminal(state: TurnState) -> bool {
    matches!(
        state,
        TurnState::Completed
            | TurnState::Cancelled
            | TurnState::Failed
            | TurnState::Limited
            | TurnState::Auth
            | TurnState::Unknown
    )
}
fn summarize_tool(item: &Value) -> Option<(String, String)> {
    let kind = item["type"].as_str();
    if matches!(kind, Some("userMessage" | "agentMessage" | "reasoning")) {
        return None;
    }
    let tool = item["name"]
        .as_str()
        .or_else(|| item["tool"].as_str())
        .or(kind)
        .unwrap_or("tool")
        .to_string();
    let detail = item["command"]
        .as_str()
        .or_else(|| item["path"].as_str())
        .or_else(|| item["title"].as_str())
        .or_else(|| item["status"].as_str())
        .map(ToString::to_string)
        .unwrap_or_else(|| item.to_string().chars().take(240).collect());
    Some((tool, detail))
}
async fn recv_event(
    events: &mut broadcast::Receiver<Event>,
    stop: &mut watch::Receiver<bool>,
) -> Option<Event> {
    loop {
        tokio::select! {
            biased;
            event = events.recv() => match event {
                Ok(event) => return Some(event),
                Err(RecvError::Closed) => return None,
                Err(RecvError::Lagged(n)) => log_line("pump", &format!("runtime missed {n} events")),
            },
            _ = stop.changed() => return None,
        }
    }
}
pub(crate) async fn process(app: &App, event: Event) -> Option<(AgentId, bool)> {
    let _order = match &event {
        Event::TurnState { lease_id, .. }
        | Event::Delta { lease_id, .. }
        | Event::Tool { lease_id, .. }
        | Event::ToolOutput { lease_id, .. }
        | Event::Usage { lease_id, .. }
        | Event::DelegationBlocked { lease_id, .. } => Some(app.prompt_lock(*lease_id).await),
        Event::Exited { .. } | Event::Heartbeat { .. } => None,
    };
    let mut db = app.db.lock().await;
    let result = match apply(app, &mut db, event) {
        Ok(result) => result,
        Err(error) => {
            log_line("pump", &format!("runtime event failed: {}", error.1));
            ApplyResult::default()
        }
    };
    drop(db);
    for candidate in result.alerts {
        let _ = bridge::alert::fire(app, candidate).await;
    }
    if let Some((agent, reminder)) = result.steer {
        let _ = app.bridge.prompt(&agent, reminder, true).await;
    }
    result.ready
}
fn event_lease(event: &Event) -> Option<LeaseId> {
    match event {
        Event::TurnState { lease_id, .. }
        | Event::Delta { lease_id, .. }
        | Event::Tool { lease_id, .. }
        | Event::ToolOutput { lease_id, .. }
        | Event::Usage { lease_id, .. }
        | Event::DelegationBlocked { lease_id, .. }
        | Event::Exited { lease_id, .. } => Some(*lease_id),
        Event::Heartbeat { .. } => None,
    }
}
async fn handle_event(app: &App, event: Event) {
    let Some((agent_id, flush_ready)) = process(app, event).await else {
        return;
    };
    let app = app.clone();
    if app.bridge.is_draining_agent(agent_id) {
        tokio::spawn(upgrade::migrate_after_turn(app, agent_id, flush_ready));
        return;
    }
    if !flush_ready {
        return;
    }
    if app.inbox.has_items(agent_id) {
        tokio::spawn(async move {
            if bridge::compact::maybe_trigger_hard(&app, agent_id).await {
                return;
            }
            inbox::flush(&app, agent_id).await;
        });
    } else {
        tokio::spawn(async move {
            inbox::secretary::on_agent_idle(&app, agent_id).await;
            bridge::compact::maybe_trigger_milestone(&app, agent_id).await;
        });
    }
}
fn spawn_lane(app: &App, tasks: &mut tokio::task::JoinSet<()>) -> mpsc::UnboundedSender<Event> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let app = app.clone();
    tasks.spawn(async move {
        while let Some(ev) = rx.recv().await {
            handle_event(&app, ev).await;
        }
    });
    tx
}

pub async fn run(
    app: App,
    mut events: broadcast::Receiver<Event>,
    mut stop: watch::Receiver<bool>,
) {
    let mut lanes: HashMap<LeaseId, mpsc::UnboundedSender<Event>> = HashMap::new();
    let mut tasks = tokio::task::JoinSet::new();
    while let Some(event) = recv_event(&mut events, &mut stop).await {
        let Some(lease_id) = event_lease(&event) else {
            continue;
        };
        let exited = matches!(event, Event::Exited { .. });
        let mut ev = Some(event);
        if let Some(tx) = lanes.get(&lease_id)
            && let Some(item) = ev.take()
            && let Err(send_err) = tx.send(item)
        {
            ev = Some(send_err.0);
        }
        if let Some(item) = ev {
            lanes.retain(|_, tx| !tx.is_closed());
            while tasks.try_join_next().is_some() {}
            let tx = spawn_lane(&app, &mut tasks);
            let _ = tx.send(item);
            lanes.insert(lease_id, tx);
        }
        if exited {
            lanes.remove(&lease_id);
        }
    }
    drop(lanes);
    while tasks.join_next().await.is_some() {}
}

pub fn retire(app: &App, db: &mut Store, id: LeaseId, failed: bool) -> Api<()> {
    retire_with_error(app, db, id, failed, None)
}

fn close_open_turn(
    app: &App,
    db: &mut Store,
    lease: &Lease,
    failed: bool,
    stderr: Option<&str>,
) -> Api<bool> {
    let Some(mut open) = db.open_turn(lease.id)? else {
        return Ok(failed);
    };
    let now = Clock::now_utc();
    let open_failed = failed || stderr.is_some();
    open.state = if open_failed {
        TurnState::Failed
    } else {
        TurnState::Cancelled
    };
    open.ended_at = Some(now);
    open.ops_summary = Some(db.summarize_turn_ops(lease.id, open.started_at, now)?);
    crate::bridge::channel::ack::callback::annotate_turn_action(&open);
    if open_failed && open.error.is_none() {
        let fallback = || "runtime session exited unexpectedly".into();
        open.error = Some(
            stderr
                .map(crate::bridge::log::format_turn_error)
                .unwrap_or_else(fallback),
        );
    }
    db.update_turn(&open)?;
    app.emit(db, Some(lease.group_id), EventPayload::TurnChanged(open))?;
    Ok(open_failed)
}

fn retire_with_error(
    app: &App,
    db: &mut Store,
    id: LeaseId,
    failed: bool,
    stderr: Option<&str>,
) -> Api<()> {
    let Some(lease) = db.get_lease(id)? else {
        return Ok(());
    };
    let active = match db.deactivate_lease(id) {
        Ok(()) => true,
        Err(workshop_store::Error::Domain(CoreError::Stale)) => false,
        Err(err) => return Err(err.into()),
    };
    if active {
        app.inbox.clear(lease.agent_id);
    }
    let open_failed = close_open_turn(app, db, &lease, failed, stderr)?;
    if !active {
        return Ok(());
    }
    let mut agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::NOT_FOUND)?;
    if (open_failed || lease.thread_ref.is_none())
        && !matches!(
            agent.turn_state,
            TurnState::Completed | TurnState::Cancelled | TurnState::Limited | TurnState::Auth
        )
    {
        agent.turn_state = TurnState::Failed;
        db.update_agent(&agent)?;
    }
    app.emit(db, Some(agent.group_id), EventPayload::AgentChanged(agent))?;
    let ended = db.get_lease(id)?.ok_or(StatusCode::NOT_FOUND)?;
    app.emit(db, Some(lease.group_id), EventPayload::LeaseChanged(ended))
}

fn log_turn_completed(turn: &Turn) {
    let compacted = bridge::compact::is_compact_turn(turn);
    let msg = format!(
        "turn_completed agent_id={} turn_id={} ctx={} compacted={compacted}",
        turn.agent_id, turn.id, turn.usage.context_used
    );
    log_line("compact", &msg);
}

fn record_turn(db: &Store, agent: &Agent, lease: &Lease, state: TurnState) -> Api<Turn> {
    let now = Clock::now_utc();
    let mut turn = match db.open_turn(lease.id)? {
        Some(existing) => existing,
        None => {
            let ended_at = terminal(state).then_some(now);
            let ops_summary = ended_at
                .map(|end| db.summarize_turn_ops(lease.id, now, end))
                .transpose()?;
            let fresh = Turn {
                id: TurnId::new(),
                group_id: lease.group_id,
                agent_id: agent.id,
                lease_id: lease.id,
                template_id: agent.template_id,
                harness: lease.harness,
                model: lease.model.clone(),
                state,
                origin: TurnOrigin::System,
                source_label: None,
                source_ref: None,
                trigger_task_id: None,
                prompt: String::new(),
                steers: Vec::new(),
                output: String::new(),
                tools: Vec::new(),
                tool_outputs: Vec::new(),
                tool_count: 0,
                stdout_bytes: 0,
                usage: TokenUsage::default(),
                started_at: now,
                ended_at,
                ops_summary,
                error: (state == TurnState::Failed).then(|| "turn failed in runtime".into()),
            };
            db.create_turn(&fresh)?;
            return Ok(fresh);
        }
    };
    turn.state = state;
    if state == TurnState::Failed && turn.error.is_none() {
        turn.error = Some("turn failed in runtime".into());
    }
    if terminal(state) {
        turn.ended_at = Some(now);
        turn.ops_summary = Some(db.summarize_turn_ops(lease.id, turn.started_at, now)?);
        crate::bridge::channel::ack::callback::annotate_turn_action(&turn);
    }
    db.update_turn(&turn)?;
    Ok(turn)
}

#[derive(Default)]
struct ApplyResult {
    ready: Option<(AgentId, bool)>,
    steer: Option<(Agent, String)>,
    alerts: Vec<bridge::alert::AlertCandidate>,
}

fn with_alerts(alerts: Vec<bridge::alert::AlertCandidate>) -> ApplyResult {
    ApplyResult {
        alerts,
        ..ApplyResult::default()
    }
}

fn apply(app: &App, db: &mut Store, event: Event) -> Api<ApplyResult> {
    let id = match &event {
        Event::TurnState { lease_id, .. }
        | Event::Delta { lease_id, .. }
        | Event::Tool { lease_id, .. }
        | Event::ToolOutput { lease_id, .. }
        | Event::Usage { lease_id, .. }
        | Event::DelegationBlocked { lease_id, .. } => *lease_id,
        Event::Exited {
            agent_id,
            lease_id,
            stderr,
        } => {
            if app.bridge.take_migrating(*lease_id) {
                return Ok(ApplyResult::default());
            }
            if let Some(hosts) = app.bridge.hosts()
                && hosts.untrack_draining(*agent_id)
            {
                let finish_app = app.clone();
                tokio::spawn(async move { upgrade::finish_draining(&finish_app).await });
            }
            if app.bridge.take_stopping(*lease_id) {
                retire_with_error(app, db, *lease_id, false, None)?;
            } else {
                retire_with_error(app, db, *lease_id, !stderr.is_empty(), Some(stderr))?;
            }
            return Ok(ApplyResult::default());
        }
        Event::Heartbeat { .. } => return Ok(ApplyResult::default()),
    };
    let Some(lease) = db.get_lease(id)?.filter(|l| l.active) else {
        return Ok(ApplyResult::default());
    };
    app.inbox.touch(lease.agent_id);
    let group = Some(lease.group_id);
    let mut ready = None;
    let mut steer = None;
    let mut alerts = Vec::new();
    let payload = match event {
        Event::TurnState {
            agent_id,
            lease_id,
            state,
        } => {
            let Some(mut agent) = db
                .get_agent(agent_id)?
                .filter(|a| a.active_lease == Some(lease_id))
            else {
                return Ok(ApplyResult::default());
            };
            agent.turn_state = state;
            db.update_agent(&agent)?;
            let turn = record_turn(db, &agent, &lease, state)?;
            app.emit(db, group, EventPayload::AgentChanged(agent))?;
            if terminal(state) {
                log_turn_completed(&turn);
                let clean = matches!(state, TurnState::Completed | TurnState::Cancelled);
                bridge::alert::tool::on_turn_end(db, agent_id, Clock::now_utc(), clean);
                ready = Some((agent_id, clean));
            }
            EventPayload::TurnChanged(turn)
        }
        Event::Delta { lease_id, delta } => {
            if let Some(mut turn) = db.open_turn(lease_id)? {
                turn.output.push_str(&delta);
                db.update_turn(&turn)?;
            }
            EventPayload::TurnDelta { lease_id, delta }
        }
        Event::Tool { lease_id, item } => {
            alerts =
                bridge::alert::tool::check_agent_tool(db, lease.agent_id, &item, Clock::now_utc());
            let Some((tool, detail)) = summarize_tool(&item) else {
                return Ok(with_alerts(alerts));
            };
            let (recorded, item) = routing::record_tool(db, lease_id, &tool, &detail)?;
            if !recorded {
                return Ok(with_alerts(alerts));
            }
            steer = item;
            EventPayload::ToolActivity {
                lease_id,
                tool,
                detail,
            }
        }
        Event::ToolOutput {
            lease_id,
            tool,
            stdout_bytes,
        } => {
            record_tool_output(db, lease_id, &tool, stdout_bytes)?;
            return Ok(ApplyResult::default());
        }
        Event::Usage {
            lease_id, usage, ..
        } => {
            let target = match db.open_turn(lease_id)? {
                Some(turn) => Some(turn),
                None => db.latest_turn(lease_id)?,
            };
            let merged = merge_turn_usage(db, target, usage)?;
            EventPayload::UsageUpdated {
                agent_id: lease.agent_id,
                lease_id,
                usage: merged,
            }
        }
        Event::DelegationBlocked { lease_id, tool } => {
            let (_, item) = routing::record_tool(db, lease_id, &tool, "delegation_blocked")?;
            steer = item;
            EventPayload::ToolActivity {
                lease_id,
                tool,
                detail: "delegation_blocked".into(),
            }
        }
        Event::Heartbeat { .. } | Event::Exited { .. } => return Ok(ApplyResult::default()),
    };
    app.emit(db, group, payload)?;
    Ok(ApplyResult {
        ready,
        steer,
        alerts,
    })
}

fn record_tool_output(db: &mut Store, lid: LeaseId, tool: &str, bytes: u64) -> Api<()> {
    let target = match db.open_turn(lid)? {
        Some(turn) => Some(turn),
        None => db.latest_turn(lid)?,
    };
    let Some(mut turn) = target else {
        return Ok(());
    };
    turn.stdout_bytes = turn.stdout_bytes.saturating_add(bytes);
    if turn.tool_outputs.len() < 64 {
        turn.tool_outputs.push(ToolOutput {
            tool: tool.into(),
            stdout_bytes: bytes,
        });
    }
    db.update_turn(&turn)?;
    Ok(())
}

fn merge_turn_usage(
    db: &mut Store,
    target: Option<Turn>,
    usage: workshop_core::TokenUsage,
) -> Api<workshop_core::TokenUsage> {
    let Some(mut turn) = target else {
        return Ok(usage);
    };
    turn.usage.merge(&usage);
    db.update_turn(&turn)?;
    Ok(turn.usage)
}
