use crate::{Result, Store};
use std::collections::HashMap;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::{
    ChannelDelivery, ChannelDraft, ChannelId, ChannelSecurityEvent, ChannelSecuritySeverity,
    DraftTarget, IngressEvent, IngressId, ThreadItem, ThreadPage, ThreadSummary, ThreadTimeline,
};

struct Bucket {
    chat_id: String,
    thread_id: Option<String>,
    anchor_key: String,
    last_at: OffsetDateTime,
    inbound_count: u64,
    outbound_count: u64,
    risk_count: u64,
    security_event_count: u64,
    max_risk_severity: Option<ChannelSecuritySeverity>,
    last_preview: String,
    last_msg_type: Option<String>,
    last_direction: Option<String>,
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
            risk_count: 0,
            security_event_count: 0,
            max_risk_severity: None,
            last_preview: String::new(),
            last_msg_type: None,
            last_direction: None,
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

    fn bump_severity(&mut self, severity: ChannelSecuritySeverity) {
        self.max_risk_severity = Some(match self.max_risk_severity {
            Some(current) => current.max(severity),
            None => severity,
        });
    }
}

fn truncate_preview(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.char_indices().nth(160) {
        Some((idx, _)) => format!("{}...", &flat[..idx]),
        None => flat,
    }
}

fn format_cursor(at: OffsetDateTime, id: &str) -> String {
    format!("{}|{id}", at.format(&Rfc3339).unwrap_or_default())
}

fn parse_cursor(cursor: Option<&str>) -> Option<(OffsetDateTime, String)> {
    let (ts, id) = cursor?.split_once('|')?;
    let at = OffsetDateTime::parse(ts, &Rfc3339).ok()?;
    Some((at, id.to_string()))
}

struct Maps {
    by_ext: HashMap<String, (String, Option<String>)>,
    by_id: HashMap<IngressId, (String, Option<String>)>,
}

fn build_maps(ingress: &[IngressEvent]) -> Maps {
    let mut by_ext = HashMap::with_capacity(ingress.len());
    let mut by_id = HashMap::with_capacity(ingress.len());
    for ev in ingress {
        let pair = (ev.chat_id.clone(), ev.root_id.clone());
        by_ext.insert(ev.external_id.clone(), pair.clone());
        by_id.insert(ev.id, pair);
    }
    Maps { by_ext, by_id }
}

fn str_field(data: &serde_json::Value, key: &str) -> Option<String> {
    data.get(key)
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from)
}

fn delivery_chat(dlv: &ChannelDelivery, maps: &Maps) -> Option<(String, Option<String>)> {
    if let Some(chat) = str_field(&dlv.data, "chat_id") {
        return Some((chat, str_field(&dlv.data, "thread_id")));
    }
    if let Some(reply) = str_field(&dlv.data, "reply_to")
        && let Some(hit) = maps.by_ext.get(&reply)
    {
        return Some(hit.clone());
    }
    str_field(&dlv.data, "receive_id").map(|s| (s, None))
}

fn draft_chat(draft: &ChannelDraft, maps: &Maps) -> Option<(String, Option<String>)> {
    if let Some(id) = draft.source_ingress_id.or(draft.overwrite_ingress)
        && let Some(hit) = maps.by_id.get(&id)
    {
        return Some(hit.clone());
    }
    match &draft.target {
        DraftTarget::SendMessage { receive_id, .. } if !receive_id.is_empty() => {
            Some((receive_id.clone(), None))
        }
        DraftTarget::ReplyMessage { message_id, .. } => maps.by_ext.get(message_id).cloned(),
        _ => None,
    }
}

fn delivery_text(dlv: &ChannelDelivery) -> String {
    str_field(&dlv.data, "rendered_text")
        .or_else(|| str_field(&dlv.data, "kind").map(|k| format!("[{k}]")))
        .unwrap_or_else(|| "[outbound]".into())
}

fn status_wire<T: serde::Serialize>(value: T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_else(|| "unknown".into())
}

fn draft_text(draft: &ChannelDraft) -> String {
    if let Some(title) = draft.title.as_deref().filter(|s| !s.trim().is_empty()) {
        if draft.markdown.trim().is_empty() {
            return format!("# {title}");
        }
        return format!("# {title}\n{}", draft.markdown);
    }
    if draft.markdown.trim().is_empty() {
        return "[draft]".into();
    }
    draft.markdown.clone()
}

fn draft_raw_json(draft: &ChannelDraft) -> String {
    serde_json::json!({
        "draft_id": draft.id, "status": draft.status, "target": draft.target,
        "title": draft.title, "markdown": draft.markdown, "card_template": draft.card_template,
        "gate_verdict": draft.gate_verdict, "gate_reason": draft.gate_reason,
    })
    .to_string()
}

fn push_inbound(
    buckets: &mut HashMap<String, Bucket>,
    ev: &IngressEvent,
    sec_refs: &std::collections::HashSet<String>,
) {
    let b = buckets
        .entry(ev.chat_id.clone())
        .or_insert_with(|| Bucket::new(ev.chat_id.clone(), ev.created_at));
    b.inbound_count += 1;
    if !ev.risk_flags.is_empty() && !sec_refs.contains(&ev.id.to_string()) {
        b.risk_count += 1;
        b.bump_severity(ChannelSecuritySeverity::Warning);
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

fn push_delivery(buckets: &mut HashMap<String, Bucket>, dlv: &ChannelDelivery, maps: &Maps) {
    let Some((chat, thread)) = delivery_chat(dlv, maps) else {
        return;
    };
    let b = buckets
        .entry(chat.clone())
        .or_insert_with(|| Bucket::new(chat, dlv.created_at));
    b.outbound_count += 1;
    let msg_type = str_field(&dlv.data, "msg_type");
    b.touch(
        dlv.created_at,
        &delivery_text(dlv),
        msg_type,
        "outbound",
        thread,
        None,
    );
}

fn push_draft(buckets: &mut HashMap<String, Bucket>, draft: &ChannelDraft, maps: &Maps) {
    let Some((chat, thread)) = draft_chat(draft, maps) else {
        return;
    };
    let b = buckets
        .entry(chat.clone())
        .or_insert_with(|| Bucket::new(chat, draft.created_at));
    b.outbound_count += 1;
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
    b.bump_severity(ev.severity);
}

fn matches_thread(item_thread: Option<&str>, filter: Option<&str>) -> bool {
    match filter {
        None => true,
        Some(want) => item_thread == Some(want),
    }
}

fn ingress_item(ev: IngressEvent) -> ThreadItem {
    let sender = ev
        .sender_name
        .clone()
        .unwrap_or_else(|| ev.sender_id.clone());
    ThreadItem::Inbound {
        id: ev.id.to_string(),
        at: ev.created_at,
        chat_id: ev.chat_id,
        thread_id: ev.root_id,
        external_id: ev.external_id,
        sender,
        sender_id: ev.sender_id,
        sender_name: ev.sender_name,
        sender_type: ev.sender_type,
        msg_type: ev.msg_type,
        rendered_text: ev.text,
        raw_payload_json: ev.raw_payload_json,
        status: ev.status,
        disposition_reason: ev.disposition_reason,
        risk_flags: ev.risk_flags,
        mentioned_bot: ev.mentioned_bot,
    }
}

fn delivery_item(dlv: &ChannelDelivery, chat: String, thread: Option<String>) -> ThreadItem {
    let raw = str_field(&dlv.data, "raw_payload_json").unwrap_or_else(|| dlv.data.to_string());
    let sender = str_field(&dlv.data, "sender").unwrap_or_else(|| "Bot".into());
    ThreadItem::Outbound {
        id: dlv.id.to_string(),
        source: "delivery".into(),
        at: dlv.created_at,
        chat_id: chat,
        thread_id: thread,
        external_id: str_field(&dlv.data, "external_message_id"),
        sender,
        msg_type: str_field(&dlv.data, "msg_type"),
        rendered_text: delivery_text(dlv),
        raw_payload_json: Some(raw),
        status: status_wire(dlv.status),
        risk_flags: Vec::new(),
        delivery_id: str_field(&dlv.data, "intent_id"),
        draft_id: None,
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
        let filter_chat = chat_id.map(str::trim).filter(|s| !s.is_empty());
        let ingress = self.list_ingress_filtered(Some(channel), None, filter_chat, None, 1000)?;
        let maps = build_maps(&ingress);
        let deliveries = self.list_channel_deliveries(Some(channel))?;
        let drafts = self.list_channel_drafts(channel, None, 1000)?;
        let security = self.list_security_events(channel, filter_chat, 1000)?;
        let sec_refs: std::collections::HashSet<String> = security
            .iter()
            .filter_map(|ev| ev.source_ref.clone())
            .collect();
        let mut buckets: HashMap<String, Bucket> = HashMap::new();
        for ev in &ingress {
            push_inbound(&mut buckets, ev, &sec_refs);
        }
        for dlv in &deliveries {
            push_delivery(&mut buckets, dlv, &maps);
        }
        for draft in &drafts {
            push_draft(&mut buckets, draft, &maps);
        }
        for ev in &security {
            push_security(&mut buckets, ev);
        }
        let mut rows: Vec<ThreadSummary> = buckets
            .into_values()
            .filter(|b| filter_chat.is_none_or(|c| b.chat_id == c))
            .map(|b| ThreadSummary {
                chat_id: b.chat_id,
                thread_id: b.thread_id,
                anchor_key: b.anchor_key,
                last_at: b.last_at,
                message_count: b.inbound_count + b.outbound_count,
                inbound_count: b.inbound_count,
                outbound_count: b.outbound_count,
                risk_count: b.risk_count,
                security_event_count: b.security_event_count,
                max_risk_severity: b.max_risk_severity,
                last_preview: b.last_preview,
                last_msg_type: b.last_msg_type,
                last_direction: b.last_direction,
            })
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

    pub fn get_channel_thread_timeline(
        &self,
        channel: ChannelId,
        chat_id: &str,
        thread_id: Option<&str>,
        limit: u32,
        cursor: Option<&str>,
        desc: bool,
    ) -> Result<ThreadTimeline> {
        let filter_thread = thread_id.map(str::trim).filter(|s| !s.is_empty());
        let ingress = self.list_ingress_filtered(Some(channel), None, Some(chat_id), None, 1000)?;
        let maps = build_maps(&ingress);
        let deliveries = self.list_channel_deliveries(Some(channel))?;
        let drafts = self.list_channel_drafts(channel, None, 1000)?;
        let security_events: Vec<ChannelSecurityEvent> = self
            .list_security_events(channel, Some(chat_id), 1000)?
            .into_iter()
            .filter(|ev| matches_thread(ev.thread_id.as_deref(), filter_thread))
            .collect();
        let mut items = Vec::new();
        for ev in ingress {
            if matches_thread(ev.root_id.as_deref(), filter_thread) {
                items.push(ingress_item(ev));
            }
        }
        for dlv in &deliveries {
            if let Some((chat, thread)) = delivery_chat(dlv, &maps)
                && chat == chat_id
                && matches_thread(thread.as_deref(), filter_thread)
            {
                items.push(delivery_item(dlv, chat, thread));
            }
        }
        for draft in &drafts {
            if let Some((chat, thread)) = draft_chat(draft, &maps)
                && chat == chat_id
                && matches_thread(thread.as_deref(), filter_thread)
            {
                items.push(draft_item(draft, chat, thread));
            }
        }
        for ev in &security_events {
            items.push(security_item(ev));
        }
        items.sort_by(|a, b| a.at().cmp(&b.at()).then_with(|| a.id().cmp(b.id())));
        let cap = limit.clamp(1, 500) as usize;
        let parsed = parse_cursor(cursor);
        if desc {
            items.reverse();
            if let Some((at, id)) = parsed {
                items.retain(|i| i.at() < at || (i.at() == at && i.id() < id.as_str()));
            }
        } else if let Some((at, id)) = parsed {
            items.retain(|i| i.at() > at || (i.at() == at && i.id() > id.as_str()));
        }
        let has_more = items.len() > cap;
        if !desc && cursor.is_none() && has_more {
            let skip = items.len() - cap;
            items.drain(0..skip);
        } else {
            items.truncate(cap);
        }
        let next_cursor = has_more
            .then(|| items.last().map(|i| format_cursor(i.at(), i.id())))
            .flatten();
        Ok(ThreadTimeline {
            channel_id: channel,
            chat_id: chat_id.into(),
            thread_id: filter_thread.map(String::from),
            items,
            security_events,
            next_cursor,
            has_more,
        })
    }
}
