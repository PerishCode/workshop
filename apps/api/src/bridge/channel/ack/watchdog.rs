use crate::{
    App,
    bridge::channel::{im, notify},
};
use std::time::Duration;
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};
use tokio::sync::watch;
use workshop_channel::DeliveryAction;
use workshop_core::{
    Channel, DeliveryKind, DispatchStatus, GroupId, InteractionStatus, LiveStageEntry, TurnState,
};
use workshop_store::{Store, channel::live::LiveStatus};

pub(crate) const POLL_INTERVAL: Duration = Duration::from_secs(15);
pub(crate) const KEEPALIVE_SECS: i64 = 60;
pub(crate) const FALLBACK_SECS: i64 = 180;
pub(crate) const MAX_KEEPALIVES: usize = 2;
pub(crate) const KEEPALIVE_STATE: &str = "keepalive";
pub(crate) const FALLBACK_STATE: &str = "fallback";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    None,
    Keepalive { count: usize, subtitle: String },
    Fallback { subtitle: String },
}

pub(crate) struct EvalInput<'a> {
    pub status: &'a LiveStatus,
    pub active_work: bool,
    pub pending_interaction: bool,
    pub now: OffsetDateTime,
}

fn local_hhmm(now: OffsetDateTime) -> String {
    let offset = UtcOffset::from_hms(8, 0, 0).expect("valid +08:00 offset");
    let local = now.to_offset(offset);
    format!("{:02}:{:02}", local.hour(), local.minute())
}

fn is_terminal(status: &LiveStatus) -> bool {
    status.closed || status.stages.last().is_some_and(|s| s.state == "done")
}

fn has_fallback(status: &LiveStatus) -> bool {
    status.stages.iter().any(|s| s.state == FALLBACK_STATE)
}

fn keepalive_count(status: &LiveStatus) -> usize {
    status
        .stages
        .iter()
        .filter(|s| s.state == KEEPALIVE_STATE)
        .count()
}

pub(crate) fn evaluate(input: EvalInput<'_>) -> Decision {
    if is_terminal(input.status) || has_fallback(input.status) {
        return Decision::None;
    }
    let Ok(updated_at) = OffsetDateTime::parse(&input.status.updated_at, &Rfc3339) else {
        return Decision::None;
    };
    let elapsed = (input.now - updated_at).whole_seconds();
    if input.active_work {
        let count = keepalive_count(input.status);
        if elapsed >= KEEPALIVE_SECS && count < MAX_KEEPALIVES {
            let next = count + 1;
            let clock = local_hhmm(input.now);
            let subtitle = format!("仍在深入核查中 · 已耗时 {next}m · {clock} 更新");
            return Decision::Keepalive {
                count: next,
                subtitle,
            };
        }
        return Decision::None;
    }
    if input.pending_interaction {
        return Decision::None;
    }
    if elapsed >= FALLBACK_SECS {
        let clock = local_hhmm(input.now);
        let subtitle = format!(
            "当前处理耗时较长，已自动提醒值守助手跟进，请稍候或直接补充说明 · {clock} 更新"
        );
        return Decision::Fallback { subtitle };
    }
    Decision::None
}

fn is_active_turn(state: TurnState) -> bool {
    matches!(
        state,
        TurnState::Queued | TurnState::Accepted | TurnState::Started | TurnState::Streaming
    )
}

fn group_has_active_work(db: &Store, group_id: GroupId) -> bool {
    let turn_active = db
        .list_turns(Some(group_id))
        .unwrap_or_default()
        .iter()
        .any(|t| is_active_turn(t.state));
    if turn_active {
        return true;
    }
    db.list_tasks(group_id)
        .unwrap_or_default()
        .iter()
        .any(|t| t.status.is_open_work())
}

fn linked_state(db: &Store, status: &LiveStatus, channel: &Channel) -> (bool, bool) {
    let mut groups: Vec<GroupId> = status.group_id.into_iter().collect();
    let mut active_work = false;
    for dispatch in db.list_dispatches(None, None, 200).unwrap_or_default() {
        if dispatch.source_ingress_id != Some(status.ingress_id) {
            continue;
        }
        if !groups.contains(&dispatch.target_group_id) {
            groups.push(dispatch.target_group_id);
        }
        if dispatch.status == DispatchStatus::Queued
            || (dispatch.status == DispatchStatus::Delivered && dispatch.completed_at.is_none())
        {
            active_work = true;
        }
    }
    let mut pending = false;
    for group_id in &groups {
        if !active_work {
            active_work = group_has_active_work(db, *group_id);
        }
        if !pending {
            pending = !db
                .list_interactions(Some(InteractionStatus::Pending), None, Some(*group_id), 50)
                .unwrap_or_default()
                .is_empty();
        }
    }
    if !active_work
        && groups.is_empty()
        && let Some(agent_id) = channel.alert_agent_id
    {
        active_work = db
            .list_turns(None)
            .unwrap_or_default()
            .iter()
            .any(|t| t.agent_id == agent_id && is_active_turn(t.state));
    }
    (active_work, pending)
}

fn card_state(state: &str) -> &str {
    match state {
        KEEPALIVE_STATE => "active",
        FALLBACK_STATE => "failed",
        other => other,
    }
}

fn render_status_card(current: &str, stages: &[LiveStageEntry]) -> serde_json::Value {
    let entries: Vec<_> = stages
        .iter()
        .map(|s| serde_json::json!({"label": s.label, "state": card_state(&s.state), "at": s.at, "detail": s.detail}))
        .collect();
    let payload = serde_json::json!({"title": "Live status", "stage": current, "stages": entries});
    workshop_channel::render_card_template("status", &payload).unwrap_or_else(|_| {
        serde_json::json!({"schema": "2.0", "config": {"update_multi": true, "width_mode": "default"}, "body": {"elements": []}})
    })
}

async fn apply_decision(
    app: &App,
    channel: &Channel,
    status: &LiveStatus,
    decision: Decision,
    at: &str,
) {
    let (state, subtitle, key, fallback) = match decision {
        Decision::None => return,
        Decision::Keepalive { count, subtitle } => (
            KEEPALIVE_STATE,
            subtitle,
            format!("live:{}:keepalive:{count}", status.ingress_id),
            false,
        ),
        Decision::Fallback { subtitle } => (
            FALLBACK_STATE,
            subtitle,
            format!("live:{}:fallback", status.ingress_id),
            true,
        ),
    };
    let next = {
        let db = app.db.lock().await;
        let Ok(Some(cur)) = workshop_store::channel::live::get_live_status(&db, status.ingress_id)
        else {
            return;
        };
        if is_terminal(&cur) || has_fallback(&cur) {
            return;
        }
        workshop_store::channel::live::append_live_stage_at(
            &db,
            status.ingress_id,
            &subtitle,
            None,
            state,
            at,
        )
        .ok()
        .flatten()
    };
    let Some(updated) = next else { return };
    let action = DeliveryAction::PatchCard {
        message_id: updated.message_id.clone(),
        card: render_status_card(&subtitle, &updated.stages),
    };
    let _ = im::deliver_kind(app, channel, key, action, DeliveryKind::EphemeralStatus).await;
    if !fallback {
        return;
    }
    let detail = format!(
        "ingress_id={} chat_id={} message_id={}",
        status.ingress_id, status.chat_id, status.message_id
    );
    let _ = notify::dispatch_alert(
        app,
        notify::ChannelAlert {
            channel_id: channel.id,
            channel_name: channel.name.clone(),
            alert_agent_id: channel.alert_agent_id,
            category: "live_status_fallback".into(),
            severity: notify::AlertSeverity::High,
            summary: format!("Live status card stalled for >= {FALLBACK_SECS}s"),
            detail,
            force_leader_fallback: true,
        },
    )
    .await;
}

fn collect_pending(db: &Store, now: OffsetDateTime) -> Vec<(Channel, LiveStatus, Decision)> {
    let open = workshop_store::channel::live::list_open_live_statuses(db).unwrap_or_default();
    let mut items = Vec::new();
    for status in open {
        let Some(channel) = db.get_channel(status.channel_id).ok().flatten() else {
            continue;
        };
        if channel.is_retired() {
            continue;
        }
        let (active_work, pending_interaction) = linked_state(db, &status, &channel);
        let decision = evaluate(EvalInput {
            status: &status,
            active_work,
            pending_interaction,
            now,
        });
        if decision != Decision::None {
            items.push((channel, status, decision));
        }
    }
    items
}

pub(crate) async fn tick_at(app: &App, now: OffsetDateTime) {
    let at = now.format(&Rfc3339).unwrap_or_default();
    let items = collect_pending(&*app.db.lock().await, now);
    for (channel, status, decision) in items {
        apply_decision(app, &channel, &status, decision, &at).await;
    }
}

pub async fn watch(app: App, mut stop: watch::Receiver<bool>) {
    let mut timer = tokio::time::interval(POLL_INTERVAL);
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    timer.tick().await;
    loop {
        tokio::select! {
            _ = stop.changed() => return,
            _ = timer.tick() => {}
        }
        tick_at(&app, crate::Clock::now_utc()).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::sync::{Mutex, broadcast};
    use workshop_core::*;

    struct Fixture {
        _dir: tempfile::TempDir,
        app: App,
        channel_id: ChannelId,
        group_id: GroupId,
        agent_id: AgentId,
        lease_id: LeaseId,
        ingress_id: IngressId,
        base: OffsetDateTime,
    }

    fn setup() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Store::open(dir.path().join("workshop.db")).unwrap();
        let base = OffsetDateTime::parse("2026-12-23T06:00:00Z", &Rfc3339).unwrap();
        let at = base.format(&Rfc3339).unwrap();
        let (group_id, agent_id, channel_id, ingress_id) = (
            GroupId::new(),
            AgentId::new(),
            ChannelId::new(),
            IngressId::new(),
        );
        let group: Group = serde_json::from_value(serde_json::json!({
            "id": group_id, "title": "Secretary", "leader_agent_id": agent_id,
            "status": GroupStatus::Active, "created_at": at, "updated_at": at,
        }))
        .unwrap();
        db.create_group(&group).unwrap();
        let agent: Agent = serde_json::from_value(serde_json::json!({
            "id": agent_id, "group_id": group_id, "name": "Leader",
            "harness": HarnessKind::Codex, "tier": "standard", "model": "test-model",
            "effort": "medium", "worktree_path": null, "branch": null,
            "active_lease": null, "turn_state": TurnState::Completed, "created_at": at,
        }))
        .unwrap();
        db.create_agent(&agent).unwrap();
        let lease_id = LeaseId::new();
        let lease: workshop_core::Lease = serde_json::from_value(serde_json::json!({
            "id": lease_id, "agent_id": agent_id, "group_id": group_id,
            "generation": 1, "harness": HarnessKind::Codex, "model": "test-model",
            "token_hash": "test", "thread_ref": null, "active": true, "started_at": at, "ended_at": null,
        }))
        .unwrap();
        db.issue_lease(lease).unwrap();
        db.save_secretary_config(&SecretaryConfig {
            group_id: Some(group_id),
            ..Default::default()
        })
        .unwrap();
        let channel: Channel = serde_json::from_value(serde_json::json!({
            "id": channel_id, "name": "test-channel", "kind": ChannelKind::Feishu,
            "mode": ChannelMode::IngressAndDelivery, "status": ChannelStatus::Connected,
            "delivery_policy": DeliveryPolicy::SecretaryOnly, "footer_mode": FooterMode::CardOnly,
            "app_id": null, "bot_open_id": null, "admin_open_id": null, "has_credentials": false,
            "credential_hint": null, "last_event_at": null, "last_error": null,
            "created_at": at, "updated_at": at, "alert_agent_id": agent_id,
        }))
        .unwrap();
        db.save_channel(&channel).unwrap();
        let stage = LiveStageEntry {
            label: "Received".into(),
            state: "active".into(),
            at: at.clone(),
            detail: None,
            eta: None,
        };
        let _ = workshop_store::channel::live::save_live_status(
            &db,
            ingress_id,
            channel_id,
            Some(group_id),
            "oc_chat",
            "om_msg",
            &[stage],
            false,
        )
        .unwrap();
        workshop_store::channel::live::set_live_updated_at(&db, ingress_id, &at).unwrap();
        let mut cfg = crate::config::Config {
            runtime: None,
            dir: dir.path().to_path_buf(),
            bind: "127.0.0.1:0".parse().unwrap(),
            host: "localhost".into(),
            web: None,
            inbox_timeout: Duration::from_secs(60),
        };
        let bridge = crate::bridge::Runtime::new(&mut cfg);
        let upgrade = crate::upgrade::Upgrade::new(&cfg);
        let app = Arc::new(crate::Context {
            db: Mutex::new(db),
            bus: broadcast::channel(64).0,
            operations: Default::default(),
            prompts: Default::default(),
            inbox: Default::default(),
            bridge,
            browser: Default::default(),
            gui: Default::default(),
            upgrade,
            quota: Arc::new(crate::routes::dashboard::quota::QuotaCache::new(false)),
            read_limit: Default::default(),
            config: cfg,
        });
        Fixture {
            _dir: dir,
            app,
            channel_id,
            group_id,
            agent_id,
            lease_id,
            ingress_id,
            base,
        }
    }

    fn add_turn(db: &Store, f: &Fixture, state: TurnState) {
        let turn: Turn = serde_json::from_value(serde_json::json!({
            "id": TurnId::new(), "group_id": f.group_id, "agent_id": f.agent_id,
            "lease_id": f.lease_id, "template_id": null, "harness": HarnessKind::Codex,
            "model": "test-model", "state": state, "origin": TurnOrigin::Human,
            "usage": {"input": 0, "output": 0, "cached": 0, "total": 0}, "started_at": f.base.format(&Rfc3339).unwrap(), "ended_at": null,
        }))
        .unwrap();
        db.create_turn(&turn).unwrap();
    }

    async fn live_of(f: &Fixture) -> LiveStatus {
        let db = f.app.db.lock().await;
        workshop_store::channel::live::get_live_status(&db, f.ingress_id)
            .unwrap()
            .unwrap()
    }

    async fn deliveries(f: &Fixture) -> Vec<workshop_core::ChannelDelivery> {
        let db = f.app.db.lock().await;
        db.list_channel_deliveries_including_ephemeral(Some(f.channel_id))
            .unwrap()
    }

    async fn posts(f: &Fixture) -> Vec<workshop_core::Post> {
        f.app.db.lock().await.list_posts(f.group_id, 0).unwrap()
    }

    #[tokio::test]
    async fn active_work_keepalive_sequence_and_cap() {
        let f = setup();
        add_turn(&*f.app.db.lock().await, &f, TurnState::Streaming);
        tick_at(&f.app, f.base + time::Duration::seconds(59)).await;
        assert_eq!(live_of(&f).await.stages.len(), 1);
        assert!(deliveries(&f).await.is_empty());
        tick_at(&f.app, f.base + time::Duration::seconds(60)).await;
        assert_eq!(keepalive_count(&live_of(&f).await), 1);
        let del = deliveries(&f).await;
        assert_eq!(del.len(), 1);
        assert_eq!(del[0].delivery_kind, DeliveryKind::EphemeralStatus);
        assert!(del[0].idempotency_key.ends_with(":keepalive:1"));
        tick_at(&f.app, f.base + time::Duration::seconds(120)).await;
        assert_eq!(keepalive_count(&live_of(&f).await), 2);
        tick_at(&f.app, f.base + time::Duration::seconds(180)).await;
        assert_eq!(keepalive_count(&live_of(&f).await), 2);
        assert_eq!(deliveries(&f).await.len(), 2);
    }

    #[tokio::test]
    async fn failed_turn_triggers_single_fallback_and_alert() {
        let f = setup();
        add_turn(&*f.app.db.lock().await, &f, TurnState::Failed);
        tick_at(&f.app, f.base + time::Duration::seconds(180)).await;
        assert!(has_fallback(&live_of(&f).await));
        let (del, ps) = (deliveries(&f).await, posts(&f).await);
        assert_eq!(del.len(), 1);
        assert_eq!(del[0].delivery_kind, DeliveryKind::EphemeralStatus);
        assert!(del[0].idempotency_key.ends_with(":fallback"));
        assert_eq!(ps.len(), 1);
        assert_eq!(ps[0].system_event.as_deref(), Some("channel_alert"));
        assert!(ps[0].woke_agent_ids.contains(&f.agent_id));
        tick_at(&f.app, f.base + time::Duration::seconds(240)).await;
        assert_eq!(deliveries(&f).await.len(), 1);
        assert_eq!(posts(&f).await.len(), 1);
    }

    #[tokio::test]
    async fn pending_interaction_exempts_idle_card() {
        let f = setup();
        let at = f.base.format(&Rfc3339).unwrap();
        let expires = (f.base + time::Duration::seconds(600))
            .format(&Rfc3339)
            .unwrap();
        let item: Interaction = serde_json::from_value(serde_json::json!({
            "id": InteractionId::new(), "source_group_id": f.group_id,
            "source_agent_id": f.agent_id, "task_id": null, "material_id": null,
            "target": InteractionTarget::Operator, "holder_group_id": null,
            "route": InteractionRoute::Escalate, "priority": InteractionPriority::Normal,
            "title": "Approve", "facts": [], "schema": {}, "ttl_secs": 600,
            "expires_at": expires, "on_timeout": TimeoutPolicy::Escalate, "action": null,
            "status": InteractionStatus::Pending, "redacted_payload": null,
            "note": null, "resolved_by": null, "created_at": at, "updated_at": at,
        }))
        .unwrap();
        f.app.db.lock().await.create_interaction(&item).unwrap();
        tick_at(&f.app, f.base + time::Duration::seconds(180)).await;
        assert!(!has_fallback(&live_of(&f).await));
        assert!(deliveries(&f).await.is_empty());
        assert!(posts(&f).await.is_empty());
    }
}
