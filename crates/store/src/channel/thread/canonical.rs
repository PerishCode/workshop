use super::{Maps, str_field};
use crate::{Result, Store};
use rusqlite::{OptionalExtension, params};
use std::collections::HashMap;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::{
    ChannelChat, ChannelDelivery, ChannelDraft, ChannelId, DraftTarget, IngressEvent, Person,
    PersonProfileSummary, ThreadItem,
};

pub(super) fn is_open_id_target(receive_id_type: Option<&str>, receive_id: &str) -> bool {
    let target = receive_id.trim();
    !target.is_empty() && (receive_id_type == Some("open_id") || target.starts_with("ou_"))
}

pub(super) fn delivery_open_id(dlv: &ChannelDelivery) -> Option<String> {
    let receive_id = str_field(&dlv.data, "receive_id")?;
    let kind = str_field(&dlv.data, "receive_id_type");
    is_open_id_target(kind.as_deref(), &receive_id).then_some(receive_id)
}

pub(super) fn draft_open_id(draft: &ChannelDraft) -> Option<String> {
    match &draft.target {
        DraftTarget::SendMessage {
            receive_id_type,
            receive_id,
        } if is_open_id_target(Some(receive_id_type.as_str()), receive_id) => {
            Some(receive_id.trim().to_string())
        }
        _ => None,
    }
}

fn valid_pair(open_id: &str, chat_id: &str) -> bool {
    let (ou, oc) = (open_id.trim(), chat_id.trim());
    !ou.is_empty() && !oc.is_empty() && oc != ou && !oc.starts_with("ou_")
}

fn put_pair(map: &mut HashMap<String, String>, ou: &str, oc: &str) {
    if valid_pair(ou, oc) {
        map.entry(ou.trim().into())
            .or_insert_with(|| oc.trim().into());
    }
}

pub(super) fn build_open_id_map(
    ingress: &[IngressEvent],
    chats: &[ChannelChat],
    people: &[Person],
) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for chat in chats
        .iter()
        .filter(|c| c.chat_type.as_deref() == Some("p2p"))
    {
        if let Some(ou) = chat.peer_open_id.as_deref() {
            put_pair(&mut map, ou, &chat.chat_id);
        }
    }
    for ev in ingress
        .iter()
        .filter(|e| e.chat_type == "p2p" && e.sender_id.starts_with("ou_"))
    {
        put_pair(&mut map, &ev.sender_id, &ev.chat_id);
    }
    for p in people {
        if let (Some(ou), Some(oc)) = (p.feishu_open_id.as_deref(), p.feishu_p2p_chat_id.as_deref())
        {
            put_pair(&mut map, ou, oc);
        }
    }
    map
}

pub(super) fn resolve_open_id(open_id: &str, maps: &Maps) -> String {
    let target = open_id.trim();
    maps.open_id_to_chat_id
        .get(target)
        .cloned()
        .unwrap_or_else(|| target.into())
}

pub(super) fn resolve_query_chat(
    store: &Store,
    channel: ChannelId,
    chat_id: &str,
    chats: &[ChannelChat],
    people: &[Person],
) -> String {
    let t = chat_id.trim();
    if let Some(c) = chats.iter().find(|c| {
        c.chat_type.as_deref() == Some("p2p")
            && c.peer_open_id.as_deref().map(str::trim) == Some(t)
            && valid_pair(t, &c.chat_id)
    }) {
        return c.chat_id.trim().into();
    }
    let sql = "SELECT json_extract(data,'$.chat_id') FROM channel_ingress WHERE channel_id=? AND json_extract(data,'$.chat_type')='p2p' AND json_extract(data,'$.sender_id')=? AND COALESCE(json_extract(data,'$.chat_id'),'')!='' ORDER BY created_at DESC LIMIT 1";
    if t.starts_with("ou_")
        && let Ok(Some(oc)) = store
            .0
            .query_row(sql, params![channel.to_string(), t], |r| {
                r.get::<_, String>(0)
            })
            .optional()
        && valid_pair(t, &oc)
    {
        return oc.trim().into();
    }
    people
        .iter()
        .filter(|p| p.feishu_open_id.as_deref().map(str::trim) == Some(t))
        .find_map(|p| {
            p.feishu_p2p_chat_id
                .as_deref()
                .filter(|oc| valid_pair(t, oc))
        })
        .map(|oc| oc.trim().into())
        .unwrap_or_else(|| t.into())
}

pub(super) struct TimelineHint {
    pub chat_type: Option<String>,
    pub peer_id: Option<String>,
    pub peer_name: Option<String>,
    pub outbound_open_id: Option<String>,
}

pub(super) fn record_inbound_hint(hint: &mut TimelineHint, ev: &IngressEvent, maps: &Maps) {
    if hint.chat_type.is_none() && !ev.chat_type.trim().is_empty() {
        hint.chat_type = Some(ev.chat_type.clone());
    }
    if ev.chat_type != "p2p" || ev.sender_type != "user" || ev.sender_id.trim().is_empty() {
        return;
    }
    hint.peer_id.get_or_insert_with(|| ev.sender_id.clone());
    if hint.peer_name.is_none() {
        hint.peer_name = ev
            .sender_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| maps.identities.get(&ev.sender_id).cloned());
    }
}

pub(super) struct TimelineMeta {
    pub chat_type: Option<String>,
    pub peer_open_id: Option<String>,
    pub peer_profile: Option<PersonProfileSummary>,
    pub display_name: Option<String>,
}

pub(super) fn resolve_timeline_meta(
    chat_id: &str,
    hint: TimelineHint,
    items: &[ThreadItem],
    maps: &Maps,
) -> TimelineMeta {
    let cached = maps.chats.get(chat_id);
    let is_ou = chat_id.starts_with("ou_");
    let chat_type = cached
        .and_then(|c| c.chat_type.clone())
        .or(hint.chat_type)
        .or_else(|| (is_ou || hint.outbound_open_id.is_some()).then(|| "p2p".into()));
    let is_p2p = chat_type.as_deref() == Some("p2p");
    let peer_open_id = cached.and_then(|c| c.peer_open_id.clone()).or_else(|| {
        is_p2p
            .then(|| hint.peer_id.or(hint.outbound_open_id))
            .flatten()
            .or_else(|| (is_p2p && is_ou).then(|| chat_id.into()))
    });
    let from_items = || {
        items.iter().find_map(|i| match i {
            ThreadItem::Inbound {
                sender_profile: Some(p),
                ..
            } => Some(p.clone()),
            _ => None,
        })
    };
    let peer_profile = peer_open_id
        .as_deref()
        .and_then(|id| maps.people.get(id))
        .cloned()
        .or_else(|| is_p2p.then(|| maps.people.get(chat_id).cloned()).flatten())
        .or_else(|| {
            (chat_type.as_deref() != Some("group"))
                .then(from_items)
                .flatten()
        });
    let id_name = peer_open_id
        .as_deref()
        .and_then(|id| maps.identities.get(id).cloned());
    let display_name = match chat_type.as_deref() {
        Some("p2p") => cached
            .and_then(|c| c.peer_name.clone())
            .or(id_name)
            .or(hint.peer_name)
            .or_else(|| peer_profile.as_ref().map(|p| p.name.clone())),
        Some("group") => cached.and_then(|c| c.chat_name.clone()),
        _ => None,
    };
    TimelineMeta {
        chat_type,
        peer_open_id,
        peer_profile,
        display_name,
    }
}

impl Store {
    pub fn backfill_p2p_outbound_chat(
        &self,
        channel_id: ChannelId,
        open_id: &str,
        chat_id: &str,
    ) -> Result<()> {
        let (ou, oc) = (open_id.trim(), chat_id.trim());
        if !valid_pair(ou, oc) {
            return Ok(());
        }
        self.0.execute(
            "INSERT INTO channel_chats(channel_id,chat_id,chat_type,peer_open_id) VALUES(?,?,'p2p',?)
             ON CONFLICT(channel_id,chat_id) DO UPDATE SET
               chat_type=COALESCE(NULLIF(channel_chats.chat_type,''), 'p2p'),
               peer_open_id=COALESCE(NULLIF(channel_chats.peer_open_id,''), excluded.peer_open_id)",
            params![channel_id.to_string(), oc, ou],
        )?;
        let now = OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_default();
        self.0.execute(
            "UPDATE people SET feishu_p2p_chat_id=?, updated_at=?
             WHERE feishu_open_id=? AND (feishu_p2p_chat_id IS NULL OR feishu_p2p_chat_id='')",
            params![oc, now, ou],
        )?;
        Ok(())
    }
}
