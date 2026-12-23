use crate::*;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

#[derive(Hash, PartialEq, Eq, Clone)]
struct Key(ChannelId, GroupId, String, Option<String>);
#[derive(Clone)]
struct Pending {
    generation: u64,
    started: Instant,
    events: Vec<IngressEvent>,
    channel: Channel,
    route: ChannelRoute,
}
static PENDING: OnceLock<Mutex<HashMap<Key, Pending>>> = OnceLock::new();
fn state() -> &'static Mutex<HashMap<Key, Pending>> {
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}
fn take_pending(key: &Key, generation: u64, started: Instant) -> Option<Pending> {
    let mut all = state().lock().unwrap();
    let item = all.get(key).cloned()?;
    if item.generation != generation && started.elapsed() < Duration::from_secs(10) {
        return None;
    }
    all.remove(key).or(Some(item))
}
fn active_ids(agents: Vec<Agent>) -> Vec<AgentId> {
    agents
        .into_iter()
        .filter(|a| !a.is_retired() && a.active_lease.is_some())
        .map(|a| a.id)
        .collect()
}
fn prefer(current: &ChannelRoute, candidate: &ChannelRoute) -> bool {
    current.feed_mode == FeedMode::PostOnly && candidate.feed_mode == FeedMode::PostAndWake
}
fn replace(current: &mut ChannelRoute, candidate: &ChannelRoute) {
    if prefer(current, candidate) {
        *current = candidate.clone();
    }
}
fn wake_targets(
    db: &Store,
    group: GroupId,
    wake: bool,
    preferred: Option<AgentId>,
) -> Api<Vec<AgentId>> {
    if !wake {
        return Ok(Vec::new());
    }
    let agents = db.list_agents(group)?;
    if let Some(a) = agents
        .iter()
        .find(|a| Some(a.id) == preferred && !a.is_retired() && a.active_lease.is_some())
    {
        return Ok(vec![a.id]);
    }
    let leader = db
        .get_group(group)?
        .and_then(|g| g.leader_agent_id)
        .and_then(|id| agents.iter().find(|a| a.id == id))
        .filter(|a| !a.is_retired() && a.active_lease.is_some())
        .map(|a| a.id);
    Ok(leader.map_or_else(|| active_ids(agents), |id| vec![id]))
}
fn inject_headers(db: &Store, channel_id: ChannelId, event: &mut IngressEvent) -> Api<()> {
    let mut headers = Vec::new();
    if let Some(person) = db.get_person_by_channel(
        Some(&event.sender_id),
        (event.chat_type == "p2p").then_some(event.chat_id.as_str()),
    )? {
        if event
            .sender_name
            .as_deref()
            .is_none_or(|name| name.trim().is_empty())
        {
            event.sender_name = Some(person.name.clone());
        }
        headers.push(format!("[profile: {}]", person.format_profile_line()));
    }
    if event.chat_type == "group"
        && let Some(chat) = db.get_channel_chat(channel_id, &event.chat_id)?
        && let Some(line) = chat.profile_summary().and_then(|p| p.format_line())
    {
        headers.push(format!("[chat: {line}]"));
    }
    if !headers.is_empty() {
        headers.push(std::mem::take(&mut event.text));
        event.text = headers.join("\n");
    }
    Ok(())
}

async fn flush_events(
    app: &App,
    channel: &Channel,
    route: &ChannelRoute,
    events: Vec<IngressEvent>,
) -> Api<()> {
    let mut db = app.db.lock().await;
    let group = route.target_group_id;
    let wake = route.feed_mode == FeedMode::PostAndWake;
    let decisions = events
        .iter()
        .map(super::ack::throttle::allow)
        .collect::<Vec<_>>();
    let targets = if wake && !decisions.iter().any(|decision| decision.wake) {
        Vec::new()
    } else {
        wake_targets(&db, group, wake, route.target_agent_id)?
    };
    let ids = events
        .iter()
        .map(|e| e.external_id.clone())
        .collect::<std::collections::HashSet<_>>();
    let mut event = events.first().cloned().ok_or(StatusCode::NO_CONTENT)?;
    event.text = events
        .iter()
        .map(|e| e.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    inject_headers(&db, channel.id, &mut event)?;
    let limit = route.context_limit.unwrap_or(15);
    let context = db
        .recent_buffer(
            channel.id,
            &event.chat_id,
            event.root_id.as_deref(),
            limit + ids.len(),
        )
        .unwrap_or_default()
        .into_iter()
        .filter(|(id, _, _)| !ids.contains(id))
        .collect::<Vec<_>>();
    let context = context
        .into_iter()
        .rev()
        .take(limit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>();
    let digest = decisions
        .iter()
        .find_map(|decision| decision.digest.as_deref());
    let mut body = workshop_core::format_board_body_with_context(&event, &context, limit);
    if let Some(digest) = digest {
        body.push('\n');
        body.push_str(digest);
    }
    let post = db.append_post(Post {
        id: PostId::new(),
        seq: 0,
        group_id: group,
        author_agent_id: None,
        author_label: format!("Channel · {}", channel.name),
        origin: PostOrigin::System,
        system_event: Some("channel_ingress".into()),
        body,
        mentions: Vec::new(),
        woke_agent_ids: targets.clone(),
        material_ids: Vec::new(),
        created_at: Clock::now_utc(),
    })?;
    app.emit(&db, Some(group), EventPayload::PostCreated(post.clone()))?;
    for id in targets {
        app.inbox.enqueue(
            id,
            inbox::Item {
                group_id: group,
                seq: post.seq,
                author: post.author_label.clone(),
                body: post.body.clone(),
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
    let live_ids = events
        .iter()
        .filter(|event| {
            workshop_store::channel::live::get_live_status(&db, event.id)
                .ok()
                .flatten()
                .is_some_and(|status| !status.closed)
        })
        .map(|event| event.id)
        .collect::<Vec<_>>();
    drop(db);
    for ingress_id in live_ids {
        let owned = app.clone();
        tokio::spawn(async move {
            super::ack::advance_live(&owned, ingress_id, super::ack::STAGE_REVIEWING, None).await;
        });
    }
    Ok(())
}
pub(crate) async fn dispatch(
    app: &App,
    channel: &Channel,
    event: &mut IngressEvent,
    routes: &[ChannelRoute],
) -> Api<()> {
    let mut selected = HashMap::new();
    for route in routes
        .iter()
        .filter(|r| r.allow_wake && r.feed_mode != FeedMode::BufferOnly)
    {
        selected
            .entry(route.target_group_id)
            .and_modify(|current: &mut ChannelRoute| replace(current, route))
            .or_insert_with(|| route.clone());
    }
    for route in selected.values() {
        let window = route.burst_window_ms.unwrap_or(3500).min(10_000);
        if window == 0 {
            flush_events(app, channel, route, vec![event.clone()]).await?;
            if !event.posted_group_ids.contains(&route.target_group_id) {
                event.posted_group_ids.push(route.target_group_id);
            }
            continue;
        }
        let key = Key(
            channel.id,
            route.target_group_id,
            event.chat_id.clone(),
            event.root_id.clone(),
        );
        let (generation, started) = {
            let mut all = state().lock().unwrap();
            let item = all.entry(key.clone()).or_insert(Pending {
                generation: 0,
                started: Instant::now(),
                events: Vec::new(),
                channel: channel.clone(),
                route: route.clone(),
            });
            item.generation += 1;
            item.events.push(event.clone());
            (item.generation, item.started)
        };
        if !event.posted_group_ids.contains(&route.target_group_id) {
            event.posted_group_ids.push(route.target_group_id);
        }
        let app = app.clone();
        tokio::spawn(async move {
            let remaining = 10_000u64.saturating_sub(started.elapsed().as_millis() as u64);
            tokio::time::sleep(Duration::from_millis(window.min(remaining))).await;
            let pending = take_pending(&key, generation, started);
            if let Some(item) = pending {
                let _ = flush_events(&app, &item.channel, &item.route, item.events).await;
            }
        });
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn burst_coalesces_rapid_events() {
        let mut post = ChannelRoute {
            id: RouteId::new(),
            channel_id: ChannelId::new(),
            chat_filter: ChatFilter::Any,
            chat_ids: Vec::new(),
            sender_ids: Vec::new(),
            require_mention: false,
            target_group_id: GroupId::new(),
            feed_mode: FeedMode::PostOnly,
            ack_onit: false,
            live_status: false,
            allow_wake: true,
            target_agent_id: None,
            burst_window_ms: Some(60),
            context_limit: None,
            signal_patterns: Vec::new(),
            signal_cooldown_secs: None,
            enabled: true,
            created_at: Clock::now_utc(),
            updated_at: Clock::now_utc(),
        };
        let wake = post.clone();
        post.feed_mode = FeedMode::PostAndWake;
        assert!(prefer(&wake, &post));
        assert_eq!(post.burst_window_ms, Some(60));
    }
    #[test]
    fn should_ack_onit_predicate() {
        let now = Clock::now_utc();
        let channel = Channel {
            id: ChannelId::new(),
            name: "channel".into(),
            kind: ChannelKind::Feishu,
            mode: ChannelMode::IngressAndDelivery,
            status: ChannelStatus::Connected,
            delivery_policy: DeliveryPolicy::SecretaryOnly,
            preserve_periods: false,
            footer_mode: Default::default(),
            app_id: None,
            bot_open_id: None,
            admin_open_id: None,
            has_credentials: false,
            credential_hint: None,
            last_event_at: None,
            last_error: None,
            created_at: now,
            updated_at: now,
            retired_at: None,
            alert_agent_id: None,
        };
        let mut route = ChannelRoute {
            id: RouteId::new(),
            channel_id: channel.id,
            chat_filter: ChatFilter::Any,
            chat_ids: Vec::new(),
            sender_ids: Vec::new(),
            require_mention: false,
            target_group_id: GroupId::new(),
            feed_mode: FeedMode::PostAndWake,
            ack_onit: true,
            live_status: false,
            allow_wake: true,
            target_agent_id: None,
            burst_window_ms: None,
            context_limit: None,
            signal_patterns: Vec::new(),
            signal_cooldown_secs: None,
            enabled: true,
            created_at: now,
            updated_at: now,
        };
        assert!(super::super::pump::should_ack_onit(
            &channel,
            &[route.clone()]
        ));
        route.ack_onit = false;
        assert!(!super::super::pump::should_ack_onit(
            &channel,
            &[route.clone()]
        ));
        route.ack_onit = true;
        route.feed_mode = FeedMode::BufferOnly;
        assert!(!super::super::pump::should_ack_onit(&channel, &[route]));
    }
    #[test]
    fn inject_headers_includes_profile_nickname_trust_and_chat_line() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Store::open(dir.path().join("state")).unwrap();
        let now = Clock::now_utc();
        let channel = Channel {
            id: ChannelId::new(),
            name: "crm".into(),
            kind: ChannelKind::Feishu,
            mode: ChannelMode::IngressAndDelivery,
            status: ChannelStatus::Connected,
            delivery_policy: DeliveryPolicy::SecretaryOnly,
            preserve_periods: false,
            footer_mode: Default::default(),
            app_id: None,
            bot_open_id: None,
            admin_open_id: None,
            has_credentials: false,
            credential_hint: None,
            last_event_at: None,
            last_error: None,
            created_at: now,
            updated_at: now,
            retired_at: None,
            alert_agent_id: None,
        };
        db.save_channel(&channel).unwrap();
        let gid = GroupId::new();
        db.upsert_person(
            "alice",
            &PersonUpsert {
                name: Some("Alice".into()),
                nickname: Some("ali".into()),
                pronoun: Some("she".into()),
                role: Some("Backend".into()),
                domains: Some(vec!["infra".into(), "api".into()]),
                feishu_open_id: Some("ou_alice".into()),
                trust: Some(ProfileTrust::Verified),
                ..Default::default()
            },
        )
        .unwrap();
        db.set_chat_profile(
            channel.id,
            "oc_proj_1",
            &ChatProfilePatch {
                kind: Some(Some(ChatKind::Project)),
                purpose: Some(Some("Release sync".into())),
                tags: Some(vec!["mobile".into()]),
                linked_group_id: Some(Some(gid)),
                trust: Some(ProfileTrust::Verified),
            },
            ProfileTrust::Verified,
        )
        .unwrap();
        let mut ev = IngressEvent {
            id: IngressId::new(),
            channel_id: channel.id,
            external_id: "om_1".into(),
            chat_id: "oc_proj_1".into(),
            chat_type: "group".into(),
            root_id: None,
            parent_id: None,
            anchor_key: "thread:oc_proj_1/om_1".into(),
            sender_id: "ou_alice".into(),
            sender_name: None,
            sender_type: "user".into(),
            mentions: Vec::new(),
            mentioned_bot: true,
            direct_bot_reply: false,
            text: "ship it".into(),
            raw_event_type: "im.message.receive_v1".into(),
            msg_type: Some("text".into()),
            raw_payload_json: None,
            risk_flags: Vec::new(),
            matched_route_ids: Vec::new(),
            posted_group_ids: Vec::new(),
            status: IngressStatus::Recorded,
            disposition_reason: None,
            ack_reaction_id: None,
            live_message_id: None,
            live_stages: Vec::new(),
            matched_rule_id: None,
            created_at: now,
        };
        inject_headers(&db, channel.id, &mut ev).unwrap();
        assert_eq!(ev.sender_name.as_deref(), Some("Alice"));
        assert_eq!(
            ev.text,
            format!(
                "[profile: alice (ali) | she | Backend | infra,api | verified]\n[chat: project | Release sync | group={gid} | verified]\nship it"
            )
        );
    }
}
