use crate::*;
use std::time::Duration;
use tokio::sync::watch;

mod tick;

pub(crate) const TICK_INTERVAL: Duration = Duration::from_secs(5);

fn parse_env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(default)
}

pub(crate) fn min_oneshot_secs() -> u64 {
    parse_env_u64("WORKSHOP_TIMER_MIN_ONESHOT_SECS", TIMER_MIN_ONESHOT_SECS)
}

pub(crate) fn min_recurring_secs() -> u64 {
    parse_env_u64(
        "WORKSHOP_TIMER_MIN_RECURRING_SECS",
        TIMER_MIN_RECURRING_SECS,
    )
}

pub(crate) fn quota_floor_pct() -> f64 {
    std::env::var("WORKSHOP_TIMER_QUOTA_FLOOR_PCT")
        .ok()
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0.0, 100.0))
        .unwrap_or(TIMER_DEFAULT_QUOTA_FLOOR_PCT)
}

pub(crate) fn format_payload(timer: &Timer, run: u32) -> String {
    format!(
        "<workshop-system event=\"timer_fired\" timer_id=\"{}\" run=\"{}/{}\" kind=\"{}\">\n{}\n</workshop-system>",
        timer.id,
        run,
        timer.max_runs,
        timer.kind.slug(),
        timer.prompt
    )
}

fn provider_min_pct(provider: &QuotaProvider) -> Option<f64> {
    if provider.status == "unavailable" || provider.buckets.is_empty() {
        return None;
    }
    provider
        .buckets
        .iter()
        .map(|b| b.remaining_pct)
        .filter(|pct| pct.is_finite())
        .reduce(f64::min)
}

pub(crate) fn quota_remaining_for_harness(
    snapshot: &QuotaSnapshot,
    harness: HarnessKind,
) -> Option<f64> {
    let target_id = match harness {
        HarnessKind::Antigravity => Some("antigravity"),
        HarnessKind::Codex => Some("codex"),
        HarnessKind::Pi => None,
    };
    if let Some(id) = target_id
        && let Some(pct) = snapshot
            .providers
            .iter()
            .find(|p| p.id == id)
            .and_then(provider_min_pct)
    {
        return Some(pct);
    }
    snapshot
        .providers
        .iter()
        .filter_map(provider_min_pct)
        .reduce(f64::min)
}

pub(crate) fn next_after_defer(timer: &Timer, now: Clock) -> Clock {
    let step = timer
        .interval_secs
        .unwrap_or(TIMER_MIN_DEFER_SECS)
        .max(TIMER_MIN_DEFER_SECS);
    let candidate = now + time::Duration::seconds(step as i64);
    timer
        .active_hours
        .map_or(candidate, |window| window.next_open(candidate))
}

pub(crate) fn next_after_fire(timer: &Timer, now: Clock) -> Clock {
    let step = timer.interval_secs.unwrap_or(TIMER_MIN_DEFER_SECS);
    let candidate = now + time::Duration::seconds(step as i64);
    timer
        .active_hours
        .map_or(candidate, |window| window.next_open(candidate))
}

#[cfg(test)]
pub(crate) async fn tick_at(app: &App, now: Clock) -> usize {
    tick::tick_at(app, now).await
}

async fn run_tick(app: &App) {
    if !app.upgrade.draining().await {
        let _ = tick::tick_at(app, Clock::now_utc()).await;
    }
}

pub(crate) async fn watch(app: App, mut stop: watch::Receiver<bool>) {
    let start = tokio::time::Instant::now() + TICK_INTERVAL;
    let mut interval = tokio::time::interval_at(start, TICK_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = stop.changed() => return,
            _ = interval.tick() => run_tick(&app).await,
        }
    }
}

#[cfg(test)]
mod tests;
