use crate::{Api, App, inbox};
use serde::{Deserialize, Serialize};
use workshop_core::{AgentId, Post, PostId, PostOrigin};

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
pub enum AlertSeverity {
    Warning,
    High,
    Critical,
}

pub struct ChannelAlert {
    pub channel_id: workshop_core::ChannelId,
    pub channel_name: String,
    pub alert_agent_id: Option<AgentId>,
    pub category: String,
    pub severity: AlertSeverity,
    pub summary: String,
    pub detail: String,
    pub force_leader_fallback: bool,
}

pub async fn dispatch_alert(app: &App, alert: ChannelAlert) -> Api<Vec<AgentId>> {
    let _ = alert.channel_id;
    let mut db = app.db.lock().await;
    let secretary = db
        .get_secretary_config()?
        .group_id
        .ok_or(axum::http::StatusCode::NOT_FOUND)?;
    let agents = db.list_agents(secretary)?;
    let mut targets = alert
        .alert_agent_id
        .filter(|id| {
            agents
                .iter()
                .any(|a| a.id == *id && !a.is_retired() && a.active_lease.is_some())
        })
        .into_iter()
        .collect::<Vec<_>>();
    let leader = db
        .get_group(secretary)?
        .and_then(|g| g.leader_agent_id)
        .filter(|id| {
            agents
                .iter()
                .any(|a| a.id == *id && !a.is_retired() && a.active_lease.is_some())
        });
    if (targets.is_empty()
        || alert.force_leader_fallback
        || alert.severity == AlertSeverity::Critical)
        && let Some(id) = leader
        && !targets.contains(&id)
    {
        targets.push(id);
    }
    let severity = match alert.severity {
        AlertSeverity::Warning => "warning",
        AlertSeverity::High => "high",
        AlertSeverity::Critical => "critical",
    };
    let body = format!(
        "[Channel Alert category={} severity={} channel={}] {}\n{}",
        alert.category, severity, alert.channel_name, alert.summary, alert.detail
    );
    let post = db.append_post(Post {
        id: PostId::new(),
        seq: 0,
        group_id: secretary,
        author_agent_id: None,
        author_label: "Channel Alert".into(),
        origin: PostOrigin::System,
        system_event: Some("channel_alert".into()),
        body: body.clone(),
        mentions: Vec::new(),
        woke_agent_ids: targets.clone(),
        material_ids: Vec::new(),
        created_at: time::OffsetDateTime::now_utc(),
    })?;
    app.emit(
        &db,
        Some(secretary),
        crate::EventPayload::PostCreated(post.clone()),
    )?;
    for id in targets.iter().copied() {
        app.inbox.enqueue(
            id,
            inbox::Item {
                group_id: secretary,
                seq: post.seq,
                author: post.author_label.clone(),
                body: body.clone(),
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
    Ok(targets)
}
