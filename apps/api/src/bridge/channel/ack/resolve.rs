use crate::{App, Clock, bridge::channel::im};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock},
};
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::sync::Mutex;
use workshop_channel::ImReadQuery;
use workshop_core::{Channel, ChannelChat, ChannelId, ChannelIdentity, IngressEvent, ProfileTrust};
use workshop_store::channel::identity::{NEGATIVE_TTL, has_positive_fresh, is_fresh};

const MAX_MEMBER_PAGES: usize = 20;
const BACKFILL_DELAY: Duration = Duration::milliseconds(60);

fn active_channels() -> &'static Arc<Mutex<HashSet<ChannelId>>> {
    static ACTIVE: OnceLock<Arc<Mutex<HashSet<ChannelId>>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Arc::new(Mutex::new(HashSet::new())))
}

fn rfc3339(ts: OffsetDateTime) -> String {
    ts.format(&Rfc3339).unwrap_or_default()
}

fn clean_str(val: Option<&str>) -> Option<String> {
    val.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

fn is_negative_err(err: &str) -> bool {
    err.contains("upstream http 403")
        || err.contains("upstream http 404")
        || err.contains("99991672")
}

fn is_negative_code(val: &serde_json::Value) -> bool {
    val.get("code")
        .and_then(|c| c.as_i64())
        .is_some_and(|code| matches!(code, 99991672 | 403 | 404 | 40003 | 41050))
}

fn normalize_chat_type(data: &serde_json::Value) -> Option<String> {
    let mode = data
        .get("chat_mode")
        .and_then(|v| v.as_str())
        .map(str::to_ascii_lowercase);
    if mode.as_deref() == Some("p2p") {
        return Some("p2p".into());
    }
    if matches!(mode.as_deref(), Some("group" | "topic")) {
        return Some("group".into());
    }
    let kind = data
        .get("chat_type")
        .and_then(|v| v.as_str())
        .map(str::to_ascii_lowercase);
    match kind.as_deref() {
        Some("p2p") => Some("p2p".into()),
        Some(_) => Some("group".into()),
        None => None,
    }
}

async fn mark_chat_negative(app: &App, channel_id: ChannelId, chat_id: &str, now: OffsetDateTime) {
    let entry = ChannelChat {
        channel_id,
        chat_id: chat_id.to_string(),
        chat_name: None,
        chat_type: None,
        peer_open_id: None,
        peer_name: None,
        fetched_at: None,
        negative_until: Some(rfc3339(now + NEGATIVE_TTL)),
        tags: Vec::new(),
        chat_kind: None,
        purpose: None,
        linked_group_id: None,
        trust: ProfileTrust::Inferred,
    };
    let db = app.db.lock().await;
    let _ = db.upsert_channel_chat(&entry);
}

async fn mark_identity_negative(
    app: &App,
    channel_id: ChannelId,
    open_id: &str,
    now: OffsetDateTime,
) {
    let entry = ChannelIdentity {
        channel_id,
        open_id: open_id.to_string(),
        display_name: None,
        fetched_at: None,
        negative_until: Some(rfc3339(now + NEGATIVE_TTL)),
    };
    let db = app.db.lock().await;
    let _ = db.upsert_channel_identity(&entry);
}

async fn fetch_chat(
    app: &App,
    channel: &Channel,
    chat_id: &str,
    now: OffsetDateTime,
) -> Option<(Option<String>, Option<String>)> {
    let query = ImReadQuery::GetChat {
        chat_id: chat_id.to_string(),
    };
    let value = match im::read_meta(app, channel, query).await {
        Ok(v) => v,
        Err(err) => {
            if is_negative_err(&err) {
                mark_chat_negative(app, channel.id, chat_id, now).await;
            }
            return None;
        }
    };
    if is_negative_code(&value) {
        mark_chat_negative(app, channel.id, chat_id, now).await;
        return None;
    }
    if value.get("code").and_then(|v| v.as_i64()) != Some(0) {
        return None;
    }
    let data = value.get("data")?;
    Some((
        clean_str(data.get("name").and_then(|v| v.as_str())),
        normalize_chat_type(data),
    ))
}

async fn store_member_items(
    app: &App,
    channel_id: ChannelId,
    items: &[serde_json::Value],
    fetched: &str,
    found: &mut HashMap<String, String>,
) {
    let db = app.db.lock().await;
    for item in items {
        let Some(open_id) = clean_str(item.get("member_id").and_then(|v| v.as_str())) else {
            continue;
        };
        let Some(display_name) = clean_str(item.get("name").and_then(|v| v.as_str())) else {
            continue;
        };
        let entry = ChannelIdentity {
            channel_id,
            open_id: open_id.clone(),
            display_name: Some(display_name.clone()),
            fetched_at: Some(fetched.to_string()),
            negative_until: None,
        };
        let _ = db.upsert_channel_identity(&entry);
        let _ = db.backfill_ingress_sender_names(channel_id, &open_id, &display_name);
        found.insert(open_id, display_name);
    }
}

async fn fetch_members(
    app: &App,
    channel: &Channel,
    chat_id: &str,
    now: OffsetDateTime,
) -> HashMap<String, String> {
    let fetched = rfc3339(now);
    let mut found = HashMap::new();
    let mut page_token: Option<String> = None;
    for _ in 0..MAX_MEMBER_PAGES {
        let query = ImReadQuery::ListChatMembers {
            chat_id: chat_id.to_string(),
            member_id_type: Some("open_id".into()),
            page_size: Some(100),
            page_token: page_token.clone(),
        };
        let Ok(value) = im::read_meta(app, channel, query).await else {
            break;
        };
        if is_negative_code(&value) || value.get("code").and_then(|v| v.as_i64()) != Some(0) {
            break;
        }
        let Some(data) = value.get("data") else {
            break;
        };
        if let Some(items) = data.get("items").and_then(|v| v.as_array()) {
            store_member_items(app, channel.id, items, &fetched, &mut found).await;
        }
        let has_more = data
            .get("has_more")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let next = clean_str(data.get("page_token").and_then(|v| v.as_str()));
        if !has_more || next.is_none() {
            break;
        }
        page_token = next;
    }
    found
}

async fn fetch_user_fallback(
    app: &App,
    channel: &Channel,
    open_id: &str,
    now: OffsetDateTime,
) -> Option<String> {
    let query = ImReadQuery::GetUser {
        open_id: open_id.to_string(),
        user_id_type: Some("open_id".into()),
    };
    let value = match im::read_meta(app, channel, query).await {
        Ok(v) => v,
        Err(err) => {
            if is_negative_err(&err) {
                mark_identity_negative(app, channel.id, open_id, now).await;
            }
            return None;
        }
    };
    if is_negative_code(&value) {
        mark_identity_negative(app, channel.id, open_id, now).await;
        return None;
    }
    if value.get("code").and_then(|v| v.as_i64()) != Some(0) {
        return None;
    }
    let name = clean_str(
        value
            .pointer("/data/user/name")
            .or_else(|| value.pointer("/data/name"))
            .and_then(|v| v.as_str()),
    )?;
    let entry = ChannelIdentity {
        channel_id: channel.id,
        open_id: open_id.to_string(),
        display_name: Some(name.clone()),
        fetched_at: Some(rfc3339(now)),
        negative_until: None,
    };
    let db = app.db.lock().await;
    let _ = db.upsert_channel_identity(&entry);
    let _ = db.backfill_ingress_sender_names(channel.id, open_id, &name);
    Some(name)
}

fn pick_p2p_peer(
    channel: &Channel,
    members: &HashMap<String, String>,
    targets: &[String],
) -> (Option<String>, Option<String>) {
    let bot = channel.bot_open_id.as_deref();
    for target in targets {
        if bot != Some(target.as_str())
            && let Some(name) = members.get(target)
        {
            return (Some(target.clone()), Some(name.clone()));
        }
    }
    if let Some((id, name)) = members
        .iter()
        .find(|(id, _)| bot != Some(id.as_str()))
        .map(|(id, name)| (id.clone(), name.clone()))
    {
        return (Some(id), Some(name));
    }
    let fallback_id = targets.iter().find(|id| bot != Some(id.as_str())).cloned();
    (fallback_id, None)
}

async fn resolve_fallback_name(
    app: &App,
    channel_id: ChannelId,
    peer_id: &str,
    fallback_names: &HashMap<String, String>,
) -> Option<String> {
    if let Some(name) = fallback_names.get(peer_id) {
        return Some(name.clone());
    }
    let db = app.db.lock().await;
    db.get_channel_identity(channel_id, peer_id)
        .ok()
        .flatten()
        .and_then(|i| i.display_name)
}

pub async fn resolve_chat(app: &App, channel: &Channel, chat_id: &str, targets: &[String]) {
    if channel.is_retired() || !channel.has_credentials || chat_id.trim().is_empty() {
        return;
    }
    let now = Clock::now_utc();
    let existing_chat = {
        let db = app.db.lock().await;
        db.get_channel_chat(channel.id, chat_id).ok().flatten()
    };
    let chat_fresh = existing_chat
        .as_ref()
        .is_some_and(|c| is_fresh(c.fetched_at.as_deref(), c.negative_until.as_deref(), now));
    let (mut chat_name, mut chat_type) = if chat_fresh {
        (None, None)
    } else {
        fetch_chat(app, channel, chat_id, now)
            .await
            .unwrap_or((None, None))
    };
    let members = fetch_members(app, channel, chat_id, now).await;
    let unresolved = collect_unresolved(app, channel.id, targets, &members, now).await;
    let mut fallback_names = HashMap::new();
    for open_id in unresolved {
        if let Some(name) = fetch_user_fallback(app, channel, &open_id, now).await {
            fallback_names.insert(open_id, name);
        }
    }
    chat_type = chat_type.or_else(|| existing_chat.as_ref().and_then(|c| c.chat_type.clone()));
    chat_name = chat_name.or_else(|| existing_chat.as_ref().and_then(|c| c.chat_name.clone()));
    let (mut peer_open_id, mut peer_name) = if chat_type.as_deref() == Some("p2p") {
        pick_p2p_peer(channel, &members, targets)
    } else {
        (None, None)
    };
    if chat_type.as_deref() == Some("p2p")
        && peer_name.is_none()
        && let Some(id) = peer_open_id.as_deref()
    {
        peer_name = resolve_fallback_name(app, channel.id, id, &fallback_names).await;
    }
    peer_open_id =
        peer_open_id.or_else(|| existing_chat.as_ref().and_then(|c| c.peer_open_id.clone()));
    peer_name = peer_name.or_else(|| existing_chat.as_ref().and_then(|c| c.peer_name.clone()));
    if chat_name.is_some() || chat_type.is_some() || peer_name.is_some() {
        let entry = ChannelChat {
            channel_id: channel.id,
            chat_id: chat_id.to_string(),
            chat_name,
            chat_type,
            peer_open_id,
            peer_name,
            fetched_at: Some(rfc3339(now)),
            negative_until: None,
            tags: Vec::new(),
            chat_kind: None,
            purpose: None,
            linked_group_id: None,
            trust: ProfileTrust::Inferred,
        };
        let db = app.db.lock().await;
        let _ = db.upsert_channel_chat(&entry);
    }
}

async fn collect_unresolved(
    app: &App,
    channel_id: ChannelId,
    targets: &[String],
    members: &HashMap<String, String>,
    now: OffsetDateTime,
) -> Vec<String> {
    let mut unresolved = Vec::new();
    let db = app.db.lock().await;
    for open_id in targets {
        if members.contains_key(open_id) || open_id.trim().is_empty() {
            continue;
        }
        let cached = db.get_channel_identity(channel_id, open_id).ok().flatten();
        let fresh = cached
            .as_ref()
            .is_some_and(|i| is_fresh(i.fetched_at.as_deref(), i.negative_until.as_deref(), now));
        if !fresh {
            unresolved.push(open_id.clone());
        }
    }
    unresolved
}

pub async fn on_ingress(app: &App, channel: &Channel, event: &mut IngressEvent) {
    let now = Clock::now_utc();
    let (cached_name, need_fetch) = {
        let db = app.db.lock().await;
        let chat = db
            .get_channel_chat(channel.id, &event.chat_id)
            .ok()
            .flatten();
        let identity = db
            .get_channel_identity(channel.id, &event.sender_id)
            .ok()
            .flatten();
        let name = identity
            .as_ref()
            .filter(|i| has_positive_fresh(i.fetched_at.as_deref(), now))
            .and_then(|i| i.display_name.clone());
        let chat_fresh = chat
            .as_ref()
            .is_some_and(|c| is_fresh(c.fetched_at.as_deref(), c.negative_until.as_deref(), now));
        let id_fresh = identity
            .as_ref()
            .is_some_and(|i| is_fresh(i.fetched_at.as_deref(), i.negative_until.as_deref(), now));
        (name, !chat_fresh || !id_fresh)
    };
    if event
        .sender_name
        .as_deref()
        .is_none_or(|s| s.trim().is_empty())
        && let Some(name) = cached_name
    {
        event.sender_name = Some(name);
    }
    if need_fetch && channel.has_credentials && !channel.is_retired() {
        let owned = app.clone();
        let ch = channel.clone();
        let chat_id = event.chat_id.clone();
        let sender_id = event.sender_id.clone();
        tokio::spawn(async move {
            resolve_chat(&owned, &ch, &chat_id, &[sender_id]).await;
        });
    }
}

struct ActiveGuard {
    set: Arc<Mutex<HashSet<ChannelId>>>,
    id: ChannelId,
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        let set = self.set.clone();
        let id = self.id;
        tokio::spawn(async move {
            set.lock().await.remove(&id);
        });
    }
}

pub fn spawn_backfill(app: App, channel_id: ChannelId) {
    tokio::spawn(async move {
        let set = active_channels().clone();
        {
            let mut guard = set.lock().await;
            if !guard.insert(channel_id) {
                return;
            }
        }
        let _active = ActiveGuard {
            set,
            id: channel_id,
        };
        let (channel, items) = {
            let db = app.db.lock().await;
            let Ok(Some(ch)) = db.get_channel(channel_id) else {
                return;
            };
            if ch.is_retired() || !ch.has_credentials {
                return;
            }
            let items = db
                .pending_identity_backfill(channel_id, Clock::now_utc())
                .unwrap_or_default();
            (ch, items)
        };
        let delay = std::time::Duration::from_millis(BACKFILL_DELAY.whole_milliseconds() as u64);
        for (idx, (chat_id, open_ids)) in items.into_iter().enumerate() {
            if idx > 0 {
                tokio::time::sleep(delay).await;
            }
            resolve_chat(&app, &channel, &chat_id, &open_ids).await;
        }
    });
}

pub fn spawn_startup_backfill(app: App) {
    tokio::spawn(async move {
        let ids: Vec<ChannelId> = {
            let db = app.db.lock().await;
            db.list_channels()
                .unwrap_or_default()
                .into_iter()
                .filter(|c| !c.is_retired() && c.has_credentials)
                .map(|c| c.id)
                .collect()
        };
        for id in ids {
            spawn_backfill(app.clone(), id);
        }
    });
}
