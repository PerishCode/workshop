use crate::{App, Clock, EventPayload, Store, inbox};
use std::collections::HashSet;
use workshop_core::{
    Agent, AgentId, ChannelId, Dispatch, DispatchId, DispatchStatus, GroupId, IngressId,
    InteractionId, ItemLane, Post, PostId, PostOrigin, Turn,
};

#[derive(Clone, Debug)]
pub(crate) struct CallbackItem {
    pub dispatch_id: DispatchId,
    pub ingress_id: IngressId,
    pub interaction_id: Option<InteractionId>,
}

fn is_active_leased(agent: &Agent) -> bool {
    !agent.is_retired() && agent.active_lease.is_some()
}

pub(crate) fn resolve_envoy(
    db: &Store,
    channel_id: ChannelId,
    ingress_id: Option<IngressId>,
) -> Option<(GroupId, AgentId)> {
    let channel = db.get_channel(channel_id).ok().flatten()?;
    if let Some(alert_id) = channel.alert_agent_id
        && let Ok(Some(agent)) = db.get_agent(alert_id)
        && is_active_leased(&agent)
    {
        return Some((agent.group_id, agent.id));
    }
    let routes = db
        .list_channel_routes(Some(channel_id))
        .ok()
        .unwrap_or_default();
    let matched = ingress_id
        .and_then(|iid| db.get_ingress(iid).ok().flatten())
        .map(|ev| ev.matched_route_ids)
        .unwrap_or_default();
    let routed = routes
        .iter()
        .filter(|r| matched.is_empty() || matched.contains(&r.id))
        .find_map(|r| {
            let aid = r.target_agent_id?;
            let agent = db.get_agent(aid).ok().flatten()?;
            is_active_leased(&agent).then_some((agent.group_id, agent.id))
        });
    if routed.is_some() {
        return routed;
    }
    let sec_group = db.get_secretary_config().ok()?.group_id?;
    let leader_id = db.get_group(sec_group).ok().flatten()?.leader_agent_id?;
    let leader = db.get_agent(leader_id).ok().flatten()?;
    is_active_leased(&leader).then_some((sec_group, leader.id))
}

fn resolve_channel_id(db: &Store, ingress_id: IngressId) -> Option<ChannelId> {
    if let Ok(Some(live)) = workshop_store::channel::live::get_live_status(db, ingress_id) {
        return Some(live.channel_id);
    }
    db.get_ingress(ingress_id)
        .ok()
        .flatten()
        .map(|event| event.channel_id)
}

pub(crate) fn has_open_siblings(
    db: &Store,
    target_group_id: GroupId,
    dispatch_id: Option<DispatchId>,
) -> bool {
    let items = db.list_items(target_group_id).unwrap_or_default();
    let tagged = dispatch_id.is_some_and(|did| items.iter().any(|i| i.dispatch_id == Some(did)));
    let open_item = items.iter().any(|i| {
        i.lane != ItemLane::Done
            && (!tagged || dispatch_id.is_none_or(|d| i.dispatch_id == Some(d)))
    });
    if open_item {
        return true;
    }
    let Some(did) = dispatch_id else {
        return false;
    };
    let Some(ingress_id) = db
        .get_dispatch(did)
        .ok()
        .flatten()
        .and_then(|d| d.source_ingress_id)
    else {
        return false;
    };
    db.list_dispatches_for_ingress(ingress_id)
        .unwrap_or_default()
        .into_iter()
        .any(|d| d.id != did && d.status == DispatchStatus::Delivered && d.completed_at.is_none())
}

pub(crate) fn should_wake_kind(
    db: &Store,
    kind: &str,
    target_group_id: GroupId,
    dispatch_id: Option<DispatchId>,
) -> bool {
    match kind {
        "dispatched" | "progress" => false,
        "item_done" | "item_integrated" => !has_open_siblings(db, target_group_id, dispatch_id),
        _ => true,
    }
}

pub(crate) fn is_channel_wake(turn: &Turn) -> bool {
    let label = turn.source_label.as_deref().unwrap_or("");
    label.contains("Ingress Callback")
        || turn.prompt.contains("[Ingress Callback ")
        || turn.prompt.contains("<workshop-ingress")
        || turn.prompt.contains("channel_id=")
}

pub(crate) fn channel_thread(turn: &Turn) -> Option<(ChannelId, String)> {
    let value = |key: &str| {
        let marker = format!("{key}=");
        let raw = turn.prompt.split_once(&marker)?.1;
        if let Some(quoted) = raw.strip_prefix('"') {
            quoted.split_once('"').map(|(value, _)| value.to_string())
        } else {
            raw.split_whitespace().next().map(str::to_string)
        }
    };
    let channel = value("channel_id")?.parse().ok()?;
    let chat = value("chat_id")?;
    Some((channel, chat))
}

fn tool_is_channel_action(tool: &str, detail: &str) -> bool {
    let combined = format!("{tool} {detail}").to_ascii_lowercase();
    const PATTERNS: &[&str] = &[
        "channel reply",
        "channel send",
        "channel draft",
        "channel deliver",
        "channel react",
        "channel intake",
        "secretary dispatch",
        "interact create",
        "interact resolve",
        "interact escalate",
        "interact defer",
        "task create",
        "task assign",
        "task submit",
        "task verify",
    ];
    PATTERNS.iter().any(|p| combined.contains(p))
}

pub(crate) fn classify_channel_wake_action(turn: &Turn) -> Option<bool> {
    if !is_channel_wake(turn) {
        return None;
    }
    Some(
        turn.tools
            .iter()
            .any(|t| tool_is_channel_action(&t.tool, &t.detail)),
    )
}

pub(crate) fn annotate_turn_action(turn: &Turn) {
    let Some(acted) = classify_channel_wake_action(turn) else {
        return;
    };
    crate::bridge::log::log_line(
        "channel",
        &format!(
            "channel_wake_outcome turn_id={} agent_id={} group_id={} action={acted} zero_action={}",
            turn.id, turn.agent_id, turn.group_id, !acted
        ),
    );
    super::throttle::record(turn);
}

fn callback_stage(kind: &str, has_interaction: bool) -> Option<&'static str> {
    if has_interaction || matches!(kind, "blocked" | "decide" | "awaiting_confirm") {
        Some(super::STAGE_AWAITING_CONFIRM)
    } else if kind == "done" {
        Some(super::STAGE_DONE_PENDING_REPLY)
    } else {
        None
    }
}

fn callback_body(kind: &str, channel_id: ChannelId, item: &CallbackItem, summary: &str) -> String {
    let interaction_part = item
        .interaction_id
        .map(|id| format!(" interaction_id={id}"))
        .unwrap_or_default();
    format!(
        "[Ingress Callback kind={kind} channel_id={channel_id} source_ingress_id={} dispatch_id={}{interaction_part}]\n{}",
        item.ingress_id,
        item.dispatch_id,
        summary.trim()
    )
}

pub(crate) async fn on_dispatch_delivered(app: &App, ingress_id: IngressId) {
    let _ = super::advance_live(app, ingress_id, super::STAGE_DISPATCHED, None).await;
}

pub(crate) async fn on_dispatch_callback(
    app: &App,
    items: Vec<CallbackItem>,
    kind: &str,
    summary: &str,
    already_woken: &[AgentId],
) {
    if items.is_empty() {
        return;
    }
    let mut woken_in_batch: HashSet<AgentId> = already_woken.iter().copied().collect();
    let mut to_flush: Vec<AgentId> = Vec::new();
    for item in items {
        if let Some(stage) = callback_stage(kind, item.interaction_id.is_some()) {
            let _ = super::advance_live(app, item.ingress_id, stage, None).await;
        }
        let mut db = app.db.lock().await;
        let Some(channel_id) = resolve_channel_id(&db, item.ingress_id) else {
            continue;
        };
        let resolved = resolve_envoy(&db, channel_id, Some(item.ingress_id));
        let fallback_group = db.get_secretary_config().ok().and_then(|c| c.group_id);
        let Some((group_id, wake_id)) = resolved
            .map(|(gid, aid)| (gid, Some(aid)))
            .or_else(|| fallback_group.map(|gid| (gid, None)))
        else {
            continue;
        };
        let target_group_id = db
            .get_dispatch(item.dispatch_id)
            .ok()
            .flatten()
            .map(|d| d.target_group_id);
        let allow_wake = target_group_id
            .map(|tgid| should_wake_kind(&db, kind, tgid, Some(item.dispatch_id)))
            .unwrap_or(!matches!(kind, "dispatched" | "progress"));
        let wake_target = if allow_wake {
            wake_id.filter(|aid| woken_in_batch.insert(*aid))
        } else {
            None
        };
        let body = callback_body(kind, channel_id, &item, summary);
        let Ok(post) = db.append_post(Post {
            id: PostId::new(),
            seq: 0,
            group_id,
            author_agent_id: None,
            author_label: "Ingress Callback".into(),
            origin: PostOrigin::System,
            system_event: Some("ingress_callback".into()),
            body: body.clone(),
            mentions: Vec::new(),
            woke_agent_ids: wake_target.into_iter().collect(),
            material_ids: Vec::new(),
            created_at: Clock::now_utc(),
        }) else {
            continue;
        };
        let _ = app.emit(&db, Some(group_id), EventPayload::PostCreated(post.clone()));
        let Some(aid) = wake_target else {
            continue;
        };
        let item = inbox::Item {
            group_id,
            seq: post.seq,
            author: post.author_label,
            body,
            queued_at: std::time::Instant::now(),
            task: None,
        };
        app.inbox.enqueue(aid, item, Vec::new());
        to_flush.push(aid);
    }
    for aid in to_flush {
        let owned = app.clone();
        tokio::spawn(async move {
            inbox::flush(&owned, aid).await;
        });
    }
}

pub(crate) fn select_callbacks(
    open: &[Dispatch],
    explicit_dispatch_id: Option<DispatchId>,
    interaction_id: Option<InteractionId>,
    group_id: GroupId,
    kind: &str,
) -> Vec<CallbackItem> {
    let candidates: Vec<&Dispatch> = open
        .iter()
        .filter(|d| d.source_ingress_id.is_some())
        .collect();
    if let Some(did) = explicit_dispatch_id {
        return candidates
            .into_iter()
            .filter(|d| d.id == did)
            .filter_map(|d| callback_from_dispatch(d, interaction_id))
            .collect();
    }
    if candidates.len() == 1 {
        return callback_from_dispatch(candidates[0], interaction_id)
            .into_iter()
            .collect();
    }
    if candidates.len() > 1 {
        crate::bridge::log::log_line(
            "channel",
            &format!(
                "skip ambiguous ingress callback kind={kind} group_id={group_id} candidates={}",
                candidates.len()
            ),
        );
    }
    Vec::new()
}

pub(crate) async fn on_hierarchical_interaction(
    app: &App,
    source_group_id: GroupId,
    interaction_id: InteractionId,
    dispatch_id: Option<DispatchId>,
    title: &str,
    already_woken: Option<AgentId>,
) {
    let items: Vec<CallbackItem> = {
        let db = app.db.lock().await;
        let open: Vec<Dispatch> = db
            .list_dispatches(Some(DispatchStatus::Delivered), Some(source_group_id), 200)
            .unwrap_or_default()
            .into_iter()
            .filter(|d| d.completed_at.is_none())
            .collect();
        select_callbacks(
            &open,
            dispatch_id,
            Some(interaction_id),
            source_group_id,
            "awaiting_confirm",
        )
    };
    if items.is_empty() {
        return;
    }
    let woken: Vec<AgentId> = already_woken.into_iter().collect();
    on_dispatch_callback(app, items, "awaiting_confirm", title, &woken).await;
}

fn callback_from_dispatch(
    d: &Dispatch,
    interaction_id: Option<InteractionId>,
) -> Option<CallbackItem> {
    Some(CallbackItem {
        dispatch_id: d.id,
        ingress_id: d.source_ingress_id?,
        interaction_id,
    })
}
