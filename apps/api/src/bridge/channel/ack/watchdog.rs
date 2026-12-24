use crate::{App, bridge::channel::im};
use std::{collections::HashSet, time::Duration};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::sync::watch;
use workshop_channel::DeliveryAction;
use workshop_core::{
    AgentId, AlertKind, AlertSeverity, Channel, DeliveryKind, DispatchStatus, GroupId,
    IngressEvent, IngressStatus, InteractionStatus, LiveStageEntry, TurnState,
};
use workshop_store::{Store, channel::live::LiveStatus};

pub(crate) const POLL_INTERVAL: Duration = Duration::from_secs(15);
pub(crate) const KEEPALIVE_SECS: i64 = 60;
pub(crate) const FALLBACK_SECS: i64 = 180;
pub(crate) const MAX_STALL_SECS: i64 = 300;
pub(crate) const ORPHAN_GRACE_SECS: i64 = 15;
pub(crate) const MAX_KEEPALIVES: usize = 2;
pub(crate) const KEEPALIVE_STATE: &str = "keepalive";
pub(crate) const FALLBACK_STATE: &str = "fallback";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    None,
    CloseOrphan,
    Keepalive { count: usize, subtitle: String },
    Fallback { subtitle: String },
}

pub(crate) struct EvalInput<'a> {
    pub status: &'a LiveStatus,
    pub active_work: bool,
    pub pending_interaction: bool,
    pub now: OffsetDateTime,
}

fn is_terminal(status: &LiveStatus) -> bool {
    status.closed || status.stages.last().is_some_and(|s| s.state == "done")
}

pub(crate) fn has_fallback(status: &LiveStatus) -> bool {
    status.stages.iter().any(|s| s.state == FALLBACK_STATE)
}

pub(crate) fn keepalive_count(status: &LiveStatus) -> usize {
    status
        .stages
        .iter()
        .filter(|s| s.state == KEEPALIVE_STATE)
        .count()
}

fn is_non_waking_status(status: IngressStatus) -> bool {
    !matches!(status, IngressStatus::Woke | IngressStatus::Recorded)
}

fn is_orphan(ingress: Option<&IngressEvent>, now: OffsetDateTime) -> bool {
    let Some(event) = ingress else {
        return true;
    };
    if is_non_waking_status(event.status) {
        return true;
    }
    event.posted_group_ids.is_empty()
        && (now - event.created_at).whole_seconds() >= ORPHAN_GRACE_SECS
}

fn stall_since(status: &LiveStatus) -> Option<OffsetDateTime> {
    status
        .stages
        .iter()
        .rev()
        .find(|s| s.state != KEEPALIVE_STATE)
        .and_then(|s| OffsetDateTime::parse(&s.at, &Rfc3339).ok())
}

fn fallback_decision(now: OffsetDateTime) -> Decision {
    let clock = super::local_hm(now);
    let subtitle = format!("处理耗时较长，完成后将第一时间回复 · {clock}");
    Decision::Fallback { subtitle }
}

pub(crate) fn evaluate(input: EvalInput<'_>) -> Decision {
    if is_terminal(input.status) || has_fallback(input.status) {
        return Decision::None;
    }
    let Ok(updated_at) = OffsetDateTime::parse(&input.status.updated_at, &Rfc3339) else {
        return Decision::None;
    };
    let elapsed = (input.now - updated_at).whole_seconds();
    let stall_age = stall_since(input.status)
        .map(|ts| (input.now - ts).whole_seconds())
        .unwrap_or(elapsed);
    if !input.pending_interaction && stall_age >= MAX_STALL_SECS {
        return fallback_decision(input.now);
    }
    let count = keepalive_count(input.status);
    if input.active_work && count < MAX_KEEPALIVES && elapsed >= KEEPALIVE_SECS {
        let next = count + 1;
        let clock = super::local_hm(input.now);
        let subtitle = format!("仍在核查中 · 已耗时 {next}m · {clock}");
        return Decision::Keepalive {
            count: next,
            subtitle,
        };
    }
    if input.pending_interaction {
        return Decision::None;
    }
    if elapsed >= FALLBACK_SECS {
        return fallback_decision(input.now);
    }
    Decision::None
}

fn is_active_turn(state: TurnState) -> bool {
    matches!(
        state,
        TurnState::Queued | TurnState::Accepted | TurnState::Started | TurnState::Streaming
    )
}

fn group_has_active_turn(db: &Store, group_id: GroupId) -> bool {
    db.list_turns(Some(group_id))
        .unwrap_or_default()
        .iter()
        .any(|t| is_active_turn(t.state))
}

fn handler_agents(db: &Store, channel: &Channel, ingress: Option<&IngressEvent>) -> Vec<AgentId> {
    let matched = ingress
        .map(|ev| ev.matched_route_ids.as_slice())
        .unwrap_or(&[]);
    let mut agents = Vec::new();
    if !matched.is_empty() {
        for route in db.list_channel_routes(Some(channel.id)).unwrap_or_default() {
            if route.allow_wake
                && matched.contains(&route.id)
                && let Some(agent_id) = route.target_agent_id
                && !agents.contains(&agent_id)
            {
                agents.push(agent_id);
            }
        }
    }
    if agents.is_empty()
        && let Some(agent_id) = channel.alert_agent_id
    {
        agents.push(agent_id);
    }
    agents
}

fn handler_has_active_turn(db: &Store, agents: &[AgentId]) -> bool {
    if agents.is_empty() {
        return false;
    }
    let mut groups: Vec<GroupId> = Vec::new();
    for agent_id in agents {
        if let Some(agent) = db.get_agent(*agent_id).ok().flatten()
            && !groups.contains(&agent.group_id)
        {
            groups.push(agent.group_id);
        }
    }
    groups.into_iter().any(|group_id| {
        db.list_turns(Some(group_id))
            .unwrap_or_default()
            .iter()
            .any(|t| agents.contains(&t.agent_id) && is_active_turn(t.state))
    })
}

fn linked_state(
    db: &Store,
    status: &LiveStatus,
    channel: &Channel,
    ingress: Option<&IngressEvent>,
) -> (bool, bool) {
    let mut dispatch_groups: Vec<GroupId> = Vec::new();
    let mut active_work = false;
    for dispatch in db
        .list_dispatches_for_ingress(status.ingress_id)
        .unwrap_or_default()
    {
        if !dispatch_groups.contains(&dispatch.target_group_id) {
            dispatch_groups.push(dispatch.target_group_id);
        }
        if dispatch.status == DispatchStatus::Queued
            || (dispatch.status == DispatchStatus::Delivered && dispatch.completed_at.is_none())
        {
            active_work = true;
        }
    }
    if !active_work {
        active_work = dispatch_groups
            .iter()
            .any(|group_id| group_has_active_turn(db, *group_id));
    }
    if !active_work {
        let agents = handler_agents(db, channel, ingress);
        active_work = handler_has_active_turn(db, &agents);
    }
    let mut interaction_groups = dispatch_groups;
    if let Some(group_id) = status.group_id
        && !interaction_groups.contains(&group_id)
    {
        interaction_groups.push(group_id);
    }
    let pending = interaction_groups.into_iter().any(|group_id| {
        !db.list_interactions(Some(InteractionStatus::Pending), None, Some(group_id), 50)
            .unwrap_or_default()
            .is_empty()
    });
    (active_work, pending)
}

fn card_state(state: &str) -> &str {
    match state {
        KEEPALIVE_STATE => "active",
        FALLBACK_STATE => "failed",
        other => other,
    }
}

pub(crate) fn render_status_card(
    current: &str,
    stages: &[LiveStageEntry],
    fallback: bool,
    now: OffsetDateTime,
) -> serde_json::Value {
    let mapped: Vec<LiveStageEntry> = stages
        .iter()
        .map(|s| LiveStageEntry {
            label: s.label.clone(),
            state: card_state(&s.state).into(),
            at: s.at.clone(),
            detail: s.detail.clone(),
            eta: s.eta.clone(),
        })
        .collect();
    let mut card = super::status_card_with_meta(current, &mapped, None, None, now);
    if fallback && let Some(header) = card.get_mut("header").and_then(|v| v.as_object_mut()) {
        header.insert("template".into(), serde_json::json!("orange"));
    }
    card
}

fn sync_live_rows(
    db: &Store,
    status: &LiveStatus,
    rows: &[LiveStatus],
    subtitle: &str,
    state: &str,
    at: &str,
) {
    for row in rows {
        if row.ingress_id != status.ingress_id {
            let _ = workshop_store::channel::live::append_live_stage_at(
                db,
                row.ingress_id,
                subtitle,
                None,
                state,
                at,
            );
        }
    }
}

async fn apply_decision(
    app: &App,
    channel: &Channel,
    status: &LiveStatus,
    decision: Decision,
    now: OffsetDateTime,
) {
    let (state, subtitle, key, fallback) = match decision {
        Decision::None => return,
        Decision::CloseOrphan => {
            let db = app.db.lock().await;
            let _ = workshop_store::channel::live::close_live_statuses_by_message_id(
                &db,
                status.channel_id,
                &status.message_id,
            );
            return;
        }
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
    let at = now.format(&Rfc3339).unwrap_or_default();
    let next = {
        let db = app.db.lock().await;
        let Ok(Some(cur)) = workshop_store::channel::live::get_live_status(&db, status.ingress_id)
        else {
            return;
        };
        if is_terminal(&cur) || has_fallback(&cur) {
            return;
        }
        let updated = workshop_store::channel::live::append_live_stage_at(
            &db,
            status.ingress_id,
            &subtitle,
            None,
            state,
            &at,
        )
        .ok()
        .flatten();
        if fallback && updated.is_some() {
            let _ = workshop_store::channel::live::close_live_statuses_by_message_id(
                &db,
                status.channel_id,
                &status.message_id,
            );
        } else if updated.is_some() {
            let rows = workshop_store::channel::live::list_open_live_statuses_by_message_id(
                &db,
                status.channel_id,
                &status.message_id,
            )
            .unwrap_or_default();
            sync_live_rows(&db, status, &rows, &subtitle, state, &at);
        }
        updated
    };
    let Some(updated) = next else { return };
    let action = DeliveryAction::PatchCard {
        message_id: updated.message_id.clone(),
        card: if fallback {
            super::live::headless_micro_card("处理耗时较长，完成后将第一时间回复", 1, now)
        } else {
            super::live::text_card(&format!("<font color='grey'>⏳ {subtitle}</font>"))
        },
    };
    let _ = im::deliver_kind(app, channel, key, action, DeliveryKind::EphemeralStatus).await;
    if !fallback {
        return;
    }
    let _ = crate::bridge::alert::fire_at(
        app,
        crate::bridge::alert::AlertCandidate {
            kind: AlertKind::ChannelLiveStatusStalled,
            severity: AlertSeverity::High,
            fingerprint: format!(
                "channel_live_status_stalled:{}:{}",
                channel.id, status.ingress_id
            ),
            cooldown_secs: crate::bridge::alert::DEFAULT_COOLDOWN_SECS,
            source_group_id: status.group_id,
            source_agent_id: None,
            subject_id: Some(status.ingress_id.to_string()),
            preferred_agent_id: channel.alert_agent_id,
            summary: format!(
                "Live status card stalled for >= {FALLBACK_SECS}s on {}",
                channel.name
            ),
            suggested_action: "Inspect active handler turn or dispatch progress and send a reply."
                .into(),
            evidence_json: serde_json::json!({
                "channel_id": channel.id,
                "channel_name": channel.name,
                "ingress_id": status.ingress_id,
                "chat_id": status.chat_id,
                "message_id": status.message_id,
                "fallback_secs": FALLBACK_SECS,
            }),
        },
        now,
    )
    .await;
}

pub(crate) fn reconcile_orphans(db: &Store, now: OffsetDateTime) -> usize {
    let open = workshop_store::channel::live::list_open_live_statuses(db).unwrap_or_default();
    let mut closed = 0;
    for status in open {
        let ingress = db.get_ingress(status.ingress_id).ok().flatten();
        if is_orphan(ingress.as_ref(), now)
            && workshop_store::channel::live::close_live_status(db, status.ingress_id)
                .ok()
                .flatten()
                .is_some()
        {
            closed += 1;
        }
    }
    closed
}

fn collect_pending(db: &Store, now: OffsetDateTime) -> Vec<(Channel, LiveStatus, Decision)> {
    let open = workshop_store::channel::live::list_open_live_statuses(db).unwrap_or_default();
    let mut items = Vec::new();
    for status in open {
        let ingress = db.get_ingress(status.ingress_id).ok().flatten();
        let Some(channel) = db.get_channel(status.channel_id).ok().flatten() else {
            if is_orphan(ingress.as_ref(), now) {
                let _ = workshop_store::channel::live::close_live_status(db, status.ingress_id);
            }
            continue;
        };
        if channel.is_retired() {
            continue;
        }
        if is_orphan(ingress.as_ref(), now) {
            items.push((channel, status, Decision::CloseOrphan));
            continue;
        }
        if ingress.as_ref().is_some_and(|ev| {
            ev.status == IngressStatus::Recorded && ev.posted_group_ids.is_empty()
        }) {
            continue;
        }
        let (active_work, pending_interaction) =
            linked_state(db, &status, &channel, ingress.as_ref());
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
    let items = collect_pending(&*app.db.lock().await, now);
    let mut seen = HashSet::new();
    for (channel, status, decision) in items {
        if seen.insert(status.message_id.clone()) {
            apply_decision(app, &channel, &status, decision, now).await;
        }
    }
    crate::bridge::alert::channel::sweep_unreplied_ingress(app, now).await;
}

pub async fn watch(app: App, mut stop: watch::Receiver<bool>) {
    let closed = reconcile_orphans(&*app.db.lock().await, crate::Clock::now_utc());
    if closed > 0 {
        crate::bridge::log::log_line(
            "channel",
            &format!("watchdog startup reconciled {closed} orphan live status rows"),
        );
    }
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
