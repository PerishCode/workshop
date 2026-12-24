use super::{
    Maps, build_maps, bump_severity, canonical, delivery_actor, delivery_chat, delivery_text,
    draft_chat, draft_intent_set, draft_text, format_cursor, latest_stage_label, parse_cursor,
    to_thread_live_status, truncate_preview,
};
use crate::{Result, Store, channel::live};
use std::collections::{HashMap, HashSet};
use time::OffsetDateTime;
use workshop_core::{
    ActorKind, ChannelDelivery, ChannelDraft, ChannelId, ChannelSecurityEvent,
    ChannelSecuritySeverity, IngressEvent, ThreadPage, ThreadSummary,
};

struct Bucket {
    chat_id: String,
    thread_id: Option<String>,
    anchor_key: String,
    last_at: OffsetDateTime,
    inbound_count: u64,
    outbound_count: u64,
    user_actor_count: u64,
    bot_actor_count: u64,
    risk_count: u64,
    security_event_count: u64,
    max_risk_severity: Option<ChannelSecuritySeverity>,
    last_preview: String,
    last_msg_type: Option<String>,
    last_direction: Option<String>,
    inferred_chat_type: Option<String>,
    inferred_peer_id: Option<String>,
    inferred_peer_name: Option<String>,
}

impl Bucket {
    fn new(chat_id: String, at: OffsetDateTime) -> Self {
        Self {
            anchor_key: format!("p2p:{chat_id}"),
            chat_id,
            thread_id: None,
            last_at: at,
            inbound_count: 0,
            outbound_count: 0,
            user_actor_count: 0,
            bot_actor_count: 0,
            risk_count: 0,
            security_event_count: 0,
            max_risk_severity: None,
            last_preview: String::new(),
            last_msg_type: None,
            last_direction: None,
            inferred_chat_type: None,
            inferred_peer_id: None,
            inferred_peer_name: None,
        }
    }

    fn touch(
        &mut self,
        at: OffsetDateTime,
        preview: &str,
        msg_type: Option<String>,
        direction: &str,
        thread_id: Option<String>,
        anchor_key: Option<String>,
    ) {
        if at >= self.last_at {
            self.last_at = at;
            self.last_preview = truncate_preview(preview);
            self.last_msg_type = msg_type;
            self.last_direction = Some(direction.into());
            if thread_id.is_some() {
                self.thread_id = thread_id;
            }
            if let Some(key) = anchor_key {
                self.anchor_key = key;
            }
        }
    }
}

fn push_inbound(
    buckets: &mut HashMap<String, Bucket>,
    ev: &IngressEvent,
    sec_refs: &HashSet<String>,
    maps: &Maps,
) {
    let b = buckets
        .entry(ev.chat_id.clone())
        .or_insert_with(|| Bucket::new(ev.chat_id.clone(), ev.created_at));
    b.inbound_count += 1;
    if !ev.risk_flags.is_empty() && !sec_refs.contains(&ev.id.to_string()) {
        b.risk_count += 1;
        bump_severity(&mut b.max_risk_severity, ChannelSecuritySeverity::Warning);
    }
    if b.inferred_chat_type.is_none() && !ev.chat_type.trim().is_empty() {
        b.inferred_chat_type = Some(ev.chat_type.clone());
    }
    if ev.chat_type == "p2p" && ev.sender_type == "user" && !ev.sender_id.trim().is_empty() {
        if b.inferred_peer_id.is_none() {
            b.inferred_peer_id = Some(ev.sender_id.clone());
        }
        if b.inferred_peer_name.is_none() {
            b.inferred_peer_name = ev
                .sender_name
                .clone()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| maps.identities.get(&ev.sender_id).cloned());
        }
    }
    b.touch(
        ev.created_at,
        &ev.text,
        ev.msg_type.clone(),
        "inbound",
        ev.root_id.clone(),
        Some(ev.anchor_key.clone()),
    );
}

fn infer_outbound_p2p(bucket: &mut Bucket, open_id: Option<String>) {
    let ou = open_id.or_else(|| {
        bucket
            .chat_id
            .starts_with("ou_")
            .then(|| bucket.chat_id.clone())
    });
    if let Some(id) = ou {
        bucket
            .inferred_chat_type
            .get_or_insert_with(|| "p2p".into());
        bucket.inferred_peer_id.get_or_insert(id);
    }
}

fn push_delivery(buckets: &mut HashMap<String, Bucket>, dlv: &ChannelDelivery, maps: &Maps) {
    let Some((chat, thread)) = delivery_chat(dlv, maps) else {
        return;
    };
    let b = buckets
        .entry(chat.clone())
        .or_insert_with(|| Bucket::new(chat, dlv.created_at));
    b.outbound_count += 1;
    infer_outbound_p2p(b, canonical::delivery_open_id(dlv));
    let (actor, _) = delivery_actor(dlv);
    if actor == ActorKind::User {
        b.user_actor_count += 1;
    } else {
        b.bot_actor_count += 1;
    }
    let msg_type = super::str_field(&dlv.data, "msg_type");
    b.touch(
        dlv.created_at,
        &delivery_text(dlv),
        msg_type,
        "outbound",
        thread,
        None,
    );
}

fn push_draft(
    buckets: &mut HashMap<String, Bucket>,
    draft: &ChannelDraft,
    maps: &Maps,
    intents: &HashSet<String>,
) {
    if let Some(id) = draft.delivery_id.as_deref()
        && intents.contains(id)
    {
        return;
    }
    let Some((chat, thread)) = draft_chat(draft, maps) else {
        return;
    };
    let b = buckets
        .entry(chat.clone())
        .or_insert_with(|| Bucket::new(chat, draft.created_at));
    b.outbound_count += 1;
    b.bot_actor_count += 1;
    infer_outbound_p2p(b, canonical::draft_open_id(draft));
    let msg_type = if draft.raw_text {
        "text"
    } else {
        "interactive"
    };
    b.touch(
        draft.created_at,
        &draft_text(draft),
        Some(msg_type.into()),
        "outbound",
        thread,
        None,
    );
}

fn push_security(buckets: &mut HashMap<String, Bucket>, ev: &ChannelSecurityEvent) {
    let Some(chat) = ev.chat_id.as_deref().filter(|s| !s.is_empty()) else {
        return;
    };
    let b = buckets
        .entry(chat.to_string())
        .or_insert_with(|| Bucket::new(chat.to_string(), ev.created_at));
    b.security_event_count += 1;
    b.risk_count += 1;
    bump_severity(&mut b.max_risk_severity, ev.severity);
}

fn open_live_by_chat(lives: &[live::LiveStatus]) -> HashMap<String, String> {
    let mut best: HashMap<String, (&str, Option<String>)> = HashMap::new();
    for item in lives.iter().filter(|s| !s.closed) {
        let stage = latest_stage_label(item);
        match best.get(&item.chat_id) {
            Some((updated, _)) if *updated >= item.updated_at.as_str() => {}
            _ => {
                best.insert(item.chat_id.clone(), (item.updated_at.as_str(), stage));
            }
        }
    }
    best.into_iter()
        .filter_map(|(chat, (_, stage))| stage.map(|s| (chat, s)))
        .collect()
}

fn is_newer_live(candidate: &live::LiveStatus, existing: &live::LiveStatus) -> bool {
    (!candidate.closed, candidate.updated_at.as_str())
        > (!existing.closed, existing.updated_at.as_str())
}

fn latest_live_by_chat(
    lives: &[live::LiveStatus],
) -> HashMap<String, workshop_core::ThreadLiveStatus> {
    let mut best: HashMap<String, &live::LiveStatus> = HashMap::new();
    for item in lives {
        let replace = best
            .get(&item.chat_id)
            .is_none_or(|existing| is_newer_live(item, existing));
        if replace {
            best.insert(item.chat_id.clone(), item);
        }
    }
    best.into_iter()
        .map(|(chat, item)| (chat, to_thread_live_status(item)))
        .collect()
}

fn to_summary(
    b: Bucket,
    maps: &Maps,
    active_live: &HashMap<String, String>,
    live_map: &HashMap<String, workshop_core::ThreadLiveStatus>,
) -> ThreadSummary {
    let cached = maps.chats.get(&b.chat_id);
    let chat_type = cached
        .and_then(|c| c.chat_type.clone())
        .or(b.inferred_chat_type);
    let chat_name = cached.and_then(|c| c.chat_name.clone());
    let peer_open_id = cached.and_then(|c| c.peer_open_id.clone()).or_else(|| {
        (chat_type.as_deref() == Some("p2p"))
            .then_some(b.inferred_peer_id)
            .flatten()
    });
    let peer_profile = peer_open_id
        .as_deref()
        .and_then(|id| maps.people.get(id))
        .or_else(|| {
            (chat_type.as_deref() == Some("p2p"))
                .then(|| maps.people.get(&b.chat_id))
                .flatten()
        })
        .map(|profile| profile.clone());
    let peer_name = cached
        .and_then(|c| c.peer_name.clone())
        .or_else(|| {
            peer_open_id
                .as_deref()
                .and_then(|id| maps.identities.get(id).cloned())
        })
        .or(b.inferred_peer_name)
        .or_else(|| peer_profile.as_ref().map(|profile| profile.name.clone()));
    let display_name = match chat_type.as_deref() {
        Some("p2p") => peer_name.clone(),
        Some("group") => chat_name.clone(),
        _ => None,
    };
    let active_live_stage = active_live.get(&b.chat_id).cloned();
    let live_status = live_map.get(&b.chat_id).cloned();
    let tags = cached.map(|c| c.tags.clone()).unwrap_or_default();
    let chat_profile = cached.and_then(|c| c.profile_summary());
    ThreadSummary {
        chat_id: b.chat_id,
        thread_id: b.thread_id,
        anchor_key: b.anchor_key,
        last_at: b.last_at,
        message_count: b.inbound_count + b.outbound_count,
        inbound_count: b.inbound_count,
        outbound_count: b.outbound_count,
        has_user_actor: b.user_actor_count > 0,
        user_actor_count: b.user_actor_count,
        risk_count: b.risk_count,
        security_event_count: b.security_event_count,
        max_risk_severity: b.max_risk_severity,
        last_preview: b.last_preview,
        last_msg_type: b.last_msg_type,
        last_direction: b.last_direction,
        chat_type,
        display_name,
        chat_name,
        peer_name,
        peer_open_id,
        peer_profile,
        active_live_stage,
        live_status,
        tags,
        chat_profile,
    }
}

impl Store {
    pub fn list_channel_threads(
        &self,
        channel: ChannelId,
        chat_id: Option<&str>,
        limit: u32,
        cursor: Option<&str>,
    ) -> Result<ThreadPage> {
        self.list_channel_threads_for_actor(channel, chat_id, None, limit, cursor)
    }

    pub fn list_channel_threads_for_actor(
        &self,
        channel: ChannelId,
        chat_id: Option<&str>,
        actor: Option<ActorKind>,
        limit: u32,
        cursor: Option<&str>,
    ) -> Result<ThreadPage> {
        self.list_channel_threads_filtered(channel, chat_id, actor, None, None, limit, cursor)
    }

    pub fn list_channel_threads_filtered(
        &self,
        channel: ChannelId,
        chat_id: Option<&str>,
        actor: Option<ActorKind>,
        q: Option<&str>,
        tag: Option<&str>,
        limit: u32,
        cursor: Option<&str>,
    ) -> Result<ThreadPage> {
        self.list_channel_threads_with_type(channel, chat_id, actor, None, q, tag, limit, cursor)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn list_channel_threads_with_type(
        &self,
        channel: ChannelId,
        chat_id: Option<&str>,
        actor: Option<ActorKind>,
        chat_type: Option<&str>,
        q: Option<&str>,
        tag: Option<&str>,
        limit: u32,
        cursor: Option<&str>,
    ) -> Result<ThreadPage> {
        let raw_chat = chat_id.map(str::trim).filter(|s| !s.is_empty());
        let filter_type = chat_type.map(str::trim).filter(|s| !s.is_empty());
        let chats = self.list_channel_chats(channel)?;
        let people = self.list_people(None, None, 1000)?;
        let resolved_chat =
            raw_chat.map(|c| canonical::resolve_query_chat(self, channel, c, &chats, &people));
        let filter_chat = resolved_chat.as_deref();
        let ingress = self.list_ingress_filtered(Some(channel), None, filter_chat, None, 1000)?;
        let lives = live::list_live_statuses_for_channel(self, channel)?;
        let active_live = open_live_by_chat(&lives);
        let live_map = latest_live_by_chat(&lives);
        let identities = self.list_channel_identities(channel)?;
        let maps = build_maps(&ingress, lives, chats, identities, people);
        let deliveries = self.list_channel_deliveries(Some(channel))?;
        let intents = draft_intent_set(&deliveries);
        let drafts = self.list_channel_drafts(channel, None, 1000)?;
        let security = self.list_security_events(channel, filter_chat, 1000)?;
        let sec_refs: HashSet<String> = security
            .iter()
            .filter_map(|ev| ev.source_ref.clone())
            .collect();
        let mut buckets: HashMap<String, Bucket> = HashMap::new();
        for ev in &ingress {
            push_inbound(&mut buckets, ev, &sec_refs, &maps);
        }
        for dlv in &deliveries {
            push_delivery(&mut buckets, dlv, &maps);
        }
        for draft in &drafts {
            push_draft(&mut buckets, draft, &maps, &intents);
        }
        for ev in &security {
            push_security(&mut buckets, ev);
        }
        let mut rows: Vec<ThreadSummary> = buckets
            .into_values()
            .filter(|b| filter_chat.is_none_or(|c| b.chat_id == c))
            .filter(|b| matches_actor_bucket(b, actor))
            .map(|b| to_summary(b, &maps, &active_live, &live_map))
            .filter(|row| super::tags::matches_thread_filter(row, filter_type, q, tag))
            .collect();
        rows.sort_by(|a, b| {
            b.last_at
                .cmp(&a.last_at)
                .then_with(|| a.chat_id.cmp(&b.chat_id))
        });
        if let Some((at, cid)) = parse_cursor(cursor) {
            rows.retain(|r| r.last_at < at || (r.last_at == at && r.chat_id > cid));
        }
        let cap = limit.clamp(1, 200) as usize;
        let has_more = rows.len() > cap;
        rows.truncate(cap);
        let next_cursor = has_more
            .then(|| rows.last().map(|r| format_cursor(r.last_at, &r.chat_id)))
            .flatten();
        Ok(ThreadPage {
            channel_id: channel,
            threads: rows,
            next_cursor,
            has_more,
        })
    }
}

fn matches_actor_bucket(bucket: &Bucket, actor: Option<ActorKind>) -> bool {
    match actor {
        None => true,
        Some(ActorKind::User) => bucket.user_actor_count > 0,
        Some(ActorKind::Bot) => bucket.bot_actor_count > 0,
    }
}
