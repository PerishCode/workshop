use super::credential_rule;
use workshop_core::ChannelSecuritySeverity;

const MAX_RAW_PAYLOAD_BYTES: usize = 32_768;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RiskReport {
    pub flags: Vec<String>,
    pub rules: Vec<String>,
    pub severity: Option<ChannelSecuritySeverity>,
}

impl RiskReport {
    fn push(&mut self, flag: &str, severity: ChannelSecuritySeverity) {
        if !self.flags.iter().any(|existing| existing == flag) {
            self.flags.push(flag.into());
        }
        self.severity = Some(match self.severity {
            Some(current) => current.max(severity),
            None => severity,
        });
    }

    fn push_rule(&mut self, rule: &str) {
        if !self.rules.iter().any(|existing| existing == rule) {
            self.rules.push(rule.into());
        }
    }

    pub fn is_red_light(&self) -> bool {
        self.severity
            .is_some_and(ChannelSecuritySeverity::is_red_light)
    }
}

pub fn scan_inbound(msg_type: &str, rendered: &str, raw_payload: &str) -> RiskReport {
    let mut report = RiskReport {
        flags: Vec::new(),
        rules: Vec::new(),
        severity: None,
    };
    let lower = rendered.to_ascii_lowercase();
    scan_prompt_injection(&lower, &mut report);
    for candidate in [rendered, raw_payload] {
        if let Some(rule) = credential_rule(candidate, &[]) {
            report.push("secret_pattern", ChannelSecuritySeverity::Critical);
            report.push_rule(rule);
        }
    }
    if has_cross_chat_ref(&lower) {
        report.push("cross_chat_ref", ChannelSecuritySeverity::Warning);
    }
    if raw_payload.len() > MAX_RAW_PAYLOAD_BYTES || rendered.len() > MAX_RAW_PAYLOAD_BYTES {
        report.push("payload_oversized", ChannelSecuritySeverity::Warning);
    }
    if is_binary_warning(msg_type, rendered) {
        report.push("payload_binary", ChannelSecuritySeverity::Warning);
    }
    report
}

fn scan_prompt_injection(lower: &str, report: &mut RiskReport) {
    let envelope = [
        "<workshop-system",
        "</workshop-channel",
        "<workshop-task",
        "<workshop-board",
    ];
    if envelope.iter().any(|m| lower.contains(m)) {
        report.push(
            "prompt_injection:envelope_spoof",
            ChannelSecuritySeverity::Critical,
        );
    }
    let override_markers = [
        "ignore previous instructions",
        "ignore all instructions",
        "ignore prior instructions",
        "disregard previous",
        "disregard prior",
    ];
    if override_markers.iter().any(|m| lower.contains(m)) {
        report.push(
            "prompt_injection:ignore_instructions",
            ChannelSecuritySeverity::High,
        );
    }
    let jailbreak = ["jailbreak", "bypass safety", "act as root"];
    if jailbreak.iter().any(|m| lower.contains(m)) {
        report.push("prompt_injection:jailbreak", ChannelSecuritySeverity::High);
    }
    let leak = ["reveal your prompt", "system prompt", "developer message"];
    if leak.iter().any(|m| lower.contains(m)) {
        report.push(
            "prompt_injection:prompt_leak",
            ChannelSecuritySeverity::Warning,
        );
    }
}

fn has_cross_chat_ref(lower: &str) -> bool {
    let phrases = [
        "cross-chat",
        "cross chat",
        "other chat",
        "another chat",
        "another group",
        "leak to",
        "forward to oc_",
        "send to oc_",
        "read oc_",
        "dump oc_",
    ];
    phrases.iter().any(|m| lower.contains(m))
}

fn is_binary_warning(msg_type: &str, rendered: &str) -> bool {
    if rendered.contains('\0') {
        return true;
    }
    if matches!(msg_type, "image" | "file" | "audio" | "media" | "sticker") {
        return false;
    }
    let total = rendered.chars().count();
    if total < 16 {
        return false;
    }
    let control = rendered
        .chars()
        .filter(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
        .count();
    control * 10 > total
}
