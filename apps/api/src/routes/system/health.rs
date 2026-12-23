use super::*;
use axum::extract::Json;
use serde::Deserialize;

pub async fn health(State(app): State<App>) -> Api {
    let status = app.upgrade.status(&app).await?;
    let telemetry = app.upgrade.telemetry().await;
    let mut value = serde_json::to_value(status).unwrap();
    if let Some(object) = value.as_object_mut() {
        let (draining_pid, draining_agents) = app.bridge.draining_status();
        object.insert(
            "draining_host_pid".into(),
            draining_pid.map_or(serde_json::Value::Null, serde_json::Value::from),
        );
        object.insert(
            "draining_agents".into(),
            serde_json::Value::from(draining_agents),
        );
        let pid = crate::bridge::channel::live_pid(&app.config.dir);
        object.insert(
            "channel_host_pid".into(),
            pid.map_or(serde_json::Value::Null, serde_json::Value::from),
        );
        object.insert("drain_ms".into(), telemetry.drain_ms.into());
        object.insert("blocking_turns".into(), telemetry.blocking_turns.into());
        object.insert(
            "restart_ms".into(),
            telemetry
                .restart_ms
                .map_or(serde_json::Value::Null, serde_json::Value::from),
        );
    }
    Ok(Json(value))
}

pub async fn daemon(State(app): State<App>) -> Api {
    health(State(app)).await
}

#[derive(Deserialize, Default)]
pub struct UpgradeRequest {
    force: Option<bool>,
    when_idle: Option<bool>,
    timeout_secs: Option<u64>,
    restart_host: Option<bool>,
    rolling: Option<bool>,
    notify_group_id: Option<GroupId>,
    notify_agent_id: Option<AgentId>,
}

async fn authorize_upgrade(app: &App, mode: Mode) -> Api<Option<Lease>> {
    if matches!(mode, Mode::Lease(_)) {
        let db = app.db.lock().await;
        let lease = mode.lease(&db)?.ok_or(StatusCode::FORBIDDEN)?;
        let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
        if !agent.is_leader() && mode.secretary_executive(&db).is_err() {
            return Err(StatusCode::FORBIDDEN.into());
        }
        return Ok(Some(lease));
    }
    Ok(None)
}

async fn resolve_notify(
    app: &App,
    caller: Option<Lease>,
    input: &UpgradeRequest,
) -> Api<Option<(GroupId, AgentId)>> {
    let explicit_agent = input.notify_agent_id;
    let explicit_group = input.notify_group_id;
    let Some(agent_id) = explicit_agent.or_else(|| caller.as_ref().map(|l| l.agent_id)) else {
        return Ok(None);
    };
    let db = app.db.lock().await;
    let agent = db
        .get_agent(agent_id)?
        .filter(|a| !a.is_retired())
        .ok_or(StatusCode::BAD_REQUEST)?;
    let group_id = explicit_group.unwrap_or(agent.group_id);
    if agent.group_id != group_id {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    if db.get_group(group_id)?.is_none_or(|g| g.is_retired()) {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    Ok(Some((group_id, agent_id)))
}

pub async fn upgrade(
    State(app): State<App>,
    mode: Mode,
    input: Option<Json<UpgradeRequest>>,
) -> Api<(StatusCode, Json<Value>)> {
    let caller = authorize_upgrade(&app, mode).await?;
    let input = input.map(|Json(v)| v).unwrap_or_default();
    let notify = resolve_notify(&app, caller, &input).await?;
    let daemon = app
        .upgrade
        .request_mode(
            app.clone(),
            upgrade::Request {
                force: input.force.unwrap_or(false),
                when_idle: input.when_idle.unwrap_or(false),
                timeout: input.timeout_secs.unwrap_or(30),
                restart_host: input.restart_host.unwrap_or(false),
                notify,
            },
            input.rolling.unwrap_or(true),
        )
        .await?;
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({"accepted":true,"daemon":daemon})),
    ))
}

pub async fn cancel_upgrade(State(app): State<App>, mode: Mode) -> Api {
    authorize_upgrade(&app, mode).await?;
    let (cancelled, daemon) = app.upgrade.cancel(&app).await?;
    Ok(Json(json!({"cancelled":cancelled,"daemon":daemon})))
}
