mod list;
mod timeline;

use crate::channel::live::LiveStatus;
use std::collections::{HashMap, HashSet};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::{
    ChannelChat, ChannelDelivery, ChannelDraft, ChannelIdentity, ChannelSecuritySeverity,
    DraftTarget, IngressEvent, IngressId,
};

struct Maps {
    by_ext: HashMap<String, (String, Option<String>)>,
    by_id: HashMap<IngressId, (String, Option<String>)>,
    live_by_msg: HashMap<String, LiveStatus>,
    live_by_ingress: HashMap<IngressId, LiveStatus>,
    chats: HashMap<String, ChannelChat>,
    identities: HashMap<String, String>,
}

fn build_maps(
    ingress: &[IngressEvent],
    lives: Vec<LiveStatus>,
    chats: Vec<ChannelChat>,
    identities: Vec<ChannelIdentity>,
) -> Maps {
    let mut by_ext = HashMap::with_capacity(ingress.len());
    let mut by_id = HashMap::with_capacity(ingress.len());
    for ev in ingress {
        let pair = (ev.chat_id.clone(), ev.root_id.clone());
        by_ext.insert(ev.external_id.clone(), pair.clone());
        by_id.insert(ev.id, pair);
    }
    let mut live_by_msg = HashMap::with_capacity(lives.len());
    let mut live_by_ingress = HashMap::with_capacity(lives.len());
    for live in lives {
        live_by_msg.insert(live.message_id.clone(), live.clone());
        live_by_ingress.insert(live.ingress_id, live);
    }
    let chat_map = chats.into_iter().map(|c| (c.chat_id.clone(), c)).collect();
    let id_map = identities
        .into_iter()
        .filter_map(|i| i.display_name.map(|name| (i.open_id, name)))
        .collect();
    Maps {
        by_ext,
        by_id,
        live_by_msg,
        live_by_ingress,
        chats: chat_map,
        identities: id_map,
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
    if let Some(reply) = str_field(&dlv.data, "reply_to") {
        if let Some(hit) = maps.by_ext.get(&reply) {
            return Some(hit.clone());
        }
        if let Some(live) = maps.live_by_msg.get(&reply) {
            let thread = maps
                .by_id
                .get(&live.ingress_id)
                .and_then(|(_, root)| root.clone());
            return Some((live.chat_id.clone(), thread));
        }
    }
    if let Some(ext) = str_field(&dlv.data, "external_message_id")
        && let Some(live) = maps.live_by_msg.get(&ext)
    {
        let thread = maps
            .by_id
            .get(&live.ingress_id)
            .and_then(|(_, root)| root.clone());
        return Some((live.chat_id.clone(), thread));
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

fn draft_intent_set(deliveries: &[ChannelDelivery]) -> HashSet<String> {
    deliveries
        .iter()
        .filter_map(|dlv| str_field(&dlv.data, "intent_id"))
        .collect()
}

fn live_for_delivery<'a>(dlv: &ChannelDelivery, maps: &'a Maps) -> Option<&'a LiveStatus> {
    if let Some(ext) = str_field(&dlv.data, "external_message_id")
        && let Some(live) = maps.live_by_msg.get(&ext)
    {
        return Some(live);
    }
    if let Some(reply) = str_field(&dlv.data, "reply_to")
        && let Some(live) = maps.live_by_msg.get(&reply)
    {
        return Some(live);
    }
    None
}

fn latest_stage_label(live: &LiveStatus) -> Option<String> {
    live.stages.last().map(|s| s.label.clone())
}

fn to_thread_live_status(live: &LiveStatus) -> workshop_core::ThreadLiveStatus {
    let latest = live.stages.last();
    let label = latest.map(|s| s.label.clone());
    workshop_core::ThreadLiveStatus {
        closed: live.closed,
        stage: label.clone(),
        label,
        eta: latest.and_then(|s| s.eta.clone()),
        updated_at: (!live.updated_at.is_empty()).then(|| live.updated_at.clone()),
    }
}

fn bump_severity(current: &mut Option<ChannelSecuritySeverity>, severity: ChannelSecuritySeverity) {
    *current = Some(match *current {
        Some(existing) => existing.max(severity),
        None => severity,
    });
}
