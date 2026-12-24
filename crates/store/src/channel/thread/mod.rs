mod canonical;
#[cfg(test)]
mod checks;
mod list;
mod profile;
mod retention;
mod tags;
mod timeline;
pub(crate) use profile::{CHAT_SELECT, decode_chat, migrate_chat_profile};
pub use tags::{MAX_CHAT_TAG_CHARS, MAX_CHAT_TAGS, normalize_chat_tags};

use crate::channel::live::LiveStatus;
use std::collections::{HashMap, HashSet};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::{
    ActorKind, ChannelChat, ChannelDelivery, ChannelDraft, ChannelIdentity,
    ChannelSecuritySeverity, DraftTarget, IngressEvent, IngressId, Person, PersonProfileSummary,
};

struct Maps {
    by_ext: HashMap<String, (String, Option<String>)>,
    by_id: HashMap<IngressId, (String, Option<String>)>,
    live_by_msg: HashMap<String, LiveStatus>,
    live_by_ingress: HashMap<IngressId, LiveStatus>,
    chats: HashMap<String, ChannelChat>,
    identities: HashMap<String, String>,
    people: HashMap<String, PersonProfileSummary>,
    open_id_to_chat_id: HashMap<String, String>,
}

fn build_maps(
    ingress: &[IngressEvent],
    lives: Vec<LiveStatus>,
    chats: Vec<ChannelChat>,
    identities: Vec<ChannelIdentity>,
    people: Vec<Person>,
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
    let open_id_to_chat_id = canonical::build_open_id_map(ingress, &chats, &people);
    let chat_map = chats.into_iter().map(|c| (c.chat_id.clone(), c)).collect();
    let id_map = identities
        .into_iter()
        .filter_map(|i| i.display_name.map(|name| (i.open_id, name)))
        .collect();
    let people = people
        .into_iter()
        .flat_map(|person| {
            let profile = PersonProfileSummary::from(&person);
            [person.feishu_open_id, person.feishu_p2p_chat_id]
                .into_iter()
                .flatten()
                .map(move |key| (key, profile.clone()))
        })
        .collect();
    Maps {
        by_ext,
        by_id,
        live_by_msg,
        live_by_ingress,
        chats: chat_map,
        identities: id_map,
        people,
        open_id_to_chat_id,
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
    if let Some(receive_id) = str_field(&dlv.data, "receive_id") {
        let rtype = str_field(&dlv.data, "receive_id_type");
        if canonical::is_open_id_target(rtype.as_deref(), &receive_id) {
            return Some((canonical::resolve_open_id(&receive_id, maps), None));
        }
        return Some((receive_id, None));
    }
    None
}

fn draft_chat(draft: &ChannelDraft, maps: &Maps) -> Option<(String, Option<String>)> {
    if let Some(id) = draft.source_ingress_id.or(draft.overwrite_ingress)
        && let Some(hit) = maps.by_id.get(&id)
    {
        return Some(hit.clone());
    }
    match &draft.target {
        DraftTarget::SendMessage {
            receive_id_type,
            receive_id,
        } if !receive_id.is_empty() => {
            let target = if canonical::is_open_id_target(Some(receive_id_type.as_str()), receive_id)
            {
                canonical::resolve_open_id(receive_id, maps)
            } else {
                receive_id.clone()
            };
            Some((target, None))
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

fn delivery_actor(dlv: &ChannelDelivery) -> (ActorKind, Option<String>) {
    let kind = match dlv.data.get("actor_kind").and_then(|v| v.as_str()) {
        Some("user") => ActorKind::User,
        _ => ActorKind::Bot,
    };
    let delegated_by = str_field(&dlv.data, "delegated_by");
    (kind, delegated_by)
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

#[cfg(test)]
mod tests {
    use crate::Store;
    use time::OffsetDateTime;
    use workshop_core::*;

    fn mk_channel() -> Channel {
        let now = OffsetDateTime::now_utc();
        Channel {
            id: ChannelId::new(),
            name: "thread-test".into(),
            kind: ChannelKind::Feishu,
            mode: ChannelMode::IngressAndDelivery,
            status: ChannelStatus::Connected,
            delivery_policy: DeliveryPolicy::SecretaryOnly,
            preserve_periods: false,
            footer_mode: FooterMode::Auto,
            app_id: Some("app_mock".into()),
            bot_open_id: Some("ou_bot".into()),
            admin_open_id: Some("ou_admin".into()),
            has_credentials: true,
            credential_hint: None,
            last_event_at: None,
            last_error: None,
            created_at: now,
            updated_at: now,
            retired_at: None,
            alert_agent_id: None,
        }
    }

    fn mk_delivery(channel_id: ChannelId, key: &str, data: serde_json::Value) -> ChannelDelivery {
        let now = OffsetDateTime::now_utc();
        ChannelDelivery {
            id: DeliveryId::new(),
            channel_id,
            idempotency_key: key.into(),
            status: DeliveryStatus::Applied,
            delivery_kind: DeliveryKind::Message,
            data,
            created_at: now,
            updated_at: now,
        }
    }

    fn before_page(store: &Store, channel: ChannelId, cursor: &str) -> ThreadTimeline {
        store
            .get_channel_thread_timeline_for_actor(
                channel,
                "page-chat",
                None,
                None,
                2,
                None,
                Some(cursor),
                None,
                false,
                false,
            )
            .unwrap()
    }

    #[test]
    fn thread_actor_attribution_and_filters_match_wire_contract() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path().join("state")).unwrap();
        let ch = mk_channel();
        db.save_channel(&ch).unwrap();
        let now = OffsetDateTime::now_utc();
        db.record_ingress(&IngressEvent {
            id: IngressId::new(),
            channel_id: ch.id,
            external_id: "om_in_1".into(),
            chat_id: "oc_user_chat".into(),
            chat_type: "group".into(),
            root_id: None,
            parent_id: None,
            anchor_key: "thread:oc_user_chat/om_in_1".into(),
            sender_id: "ou_peer".into(),
            sender_name: Some("Peer".into()),
            sender_type: "user".into(),
            mentions: Vec::new(),
            mentioned_bot: true,
            direct_bot_reply: false,
            text: "hello".into(),
            raw_event_type: "im.message.receive_v1".into(),
            msg_type: Some("text".into()),
            raw_payload_json: None,
            risk_flags: Vec::new(),
            matched_route_ids: Vec::new(),
            status: IngressStatus::Recorded,
            disposition_reason: None,
            ack_reaction_id: None,
            live_message_id: None,
            live_stages: Vec::new(),
            matched_rule_id: None,
            posted_group_ids: Vec::new(),
            created_at: now,
        })
        .unwrap();
        db.create_channel_delivery(&mk_delivery(
            ch.id,
            "k-legacy",
            serde_json::json!({"kind": "send_message", "chat_id": "oc_bot_chat", "rendered_text": "legacy bot"}),
        ))
        .unwrap();
        db.create_channel_delivery(&mk_delivery(
            ch.id,
            "k-user",
            serde_json::json!({
                "kind": "send_message",
                "chat_id": "oc_user_chat",
                "rendered_text": "as user",
                "actor_kind": "user",
                "delegated_by": "Operator"
            }),
        ))
        .unwrap();
        let all = db.list_channel_threads(ch.id, None, 20, None).unwrap();
        assert_eq!(all.threads.len(), 2);
        let user_row = all
            .threads
            .iter()
            .find(|t| t.chat_id == "oc_user_chat")
            .unwrap();
        assert!(user_row.has_user_actor);
        assert_eq!(user_row.user_actor_count, 1);
        let bot_row = all
            .threads
            .iter()
            .find(|t| t.chat_id == "oc_bot_chat")
            .unwrap();
        assert!(!bot_row.has_user_actor);
        assert_eq!(bot_row.user_actor_count, 0);

        let only_user = db
            .list_channel_threads_for_actor(ch.id, None, Some(ActorKind::User), 20, None)
            .unwrap();
        assert_eq!(only_user.threads.len(), 1);
        assert_eq!(only_user.threads[0].chat_id, "oc_user_chat");

        let only_bot = db
            .list_channel_threads_for_actor(ch.id, None, Some(ActorKind::Bot), 20, None)
            .unwrap();
        assert_eq!(only_bot.threads.len(), 1);
        assert_eq!(only_bot.threads[0].chat_id, "oc_bot_chat");

        let tl = db
            .get_channel_thread_timeline(ch.id, "oc_user_chat", None, 20, None, false, false)
            .unwrap();
        let val = serde_json::to_value(&tl).unwrap();
        let items = val["items"].as_array().unwrap();
        let inbound = items.iter().find(|i| i["kind"] == "inbound").unwrap();
        assert!(inbound["actor_kind"].is_null());
        assert!(inbound["delegated_by"].is_null());
        let outbound = items.iter().find(|i| i["kind"] == "outbound").unwrap();
        assert_eq!(outbound["actor_kind"], "user");
        assert_eq!(outbound["delegated_by"], "Operator");

        let tl_user = db
            .get_channel_thread_timeline_for_actor(
                ch.id,
                "oc_user_chat",
                None,
                Some(ActorKind::User),
                20,
                None,
                None,
                None,
                false,
                false,
            )
            .unwrap();
        assert_eq!(tl_user.items.len(), 1);
        let tl_bot_legacy = db
            .get_channel_thread_timeline_for_actor(
                ch.id,
                "oc_bot_chat",
                None,
                Some(ActorKind::Bot),
                20,
                None,
                None,
                None,
                false,
                false,
            )
            .unwrap();
        assert_eq!(tl_bot_legacy.items.len(), 1);
        let legacy_val = serde_json::to_value(&tl_bot_legacy.items[0]).unwrap();
        assert_eq!(legacy_val["actor_kind"], "bot");
        assert!(legacy_val["delegated_by"].is_null());
    }

    #[test]
    fn timeline_initial_load_and_before_walk_are_bottom_first() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(dir.path().join("state")).unwrap();
        let ch = mk_channel();
        db.save_channel(&ch).unwrap();
        let now = OffsetDateTime::now_utc();
        for index in 0..5 {
            let mut delivery = mk_delivery(
                ch.id,
                &format!("page-{index}"),
                serde_json::json!({"kind":"send_message","chat_id":"page-chat","rendered_text":format!("{index}")}),
            );
            delivery.created_at = now - time::Duration::minutes((4 - index) as i64);
            db.create_channel_delivery(&delivery).unwrap();
        }
        let first = db
            .get_channel_thread_timeline(ch.id, "page-chat", None, 2, None, false, false)
            .unwrap();
        assert_eq!(first.items.len(), 2);
        assert!(first.items[0].at() < first.items[1].at());
        assert!(first.has_older);
        assert!(
            first
                .prev_cursor
                .as_deref()
                .unwrap()
                .ends_with(first.items[0].id())
        );
        assert!(!first.has_more);
        assert!(first.next_cursor.is_none());
        assert_eq!(first.retention_days, 14);
        let mut cursor = first.prev_cursor;
        let mut seen = first
            .items
            .iter()
            .map(|item| item.id().to_string())
            .collect::<Vec<_>>();
        while let Some(value) = cursor {
            let page = before_page(&db, ch.id, &value);
            seen.extend(page.items.iter().map(|item| item.id().to_string()));
            cursor = page.prev_cursor;
            if !page.has_older {
                assert!(cursor.is_none());
            }
        }
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 5);
    }
}
