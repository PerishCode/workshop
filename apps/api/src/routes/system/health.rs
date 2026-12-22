use super::*;
use axum::extract::Json;
use serde::Deserialize;

pub async fn health(State(app): State<App>) -> Api {
    let status = app.upgrade.status(&app).await?;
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
        let pid = channel_pid(&app);
        object.insert(
            "channel_host_pid".into(),
            pid.map_or(serde_json::Value::Null, serde_json::Value::from),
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
}

async fn authorize_upgrade(app: &App, mode: Mode) -> Api<()> {
    if matches!(mode, Mode::Lease(_)) {
        let db = app.db.lock().await;
        let lease = mode.lease(&db)?.ok_or(StatusCode::FORBIDDEN)?;
        let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
        if !agent.is_leader() && mode.secretary_executive(&db).is_err() {
            return Err(StatusCode::FORBIDDEN.into());
        }
    }
    Ok(())
}

pub async fn upgrade(
    State(app): State<App>,
    mode: Mode,
    input: Option<Json<UpgradeRequest>>,
) -> Api<(StatusCode, Json<Value>)> {
    authorize_upgrade(&app, mode).await?;
    let input = input.map(|Json(v)| v).unwrap_or_default();
    let daemon = app
        .upgrade
        .request_mode(
            app.clone(),
            upgrade::Request {
                force: input.force.unwrap_or(false),
                when_idle: input.when_idle.unwrap_or(false),
                timeout: input.timeout_secs.unwrap_or(30),
                restart_host: input.restart_host.unwrap_or(false),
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

fn channel_pid(app: &App) -> Option<u32> {
    ["channel-ingress.pid", "channel.pid"]
        .iter()
        .map(|name| app.config.dir.join(name))
        .find_map(|path| std::fs::read_to_string(path).ok()?.trim().parse().ok())
}
