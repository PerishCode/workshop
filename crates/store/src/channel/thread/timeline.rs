use super::{
    Maps, build_maps, canonical, delivery_actor, delivery_chat, delivery_text, draft_chat,
    draft_intent_set, draft_text, format_cursor, latest_stage_label, live_for_delivery,
    parse_cursor, status_wire, str_field, to_thread_live_status,
};
use crate::{Result, Store, channel::live};
use std::collections::HashMap;
use time::{Duration, OffsetDateTime as Clock};
use workshop_core::{
    ActiveLiveStatus, ActorKind, ChannelDelivery, ChannelDraft, ChannelId, ChannelSecurityEvent,
    DeliveryKind, IngressEvent, SealedSecretSummary, ThreadItem, ThreadTimeline,
};

fn build_intake_secrets(
    store: &Store,
    channel: ChannelId,
) -> HashMap<String, Vec<SealedSecretSummary>> {
    let Ok(intakes) = store.list_intakes_for_channel(channel) else {
        return HashMap::new();
    };
    let mut map = HashMap::new();
    for intake in intakes {
        if intake.sealed_secrets.is_empty() {
            continue;
        }
        let Some(msg_id) = intake.message_id else {
            continue;
        };
        let burned = store
            .get_interaction(intake.interaction_id)
            .ok()
            .flatten()
            .is_some_and(|item| item.secret_burned);
        let summaries: Vec<SealedSecretSummary> = intake
            .sealed_secrets
            .into_iter()
            .map(|s| SealedSecretSummary {
                key: s.key,
                sha256_prefix: s.sha256_prefix,
                expires_at: s.expires_at,
                burned: s.burned || burned,
            })
            .collect();
        map.insert(msg_id, summaries);
    }
    map
}

fn format_sealed_lines(base: String, secrets: &[SealedSecretSummary]) -> String {
    let mut lines = Vec::with_capacity(secrets.len() + 1);
    if !base.trim().is_empty() {
        lines.push(base);
    }
    for s in secrets {
        let state = if s.burned {
            "burned".to_string()
        } else {
            s.expires_at.clone()
        };
        lines.push(format!(
            "[SEALED ONE-TIME SECRET · {}… · {state}]",
            s.sha256_prefix
        ));
    }
    lines.join("\n")
}

fn matches_thread(item_thread: Option<&str>, filter: Option<&str>) -> bool {
    match filter {
        None => true,
        Some(want) => item_thread == Some(want),
    }
}

fn draft_raw_json(draft: &ChannelDraft) -> String {
    serde_json::json!({
        "draft_id": draft.id, "status": draft.status, "target": draft.target,
        "title": draft.title, "markdown": draft.markdown, "card_template": draft.card_template,
        "gate_verdict": draft.gate_verdict, "gate_reason": draft.gate_reason,
    })
    .to_string()
}

fn ingress_item(ev: IngressEvent, maps: &Maps) -> ThreadItem {
    let profile = maps
        .people
        .get(&ev.sender_id)
        .or_else(|| maps.people.get(&ev.chat_id));
    let resolved_name = ev
        .sender_name
        .filter(|s| !s.trim().is_empty())
        .or_else(|| profile.map(|profile| profile.name.clone()))
        .or_else(|| maps.identities.get(&ev.sender_id).cloned());
    let sender = resolved_name
        .clone()
        .unwrap_or_else(|| ev.sender_id.clone());
    let live_entry = maps.live_by_ingress.get(&ev.id);
    let active_live_status = live_entry.filter(|live| !live.closed).and_then(|live| {
        latest_stage_label(live).map(|stage| ActiveLiveStatus {
            stage,
            updated_at: live.updated_at.clone(),
        })
    });
    let live_status = live_entry.map(to_thread_live_status);
    ThreadItem::Inbound {
        id: ev.id.to_string(),
        at: ev.created_at,
        chat_id: ev.chat_id,
        thread_id: ev.root_id,
        external_id: ev.external_id,
        sender,
        sender_id: ev.sender_id,
        sender_name: resolved_name,
        sender_profile: profile.cloned(),
        sender_type: ev.sender_type,
        msg_type: ev.msg_type,
        rendered_text: ev.text,
        raw_payload_json: ev.raw_payload_json,
        status: ev.status,
        disposition_reason: ev.disposition_reason,
        risk_flags: ev.risk_flags,
        mentioned_bot: ev.mentioned_bot,
        actor_kind: None,
        delegated_by: None,
        active_live_status,
        live_status,
    }
}

fn delivery_item(
    dlv: &ChannelDelivery,
    chat: String,
    thread: Option<String>,
    maps: &Maps,
    intake_secrets: &HashMap<String, Vec<SealedSecretSummary>>,
) -> ThreadItem {
    let raw = str_field(&dlv.data, "raw_payload_json").unwrap_or_else(|| dlv.data.to_string());
    let sender = str_field(&dlv.data, "sender").unwrap_or_else(|| "Bot".into());
    let (live_stages_count, live_stages) = if dlv.delivery_kind == DeliveryKind::Message {
        match live_for_delivery(dlv, maps) {
            Some(live) => {
                let labels: Vec<String> = live.stages.iter().map(|s| s.label.clone()).collect();
                (Some(labels.len() as u32), Some(labels))
            }
            None => (None, None),
        }
    } else {
        (None, None)
    };
    let (actor_kind, delegated_by) = delivery_actor(dlv);
    let sealed_secrets = str_field(&dlv.data, "external_message_id")
        .or_else(|| str_field(&dlv.data, "message_id"))
        .and_then(|mid| intake_secrets.get(&mid).cloned());
    let rendered_text = match sealed_secrets.as_deref() {
        Some(list) => format_sealed_lines(delivery_text(dlv), list),
        None => delivery_text(dlv),
    };
    ThreadItem::Outbound {
        id: dlv.id.to_string(),
        source: "delivery".into(),
        at: dlv.created_at,
        chat_id: chat,
        thread_id: thread,
        external_id: str_field(&dlv.data, "external_message_id"),
        sender,
        actor_kind: Some(actor_kind),
        delegated_by,
        msg_type: str_field(&dlv.data, "msg_type"),
        rendered_text,
        raw_payload_json: Some(raw),
        status: status_wire(dlv.status),
        risk_flags: Vec::new(),
        delivery_id: str_field(&dlv.data, "intent_id"),
        draft_id: None,
        delivery_kind: dlv.delivery_kind,
        live_stages_count,
        live_stages,
        sealed_secrets,
    }
}

fn draft_item(draft: &ChannelDraft, chat: String, thread: Option<String>) -> ThreadItem {
    ThreadItem::Outbound {
        id: draft.id.to_string(),
        source: "draft".into(),
        at: draft.created_at,
        chat_id: chat,
        thread_id: thread,
        external_id: draft.safe_receipt.clone(),
        sender: draft.author_label.clone(),
        actor_kind: Some(ActorKind::Bot),
        delegated_by: None,
        msg_type: Some(
            if draft.raw_text {
                "text"
            } else {
                "interactive"
            }
            .into(),
        ),
        rendered_text: draft_text(draft),
        raw_payload_json: Some(draft_raw_json(draft)),
        status: status_wire(draft.status),
        risk_flags: Vec::new(),
        delivery_id: draft.delivery_id.clone(),
        draft_id: Some(draft.id.to_string()),
        delivery_kind: DeliveryKind::Message,
        live_stages_count: None,
        live_stages: None,
        sealed_secrets: None,
    }
}

fn security_item(ev: &ChannelSecurityEvent) -> ThreadItem {
    ThreadItem::Security {
        id: ev.id.to_string(),
        at: ev.created_at,
        chat_id: ev.chat_id.clone(),
        thread_id: ev.thread_id.clone(),
        severity: ev.severity,
        event_kind: ev.kind,
        code: ev.code.clone(),
        summary: ev.summary.clone(),
        rendered_text: ev.summary.clone(),
        raw_payload_json: ev.detail_json.clone(),
        risk_flags: ev.risk_flags.clone(),
        source_ref: ev.source_ref.clone(),
        actor_kind: None,
        delegated_by: None,
    }
}

fn matches_actor_item(item: &ThreadItem, actor: Option<ActorKind>) -> bool {
    match actor {
        None => true,
        Some(want) => matches!(
            item,
            ThreadItem::Outbound {
                actor_kind: Some(kind),
                ..
            } if *kind == want
        ),
    }
}

impl Store {
    pub fn get_channel_thread_timeline(
        &self,
        channel: ChannelId,
        chat_id: &str,
        thread_id: Option<&str>,
        limit: u32,
        cursor: Option<&str>,
        desc: bool,
        include_ephemeral: bool,
    ) -> Result<ThreadTimeline> {
        self.get_channel_thread_timeline_for_actor(
            channel,
            chat_id,
            thread_id,
            None,
            limit,
            cursor,
            None,
            None,
            desc,
            include_ephemeral,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_channel_thread_timeline_for_actor(
        &self,
        channel: ChannelId,
        chat_id: &str,
        thread_id: Option<&str>,
        actor: Option<ActorKind>,
        limit: u32,
        cursor: Option<&str>,
        before: Option<&str>,
        after: Option<&str>,
        desc: bool,
        include_ephemeral: bool,
    ) -> Result<ThreadTimeline> {
        let filter_thread = thread_id.map(str::trim).filter(|s| !s.is_empty());
        let retention_days = workshop_core::channel_retention_days();
        let cutoff = Clock::now_utc() - Duration::days(retention_days as i64);
        let chats = self.list_channel_chats(channel)?;
        let people = self.list_people(None, None, 1000)?;
        let canonical_chat = canonical::resolve_query_chat(self, channel, chat_id, &chats, &people);
        let chat_id = canonical_chat.as_str();
        let ingress = self.list_ingress_filtered(Some(channel), None, Some(chat_id), None, 1000)?;
        let lives = live::list_live_statuses_for_channel(self, channel)?;
        let identities = self.list_channel_identities(channel)?;
        let maps = build_maps(&ingress, lives, chats, identities, people);
        let intake_secrets = build_intake_secrets(self, channel);
        let deliveries = if include_ephemeral {
            self.list_channel_deliveries_including_ephemeral(Some(channel))?
        } else {
            self.list_channel_deliveries(Some(channel))?
        };
        let intents = draft_intent_set(&deliveries);
        let drafts = self.list_channel_drafts(channel, None, 1000)?;
        let security_events: Vec<ChannelSecurityEvent> = self
            .list_security_events(channel, Some(chat_id), 1000)?
            .into_iter()
            .filter(|ev| {
                ev.created_at >= cutoff && matches_thread(ev.thread_id.as_deref(), filter_thread)
            })
            .collect();
        let mut items = Vec::new();
        let mut hint = canonical::TimelineHint {
            chat_type: None,
            peer_id: None,
            peer_name: None,
            outbound_open_id: None,
        };
        for ev in ingress {
            if ev.created_at < cutoff {
                continue;
            }
            canonical::record_inbound_hint(&mut hint, &ev, &maps);
            if matches_thread(ev.root_id.as_deref(), filter_thread) {
                items.push(ingress_item(ev, &maps));
            }
        }
        for dlv in &deliveries {
            let Some((chat, thread)) = delivery_chat(dlv, &maps) else {
                continue;
            };
            if dlv.created_at < cutoff
                || chat != chat_id
                || !matches_thread(thread.as_deref(), filter_thread)
            {
                continue;
            }
            hint.outbound_open_id = hint
                .outbound_open_id
                .or_else(|| canonical::delivery_open_id(dlv));
            items.push(delivery_item(dlv, chat, thread, &maps, &intake_secrets));
        }
        for draft in &drafts {
            let skipped = draft
                .delivery_id
                .as_deref()
                .is_some_and(|id| intents.contains(id));
            let Some((chat, thread)) = draft_chat(draft, &maps) else {
                continue;
            };
            if skipped
                || draft.created_at < cutoff
                || chat != chat_id
                || !matches_thread(thread.as_deref(), filter_thread)
            {
                continue;
            }
            hint.outbound_open_id = hint
                .outbound_open_id
                .or_else(|| canonical::draft_open_id(draft));
            items.push(draft_item(draft, chat, thread));
        }
        for ev in &security_events {
            items.push(security_item(ev));
        }
        items.retain(|item| matches_actor_item(item, actor));
        items.sort_by(|a, b| a.at().cmp(&b.at()).then_with(|| a.id().cmp(b.id())));
        let cap = limit.clamp(1, 500) as usize;
        let parsed = parse_cursor(cursor);
        let before_parsed = parse_cursor(before);
        let after_parsed = parse_cursor(after);
        if let Some((at, id)) = before_parsed {
            let has_newer = items
                .iter()
                .any(|i| i.at() > at || (i.at() == at && i.id() >= id.as_str()));
            items.retain(|i| i.at() < at || (i.at() == at && i.id() < id.as_str()));
            let has_older = items.len() > cap;
            if has_older {
                let skip = items.len() - cap;
                items.drain(0..skip);
            }
            let prev_cursor = has_older
                .then(|| items.first().map(|i| format_cursor(i.at(), i.id())))
                .flatten();
            let next_cursor = items.last().map(|i| format_cursor(i.at(), i.id()));
            let cached = maps.chats.get(chat_id);
            let meta = canonical::resolve_timeline_meta(chat_id, hint, &items, &maps);
            return Ok(ThreadTimeline {
                channel_id: channel,
                chat_id: chat_id.into(),
                thread_id: filter_thread.map(String::from),
                items,
                security_events,
                next_cursor,
                has_more: has_newer,
                has_older,
                prev_cursor,
                retention_days,
                chat_profile: cached.and_then(|c| c.profile_summary()),
                peer_profile: meta.peer_profile,
                tags: cached.map(|c| c.tags.clone()).unwrap_or_default(),
                chat_type: meta.chat_type,
                peer_open_id: meta.peer_open_id,
                display_name: meta.display_name,
            });
        }
        if let Some((at, id)) = after_parsed {
            items.retain(|i| i.at() > at || (i.at() == at && i.id() > id.as_str()));
        } else if desc {
            items.reverse();
            if let Some((at, id)) = parsed {
                items.retain(|i| i.at() < at || (i.at() == at && i.id() < id.as_str()));
            }
        } else if let Some((at, id)) = parsed {
            items.retain(|i| i.at() > at || (i.at() == at && i.id() > id.as_str()));
        }
        let initial = cursor.is_none() && before.is_none() && after.is_none() && !desc;
        let has_more = !initial && items.len() > cap;
        let has_older = initial && items.len() > cap;
        if initial {
            if has_older {
                items.drain(0..(items.len() - cap));
            }
        } else {
            items.truncate(cap);
        }
        let cached = maps.chats.get(chat_id);
        let chat_profile = cached.and_then(|c| c.profile_summary());
        let tags = cached.map(|c| c.tags.clone()).unwrap_or_default();
        let meta = canonical::resolve_timeline_meta(chat_id, hint, &items, &maps);
        let next_cursor = (!initial && has_more)
            .then(|| items.last().map(|i| format_cursor(i.at(), i.id())))
            .flatten();
        let prev_cursor = has_older
            .then(|| items.first().map(|i| format_cursor(i.at(), i.id())))
            .flatten();
        Ok(ThreadTimeline {
            channel_id: channel,
            chat_id: chat_id.into(),
            thread_id: filter_thread.map(String::from),
            items,
            security_events,
            next_cursor,
            has_more,
            has_older,
            prev_cursor,
            retention_days,
            chat_profile,
            peer_profile: meta.peer_profile,
            tags,
            chat_type: meta.chat_type,
            peer_open_id: meta.peer_open_id,
            display_name: meta.display_name,
        })
    }
}
