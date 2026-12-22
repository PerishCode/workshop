use std::collections::HashMap;
use time::{Duration, OffsetDateTime};
use workshop_core::{IngressEvent, RuleId, StaticRule, normalize_mentions};

fn strip_mentions(event: &IngressEvent) -> String {
    let mut stripped = event.text.clone();
    for mention in &event.mentions {
        stripped = stripped.replace(&mention.key, " ");
    }
    stripped.trim().to_string()
}

fn matches_prefix_candidate(candidate: &str, prefix: &str) -> bool {
    let text = candidate.trim();
    let pfx = prefix.trim();
    if pfx.is_empty() {
        return true;
    }
    let lower_text = text.to_ascii_lowercase();
    let lower_pfx = pfx.to_ascii_lowercase();
    if !lower_text.starts_with(&lower_pfx) {
        return false;
    }
    if pfx.starts_with('/') || pfx.starts_with('!') {
        let rest = &lower_text[lower_pfx.len()..];
        return rest.is_empty() || rest.starts_with(char::is_whitespace);
    }
    true
}

fn matches_prefix(event: &IngressEvent, prefix: &str) -> bool {
    matches_prefix_candidate(&event.text, prefix)
        || matches_prefix_candidate(&strip_mentions(event), prefix)
}

fn matches_keyword(event: &IngressEvent, keyword: &str) -> bool {
    let needle = keyword.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return true;
    }
    let normalized = normalize_mentions(&event.text, &event.mentions);
    event.text.to_ascii_lowercase().contains(&needle)
        || normalized.to_ascii_lowercase().contains(&needle)
}

fn rule_matches(rule: &StaticRule, event: &IngressEvent) -> bool {
    if !rule.enabled || rule.channel_id != event.channel_id {
        return false;
    }
    if let Some(chat_type) = rule.chat_type.as_deref() {
        if !chat_type
            .trim()
            .eq_ignore_ascii_case(event.chat_type.trim())
        {
            return false;
        }
    }
    if let Some(chat_id) = rule.chat_id.as_deref() {
        if chat_id != event.chat_id {
            return false;
        }
    }
    if let Some(sender_id) = rule.sender_id.as_deref() {
        if sender_id != event.sender_id {
            return false;
        }
    }
    if let Some(prefix) = rule.prefix.as_deref() {
        if !matches_prefix(event, prefix) {
            return false;
        }
    }
    if let Some(keyword) = rule.keyword.as_deref() {
        if !matches_keyword(event, keyword) {
            return false;
        }
    }
    true
}

pub fn select_rule<'a>(event: &IngressEvent, rules: &'a [StaticRule]) -> Option<&'a StaticRule> {
    let mut matched: Vec<&StaticRule> = rules
        .iter()
        .filter(|rule| rule_matches(rule, event))
        .collect();
    matched.sort_by_key(|rule| (rule.priority, rule.created_at, rule.id));
    matched.into_iter().next()
}

#[derive(Default)]
pub struct RuleCooldown {
    sent: HashMap<(RuleId, String, String), OffsetDateTime>,
}

impl RuleCooldown {
    pub fn allow_reply(
        &mut self,
        rule_id: RuleId,
        chat_id: &str,
        sender_id: &str,
        cooldown_secs: u64,
        now: OffsetDateTime,
    ) -> bool {
        if cooldown_secs == 0 {
            return true;
        }
        let key = (rule_id, chat_id.to_string(), sender_id.to_string());
        let span = Duration::seconds(cooldown_secs as i64);
        if let Some(prev) = self.sent.get(&key) {
            if now < *prev + span {
                return false;
            }
        }
        self.sent.insert(key, now);
        true
    }
}
