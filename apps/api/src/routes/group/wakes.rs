use super::super::*;

const SHORT_POLL_SECS: i64 = 1800;
const WATCHER_HINT: &str = "For short-interval polling alarms targeting non-leaf seats (system:leader / secretary:deputy / secretary:envoy), prefer delegating to a 1x pi-light watcher (workshop scout / --template pi-light) that wakes the non-leaf only on state transitions.";

fn is_non_leaf_seat(agent: &Agent) -> bool {
    agent.is_leader()
        || agent
            .tags
            .iter()
            .any(|t| matches!(t.as_str(), "secretary:deputy" | "secretary:envoy"))
}

fn wake_hint(
    db: &Store,
    agent_id: Option<AgentId>,
    wake_at: Clock,
    now: Clock,
) -> Option<&'static str> {
    if (wake_at - now).whole_seconds() > SHORT_POLL_SECS {
        return None;
    }
    let agent = agent_id.and_then(|aid| db.get_agent(aid).ok().flatten())?;
    is_non_leaf_seat(&agent).then_some(WATCHER_HINT)
}

#[derive(Default, Deserialize)]
pub struct WakeQuery {
    status: Option<WakeStatus>,
}
#[derive(Deserialize)]
pub struct CreateWake {
    #[serde(default, with = "time::serde::rfc3339::option")]
    wake_at: Option<Clock>,
    delay_secs: Option<u64>,
    note: String,
    #[serde(default)]
    agent_id: Option<AgentId>,
}
pub async fn list_wakes(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Query(q): Query<WakeQuery>,
) -> Api {
    let db = app.db.lock().await;
    mode.read_scope(&db, id)?;
    Ok(Json(
        json!({"alarms":db.list_wake_alarms(Some(id),q.status,200)?}),
    ))
}
pub async fn create_wake(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(input): Json<CreateWake>,
) -> Api<(StatusCode, Json<Value>)> {
    let db = app.db.lock().await;
    let lease = mode.lease(&db)?;
    let allowed = matches!(mode, Mode::Operator)
        || mode.secretary_executive(&db).is_ok_and(|v| v.is_some())
        || mode.operator_or_leader(&db, id).is_ok_and(|v| v.is_some())
        || lease
            .as_ref()
            .is_some_and(|l| l.group_id == id && input.agent_id == Some(l.agent_id));
    if !allowed {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if let Some(aid) = input.agent_id {
        let valid = db
            .get_agent(aid)?
            .is_some_and(|a| a.group_id == id && !a.is_retired());
        if !valid {
            return Err(StatusCode::BAD_REQUEST.into());
        }
    }
    if input.note.trim().is_empty() {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let now = Clock::now_utc();
    let wake_at = match (input.wake_at, input.delay_secs) {
        (Some(v), None) if v > now => v,
        (None, Some(v)) if (10..=604800).contains(&v) => now + time::Duration::seconds(v as i64),
        _ => return Err(StatusCode::BAD_REQUEST.into()),
    };
    let agent_id = input
        .agent_id
        .or_else(|| {
            lease
                .as_ref()
                .filter(|l| l.group_id == id)
                .map(|l| l.agent_id)
        })
        .or_else(|| {
            db.get_group(id)
                .ok()
                .flatten()
                .and_then(|g| g.leader_agent_id)
        });
    let alarm = WakeAlarm {
        id: WakeId::new(),
        group_id: id,
        agent_id,
        triggered_turn_id: None,
        wake_at,
        note: input.note,
        status: WakeStatus::Pending,
        created_at: now,
        fired_at: None,
    };
    let hint = wake_hint(&db, agent_id, wake_at, now);
    db.create_wake_alarm(&alarm)?;
    app.emit(&db, Some(id), EventPayload::WakeChanged(alarm.clone()))?;
    let body = match hint {
        Some(text) => json!({"alarm": alarm, "hint": text}),
        None => json!({"alarm": alarm}),
    };
    Ok((StatusCode::CREATED, Json(body)))
}
pub async fn cancel_wake(
    State(app): State<App>,
    mode: Mode,
    Path((id, wid)): Path<(GroupId, WakeId)>,
) -> Api {
    let db = app.db.lock().await;
    let mut alarm = db.get_wake_alarm(wid)?.ok_or(StatusCode::NOT_FOUND)?;
    if alarm.group_id != id {
        return Err(StatusCode::NOT_FOUND.into());
    }
    let lease = mode.lease(&db)?;
    let allowed = matches!(mode, Mode::Operator)
        || mode.secretary_executive(&db).is_ok_and(|v| v.is_some())
        || mode.operator_or_leader(&db, id).is_ok_and(|v| v.is_some())
        || lease
            .as_ref()
            .is_some_and(|l| l.group_id == id && alarm.agent_id == Some(l.agent_id));
    if !allowed {
        return Err(StatusCode::FORBIDDEN.into());
    }
    alarm.status = WakeStatus::Cancelled;
    db.update_wake_alarm(&alarm)?;
    app.emit(&db, Some(id), EventPayload::WakeChanged(alarm.clone()))?;
    Ok(Json(json!({"alarm":alarm})))
}
