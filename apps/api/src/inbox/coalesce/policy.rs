use super::*;

pub(super) fn secretary_tag(tags: &[String]) -> bool {
    tags.iter().any(|tag| tag.starts_with("secretary:"))
}

pub(super) fn cap(window: Duration) -> Duration {
    window
        .saturating_mul(CAP_FACTOR)
        .min(Duration::from_millis(MAX_MS))
}

pub(super) fn decision(agent: &Agent, wait_ms: u64, reason: &str, merged_count: usize) {
    crate::bridge::log::log_line(
        "inbox",
        &format!(
            "fanin_decision agent_id={} wait_ms={} bypass_reason={} merged_count={}",
            agent.id, wait_ms, reason, merged_count
        ),
    );
    tracing::info!(
        fanin_decision = true,
        agent_id = %agent.id,
        wait_ms,
        bypass_reason = reason,
        merged_count,
    );
}
