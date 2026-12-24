pub mod channel;
mod prefix;
pub mod route;
pub mod tool;

use crate::{Api, App, Clock, EventPayload, inbox};
use serde_json::Value;
use time::OffsetDateTime;
use workshop_core::{
    AgentId, AlertId, AlertKind, AlertSeverity, AlertState, GroupId, InternalAlert, Post, PostId,
    PostOrigin,
};
use workshop_store::Store;

pub const DEFAULT_COOLDOWN_SECS: u64 = 900;
const MAX_EVIDENCE_BYTES: usize = 512;

#[derive(Debug, Clone)]
pub(crate) struct AlertCandidate {
    pub kind: AlertKind,
    pub severity: AlertSeverity,
    pub fingerprint: String,
    pub cooldown_secs: u64,
    pub source_group_id: Option<GroupId>,
    pub source_agent_id: Option<AgentId>,
    pub subject_id: Option<String>,
    pub preferred_agent_id: Option<AgentId>,
    pub summary: String,
    pub suggested_action: String,
    pub evidence_json: Value,
}

#[derive(Debug, Clone)]
pub(crate) enum FireOutcome {
    Notified(InternalAlert),
    Suppressed(InternalAlert),
    DroppedNoSecretary(InternalAlert),
}

impl FireOutcome {
    #[cfg(test)]
    pub(crate) fn alert(&self) -> &InternalAlert {
        match self {
            Self::Notified(a) | Self::Suppressed(a) | Self::DroppedNoSecretary(a) => a,
        }
    }
}

fn truncate_utf8(raw: &str, max_bytes: usize) -> &str {
    if raw.len() <= max_bytes {
        return raw;
    }
    let mut end = max_bytes;
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    &raw[..end]
}

pub(crate) fn compact_evidence(value: &Value) -> String {
    let raw = serde_json::to_string(value).unwrap_or_else(|_| "{}".into());
    if raw.len() <= MAX_EVIDENCE_BYTES {
        return raw;
    }
    let prefix = truncate_utf8(&raw, MAX_EVIDENCE_BYTES.saturating_sub(24));
    serde_json::json!({"truncated": true, "head": prefix}).to_string()
}

pub(crate) fn format_notification(alert: &InternalAlert) -> String {
    let evidence = compact_evidence(&alert.evidence_json);
    let summary = alert.summary.replace('\n', " ");
    format!(
        "<workshop-system event=\"internal_alert\" kind=\"{}\" severity=\"{}\" alert_id=\"{}\" fingerprint=\"{}\" occurrences=\"{}\">\n{}\nevidence: {}\naction: {}\ninspect: workshop alert show {}\n</workshop-system>",
        alert.kind.as_str(),
        alert.severity.as_str(),
        alert.id,
        alert.fingerprint,
        alert.occurrences,
        summary,
        evidence,
        alert.suggested_action,
        alert.id
    )
}

fn build_fresh(candidate: &AlertCandidate, now: OffsetDateTime) -> InternalAlert {
    InternalAlert {
        id: AlertId::new(),
        kind: candidate.kind,
        severity: candidate.severity,
        fingerprint: candidate.fingerprint.clone(),
        state: AlertState::Firing,
        occurrences: 1,
        first_fired_at: now,
        last_fired_at: now,
        last_notified_at: None,
        cooldown_secs: candidate.cooldown_secs,
        resolved_at: None,
        resolve_reason: None,
        source_group_id: candidate.source_group_id,
        source_agent_id: candidate.source_agent_id,
        subject_id: candidate.subject_id.clone(),
        summary: candidate.summary.clone(),
        suggested_action: candidate.suggested_action.clone(),
        evidence_json: candidate.evidence_json.clone(),
        routed_agent_id: None,
    }
}

fn should_wake(alert: &InternalAlert) -> bool {
    alert.severity == AlertSeverity::High || alert.kind == AlertKind::ChannelIngressUnreplied
}

fn should_notify(alert: &InternalAlert, now: OffsetDateTime, escalated: bool) -> bool {
    if escalated {
        return true;
    }
    let Some(last) = alert.last_notified_at else {
        return true;
    };
    (now - last).whole_seconds() >= alert.cooldown_secs as i64
}

pub(crate) async fn fire(app: &App, candidate: AlertCandidate) -> Api<FireOutcome> {
    fire_at(app, candidate, Clock::now_utc()).await
}

pub(crate) async fn fire_at(
    app: &App,
    candidate: AlertCandidate,
    now: OffsetDateTime,
) -> Api<FireOutcome> {
    let mut db = app.db.lock().await;
    let fresh = build_fresh(&candidate, now);
    let (mut alert, escalated) = db.upsert_firing_alert(&fresh)?;
    if !should_notify(&alert, now, escalated) {
        return Ok(FireOutcome::Suppressed(alert));
    }
    let Some(secretary) = db.get_secretary_config()?.group_id else {
        return Ok(FireOutcome::DroppedNoSecretary(alert));
    };
    let target = if should_wake(&alert) {
        route::resolve_target(
            &db,
            alert.kind,
            alert.source_group_id,
            alert.source_agent_id,
            candidate.preferred_agent_id,
        )
    } else {
        None
    };
    alert.last_notified_at = Some(now);
    alert.routed_agent_id = target;
    db.put_alert(&alert)?;
    let body = format_notification(&alert);
    let post = db.append_post(Post {
        id: PostId::new(),
        seq: 0,
        group_id: secretary,
        author_agent_id: None,
        author_label: "Internal Alert".into(),
        origin: PostOrigin::System,
        system_event: Some("internal_alert".into()),
        body: body.clone(),
        mentions: Vec::new(),
        woke_agent_ids: target.into_iter().collect(),
        material_ids: Vec::new(),
        created_at: now,
    })?;
    app.emit(
        &db,
        Some(secretary),
        EventPayload::PostCreated(post.clone()),
    )?;
    drop(db);
    if let Some(id) = target {
        app.inbox.enqueue(
            id,
            inbox::Item {
                group_id: secretary,
                seq: post.seq,
                author: post.author_label,
                body,
                queued_at: std::time::Instant::now(),
                task: None,
            },
            Vec::new(),
        );
        let owned = app.clone();
        tokio::spawn(async move {
            inbox::flush(&owned, id).await;
        });
    }
    Ok(FireOutcome::Notified(alert))
}

pub(crate) fn resolve_by_fingerprint(
    db: &Store,
    fingerprint: &str,
    now: OffsetDateTime,
    reason: &str,
) -> Option<InternalAlert> {
    db.resolve_alert_by_fingerprint(fingerprint, now, Some(reason))
        .ok()
        .flatten()
}

pub(crate) fn resolve_by_prefix(
    db: &Store,
    prefix: &str,
    now: OffsetDateTime,
    reason: &str,
) -> usize {
    db.resolve_alerts_by_prefix(prefix, now, Some(reason))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
