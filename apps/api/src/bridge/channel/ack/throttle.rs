use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use workshop_core::{ChannelId, IngressEvent, Turn};

const WINDOW: Duration = Duration::from_secs(120);

#[derive(Clone)]
struct Entry {
    until: Instant,
    pending: Vec<String>,
}

pub(crate) struct Decision {
    pub wake: bool,
    pub digest: Option<String>,
}

static STATE: OnceLock<Mutex<HashMap<(ChannelId, String), Entry>>> = OnceLock::new();

fn state() -> &'static Mutex<HashMap<(ChannelId, String), Entry>> {
    STATE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn prune(now: Instant, entries: &mut HashMap<(ChannelId, String), Entry>) {
    entries.retain(|_, item| item.until > now);
}

fn bypass(event: &IngressEvent) -> bool {
    event.mentioned_bot
        || event.direct_bot_reply
        || event.chat_type == "p2p"
        || event.sender_type.eq_ignore_ascii_case("human")
        || [
            "awaiting_confirm",
            "blocked",
            "decide",
            "intake_",
            "escalat",
        ]
        .iter()
        .any(|word| event.text.to_ascii_lowercase().contains(word))
}

pub(crate) fn allow(event: &IngressEvent) -> Decision {
    if bypass(event) {
        return Decision {
            wake: true,
            digest: take(event),
        };
    }
    let now = Instant::now();
    let mut entries = state().lock().unwrap();
    let key = (event.channel_id, event.chat_id.clone());
    entries.retain(|candidate, item| candidate == &key || item.until > now);
    let Some(item) = entries.get(&key) else {
        return Decision {
            wake: true,
            digest: None,
        };
    };
    if item.until <= now {
        let digest = format_digest(
            entries
                .remove(&key)
                .map(|item| item.pending)
                .unwrap_or_default(),
        );
        return Decision { wake: true, digest };
    }
    let item = entries.get_mut(&key).unwrap();
    if item.pending.len() < 10 {
        let summary = format!(
            "{}: {}",
            event.sender_name.as_deref().unwrap_or(&event.sender_id),
            event.text.trim()
        );
        item.pending.push(summary.chars().take(160).collect());
    }
    crate::bridge::log::log_line(
        "channel",
        &format!(
            "channel_wake_throttled channel_id={} chat_id={} pending={}",
            event.channel_id,
            event.chat_id,
            item.pending.len()
        ),
    );
    Decision {
        wake: false,
        digest: None,
    }
}

fn take(event: &IngressEvent) -> Option<String> {
    let mut entries = state().lock().unwrap();
    format_digest(
        entries
            .remove(&(event.channel_id, event.chat_id.clone()))
            .map(|item| item.pending)
            .unwrap_or_default(),
    )
}

fn format_digest(items: Vec<String>) -> Option<String> {
    (!items.is_empty()).then(|| {
        format!(
            "[throttled_digest count={}]\n{}",
            items.len(),
            items.join("\n")
        )
    })
}

pub(crate) fn record(turn: &Turn) {
    if !super::callback::is_channel_wake(turn) {
        return;
    }
    let Some((channel_id, chat_id)) = super::callback::channel_thread(turn) else {
        return;
    };
    let log_chat_id = chat_id.clone();
    let key = (channel_id, chat_id);
    let now = Instant::now();
    let mut entries = state().lock().unwrap();
    prune(now, &mut entries);
    if turn.tool_count > 0 || super::callback::classify_channel_wake_action(turn) == Some(true) {
        entries.remove(&key);
        return;
    }
    entries.insert(
        key,
        Entry {
            until: now + WINDOW,
            pending: Vec::new(),
        },
    );
    crate::bridge::log::log_line(
        "channel",
        &format!(
            "channel_zero_action_cooldown channel_id={} chat_id={} ttl_secs=120",
            channel_id, log_chat_id
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use workshop_core::{
        AgentId, ChannelId, GroupId, HarnessKind, IngressEvent, IngressStatus, LeaseId, TokenUsage,
        Turn, TurnId, TurnOrigin, TurnState,
    };

    fn event(channel_id: ChannelId, mentioned_bot: bool) -> IngressEvent {
        IngressEvent {
            id: workshop_core::IngressId::new(),
            channel_id,
            external_id: "m".into(),
            chat_id: "c".into(),
            chat_type: "group".into(),
            root_id: None,
            parent_id: None,
            anchor_key: String::new(),
            sender_id: "u".into(),
            sender_name: None,
            sender_type: "user".into(),
            mentions: Vec::new(),
            mentioned_bot,
            direct_bot_reply: false,
            text: "hello".into(),
            raw_event_type: String::new(),
            msg_type: None,
            raw_payload_json: None,
            risk_flags: Vec::new(),
            matched_route_ids: Vec::new(),
            posted_group_ids: Vec::new(),
            status: IngressStatus::Recorded,
            disposition_reason: None,
            matched_rule_id: None,
            ack_reaction_id: None,
            live_message_id: None,
            live_stages: Vec::new(),
            created_at: crate::Clock::now_utc(),
        }
    }

    #[test]
    fn mention_bypasses() {
        let item = event(ChannelId::new(), true);
        assert!(allow(&item).wake);
    }

    fn turn(channel_id: ChannelId, chat_id: &str, tool_count: u64) -> Turn {
        Turn {
            id: TurnId::new(),
            group_id: GroupId::new(),
            agent_id: AgentId::new(),
            lease_id: LeaseId::new(),
            template_id: None,
            harness: HarnessKind::Codex,
            model: "test".into(),
            state: TurnState::Completed,
            origin: TurnOrigin::Board,
            source_label: Some("Ingress Callback".into()),
            source_ref: None,
            trigger_task_id: None,
            prompt: format!("<workshop-channel channel_id=\"{channel_id}\" chat_id=\"{chat_id}\">"),
            steers: Vec::new(),
            output: String::new(),
            tools: Vec::new(),
            tool_outputs: Vec::new(),
            tool_count,
            stdout_bytes: 0,
            usage: TokenUsage::default(),
            started_at: crate::Clock::now_utc(),
            ended_at: Some(crate::Clock::now_utc()),
            ops_summary: None,
            error: None,
        }
    }

    #[test]
    fn zero_action_buffers_and_bypass_drains() {
        let channel = ChannelId::new();
        let item = event(channel, false);
        record(&turn(channel, "c", 0));
        assert!(!allow(&item).wake);
        let bypassed = event(channel, true);
        assert!(allow(&bypassed).wake);
    }

    #[test]
    fn real_action_clears_cooldown() {
        let channel = ChannelId::new();
        let item = event(channel, false);
        record(&turn(channel, "c", 0));
        assert!(!allow(&item).wake);
        record(&turn(channel, "c", 1));
        assert!(allow(&item).wake);
    }

    #[test]
    fn direct_reply_bypasses_and_drains() {
        let channel = ChannelId::new();
        let mut item = event(channel, false);
        record(&turn(channel, "c", 0));
        assert!(!allow(&item).wake);
        item.direct_bot_reply = true;
        assert!(allow(&item).digest.is_some());
    }
}
