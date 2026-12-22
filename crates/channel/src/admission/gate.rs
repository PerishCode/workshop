use crate::DeliveryAction;
use std::env;
use workshop_core::{DraftTarget, GateDecision, RedlinePolicy};

pub fn gate_content(title: Option<&str>, markdown: &str) -> GateDecision {
    let content = format!("{}\n{}", title.unwrap_or_default(), markdown);
    if content.contains("<at user_id=\"all\">")
        || content.contains("@all")
        || content.contains("@所有人")
    {
        return GateDecision::Block {
            code: "forbidden_mention".into(),
            reason: "mentions to all recipients are forbidden".into(),
        };
    }
    let patterns = [
        "sk-[A-Za-z0-9_-]{16,}",
        "cli_[a-z0-9]{12,}",
        "AKIA[0-9A-Z]{16}",
        "pem_private_key",
        "ghp_[A-Za-z0-9]{20,}",
        "xox[baprs]-[A-Za-z0-9-]{10,}",
        "Bearer [A-Za-z0-9._-]{20,}",
    ];
    if patterns
        .iter()
        .any(|pattern| secret_match(pattern, &content))
    {
        return GateDecision::Block {
            code: "secret_detected".into(),
            reason: "content contains a secret-like literal".into(),
        };
    }
    GateDecision::Allow
}

pub fn gate_target(target: &DraftTarget) -> GateDecision {
    let id = match target {
        DraftTarget::SendMessage { receive_id, .. } => receive_id,
        DraftTarget::ReplyMessage { message_id, .. } => message_id,
    };
    if id.trim().is_empty() || denied(id) {
        GateDecision::Block {
            code: "forbidden_recipient".into(),
            reason: "recipient is forbidden".into(),
        }
    } else {
        GateDecision::Allow
    }
}

pub fn gate_action(action: &DeliveryAction) -> GateDecision {
    let (target, content) = match action {
        DeliveryAction::SendMessage {
            receive_id,
            receive_id_type,
            content,
            ..
        } => (
            DraftTarget::SendMessage {
                receive_id_type: receive_id_type.clone(),
                receive_id: receive_id.clone(),
            },
            content.clone(),
        ),
        DeliveryAction::ReplyMessage {
            message_id,
            content,
            reply_in_thread,
            ..
        } => (
            DraftTarget::ReplyMessage {
                message_id: message_id.clone(),
                reply_in_thread: *reply_in_thread,
            },
            content.clone(),
        ),
        DeliveryAction::EditMessage {
            message_id,
            content,
            ..
        } => (
            DraftTarget::ReplyMessage {
                message_id: message_id.clone(),
                reply_in_thread: false,
            },
            content.clone(),
        ),
        DeliveryAction::PatchCard { message_id, card } => (
            DraftTarget::ReplyMessage {
                message_id: message_id.clone(),
                reply_in_thread: false,
            },
            card.to_string(),
        ),
        _ => return GateDecision::Allow,
    };
    match gate_content(None, &content) {
        GateDecision::Allow => gate_target(&target),
        value => value,
    }
}

fn denied(id: &str) -> bool {
    env::var("WORKSHOP_CHANNEL_DENY_TARGETS")
        .ok()
        .map(|value| value.split(',').map(str::trim).any(|item| item == id))
        .unwrap_or(false)
}

fn secret_match(pattern: &str, content: &str) -> bool {
    if pattern == "pem_private_key" {
        let head = concat!("-----", "BEGIN ");
        let tail = concat!("PRIVATE ", "KEY-----");
        return content
            .lines()
            .any(|line| line.trim_start().starts_with(head) && line.contains(tail));
    }
    if pattern.starts_with("Bearer ") {
        return content
            .split_whitespace()
            .any(|word| word.starts_with("Bearer ") && word.len() >= 27);
    }
    let (prefix, minimum) = if pattern.starts_with("sk-") {
        ("sk-", 16)
    } else if pattern.starts_with("cli_") {
        ("cli_", 12)
    } else if pattern.starts_with("AKIA") {
        ("AKIA", 16)
    } else if pattern.starts_with("ghp_") {
        ("ghp_", 20)
    } else {
        ("xox", 10)
    };
    content
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
        .any(|word| word.starts_with(prefix) && word[prefix.len()..].len() >= minimum)
}

pub fn policy() -> RedlinePolicy {
    RedlinePolicy::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocks_mentions_and_secrets_without_echoing() {
        assert!(
            matches!(gate_content(None, "hello @all"), GateDecision::Block { code, .. } if code == "forbidden_mention")
        );
        assert!(
            matches!(gate_content(None, "sk-abcdefghijklmnop"), GateDecision::Block { code, reason } if code == "secret_detected" && !reason.contains("sk-"))
        );
    }
    #[test]
    fn blocks_empty_target() {
        let target = DraftTarget::SendMessage {
            receive_id_type: "chat_id".into(),
            receive_id: "".into(),
        };
        assert!(
            matches!(gate_target(&target), GateDecision::Block { code, .. } if code == "forbidden_recipient")
        );
    }
    #[test]
    fn blocks_denied_target_and_keeps_policy_generic() {
        unsafe { env::set_var("WORKSHOP_CHANNEL_DENY_TARGETS", "chat-demo") };
        let target = DraftTarget::SendMessage {
            receive_id_type: "chat_id".into(),
            receive_id: "chat-demo".into(),
        };
        assert!(
            matches!(gate_target(&target), GateDecision::Block { code, .. } if code == "forbidden_recipient")
        );
        unsafe { env::remove_var("WORKSHOP_CHANNEL_DENY_TARGETS") };
        assert_eq!(policy().cooldown_secs, 300);
    }
}
