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
    let counts = {
        let db = app.db.lock().await;
        let mut map: HashMap<HarnessKind, usize> = HashMap::new();
        for agent in db.all_agents()? {
            if agent.active_lease.is_some() {
                *map.entry(agent.harness).or_default() += 1;
            }
        }
        map
    };
    let list = app.bridge.probe_harnesses(counts).await;
    Ok(Json(json!({"harnesses": list})))
}

pub async fn dashboard(State(app): State<App>, mode: Mode, Query(q): Query<Filter>) -> Api {
    let window = match q.window.as_deref() {
        None => DashboardWindow::All,
        Some(raw) => DashboardWindow::parse(raw).ok_or(StatusCode::BAD_REQUEST)?,
    };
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
