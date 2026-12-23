use super::*;
use std::time::Instant;

#[derive(Clone, Copy, Default)]
pub struct Telemetry {
    pub drain_ms: u64,
    pub blocking_turns: usize,
    pub restart_ms: Option<u64>,
}

fn timeout_message(status: Option<&DaemonStatus>) -> String {
    let Some(st) = status else {
        return "graceful drain timed out".into();
    };
    if st.busy_names.is_empty() {
        format!(
            "graceful drain timed out with {} busy agent(s)",
            st.busy_agents
        )
    } else {
        format!(
            "graceful drain timed out with {} busy agent(s): {}",
            st.busy_agents,
            st.busy_names.join(", ")
        )
    }
}

fn log_telemetry(drain_ms: u64, blocking_turns: usize) {
    bridge::log::log_line(
        "upgrade",
        &format!("drain_ms={drain_ms} blocking_turns={blocking_turns}"),
    );
}

async fn emit_restarting(app: &App, upgrade: &Upgrade) {
    if let Ok(status) = upgrade.status(app).await {
        let _ = emit_status(app, status).await;
    }
}

pub(super) async fn run(
    upgrade: Upgrade,
    app: App,
    epoch: u64,
    timeout_secs: Option<u64>,
    restart_host: bool,
) {
    let started = Instant::now();
    let deadline =
        timeout_secs.map(|s| tokio::time::Instant::now() + std::time::Duration::from_secs(s));
    let mut blocking_turns = 0;
    loop {
        if upgrade.epoch().await != epoch {
            return;
        }
        let status = upgrade.status(&app).await;
        if let Ok(ref st) = status {
            blocking_turns = blocking_turns.max(st.busy_agents);
            {
                let mut telemetry = upgrade.telemetry.lock().await;
                telemetry.drain_ms = started.elapsed().as_millis() as u64;
                telemetry.blocking_turns = blocking_turns;
            }
            let entered = st.busy_agents != 0 || upgrade.enter_restarting(epoch).await;
            if !entered {
                return;
            }
            if st.busy_agents == 0 {
                let drain_ms = started.elapsed().as_millis() as u64;
                let mut telemetry = upgrade.telemetry.lock().await;
                telemetry.drain_ms = drain_ms;
                telemetry.blocking_turns = blocking_turns;
                telemetry.restart_ms = None;
                drop(telemetry);
                log_telemetry(drain_ms, blocking_turns);
                emit_restarting(&app, &upgrade).await;
                upgrade.trigger_shutdown(!restart_host && st.hot_upgrade_ready);
                return;
            }
        }
        if let Some(limit) = deadline
            && tokio::time::Instant::now() >= limit
        {
            if !upgrade
                .reset_idle(epoch, timeout_message(status.ok().as_ref()))
                .await
            {
                return;
            }
            notice::clear(&app).await;
            if let Ok(idle) = upgrade.status(&app).await {
                let _ = emit_status(&app, idle).await;
            }
            for aid in app.inbox.queued_agents() {
                crate::inbox::flush(&app, aid).await;
            }
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}
