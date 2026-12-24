pub mod ack;
mod breaker;
pub mod burst;
pub mod gate;
mod rule;
pub mod signal;
#[cfg(test)]
mod tests;

pub use ack::pure_ack;
pub use breaker::{BreakerOutcome, QuotaMinimum, min_quota_pct};
pub use gate::{gate_action, gate_content, gate_target};
pub use rule::select_rule;

use breaker::BreakerState;
use rule::RuleCooldown;
use time::OffsetDateTime;
use workshop_core::{
    AdmissionCounts, BreakerConfig, ChannelId, ChannelRoute, CircuitStatus, IngressEvent,
    IngressStatus, RuleAction, RuleId, StaticRule,
};

const CIRCUIT_DEGRADE_REPLY: &str = "当前通道触发流控保护，本条消息暂未进入处理队列，请稍后再试。";
const QUOTA_DEGRADE_REPLY: &str =
    "当前模型配额已触发保护阈值，本条消息暂未进入处理队列，请稍后重试。";

fn blocked_decision(
    reason: String,
    reply: Option<String>,
    suppressed: bool,
    cooldown_until: Option<OffsetDateTime>,
) -> AdmissionDecision {
    AdmissionDecision::CircuitBlocked {
        reason,
        reply,
        suppressed,
        cooldown_until,
    }
}

fn quota_decision(
    reason: String,
    reply: Option<String>,
    suppressed: bool,
    quota_min_pct: f64,
) -> AdmissionDecision {
    AdmissionDecision::QuotaShed {
        reason,
        reply,
        suppressed,
        quota_min_pct,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticPayload {
    pub text: Option<String>,
    pub card_json: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AdmissionDecision {
    StaticReply {
        rule_id: RuleId,
        payload: Option<StaticPayload>,
        suppressed: bool,
    },
    DropSilent {
        rule_id: RuleId,
    },
    Quarantined {
        reply: Option<String>,
        suppressed: bool,
    },
    CircuitBlocked {
        reason: String,
        reply: Option<String>,
        suppressed: bool,
        cooldown_until: Option<OffsetDateTime>,
    },
    QuotaShed {
        reason: String,
        reply: Option<String>,
        suppressed: bool,
        quota_min_pct: f64,
    },
    AllowWake {
        matched_rule_id: Option<RuleId>,
        silent_candidate: bool,
    },
}

impl AdmissionDecision {
    pub fn ingress_status(&self) -> IngressStatus {
        match self {
            Self::StaticReply { .. } => IngressStatus::Handled0Token,
            Self::DropSilent { .. } => IngressStatus::DroppedSilent,
            Self::Quarantined { .. } => IngressStatus::Quarantined,
            Self::CircuitBlocked { .. } => IngressStatus::CircuitBlocked,
            Self::QuotaShed { .. } => IngressStatus::QuotaShed,
            Self::AllowWake { .. } => IngressStatus::Woke,
        }
    }

    pub fn static_payload(&self) -> Option<StaticPayload> {
        match self {
            Self::StaticReply { payload, .. } => payload.clone(),
            Self::Quarantined { reply, .. }
            | Self::CircuitBlocked { reply, .. }
            | Self::QuotaShed { reply, .. } => reply.clone().map(|text| StaticPayload {
                text: Some(text),
                card_json: None,
            }),
            Self::DropSilent { .. } | Self::AllowWake { .. } => None,
        }
    }

    pub fn disposition_reason(&self) -> Option<String> {
        match self {
            Self::StaticReply { suppressed, .. } => Some(if *suppressed {
                "static_reply_cooldown_suppressed".into()
            } else {
                "static_reply".into()
            }),
            Self::DropSilent { .. } => Some("drop_silent".into()),
            Self::Quarantined { suppressed, .. } => Some(if *suppressed {
                "quarantined_cooldown_suppressed".into()
            } else {
                "quarantined_no_allow_wake".into()
            }),
            Self::CircuitBlocked {
                reason, suppressed, ..
            }
            | Self::QuotaShed {
                reason, suppressed, ..
            } => Some(if *suppressed {
                format!("{reason} (reply suppressed)")
            } else {
                reason.clone()
            }),
            Self::AllowWake { .. } => None,
        }
    }

    pub fn matched_rule_id(&self) -> Option<RuleId> {
        match self {
            Self::StaticReply { rule_id, .. } | Self::DropSilent { rule_id } => Some(*rule_id),
            Self::AllowWake {
                matched_rule_id, ..
            } => *matched_rule_id,
            Self::Quarantined { .. } | Self::CircuitBlocked { .. } | Self::QuotaShed { .. } => None,
        }
    }
}

enum RuleEval {
    Decided(AdmissionDecision),
    Continue(Option<RuleId>),
}

#[derive(Default)]
pub struct AdmissionEngine {
    rules: RuleCooldown,
    breaker: BreakerState,
}

impl AdmissionEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset_channel(&mut self, channel_id: ChannelId) {
        self.breaker.reset_channel(channel_id);
    }

    pub fn status(
        &self,
        config: &BreakerConfig,
        counts: AdmissionCounts,
        quota_min_pct: Option<f64>,
        now: OffsetDateTime,
    ) -> CircuitStatus {
        self.status_with_quota(
            config,
            counts,
            quota_min_pct.map(|remaining_pct| QuotaMinimum {
                remaining_pct,
                pool: None,
            }),
            now,
        )
    }

    pub fn status_with_quota(
        &self,
        config: &BreakerConfig,
        counts: AdmissionCounts,
        quota_minimum: Option<QuotaMinimum>,
        now: OffsetDateTime,
    ) -> CircuitStatus {
        self.breaker
            .status(config, counts, quota_minimum.as_ref(), now)
    }

    pub fn evaluate(
        &mut self,
        event: &IngressEvent,
        rules: &[StaticRule],
        matched_routes: &[ChannelRoute],
        config: &BreakerConfig,
        quota_min_pct: Option<f64>,
        now: OffsetDateTime,
    ) -> AdmissionDecision {
        self.evaluate_with_quota(
            event,
            rules,
            matched_routes,
            config,
            quota_min_pct.map(|remaining_pct| QuotaMinimum {
                remaining_pct,
                pool: None,
            }),
            now,
        )
    }

    pub fn evaluate_with_quota(
        &mut self,
        event: &IngressEvent,
        rules: &[StaticRule],
        matched_routes: &[ChannelRoute],
        config: &BreakerConfig,
        quota_minimum: Option<QuotaMinimum>,
        now: OffsetDateTime,
    ) -> AdmissionDecision {
        if event.direct_bot_reply && workshop_core::direct_reply_ack(&event.text) {
            return AdmissionDecision::Quarantined {
                reply: None,
                suppressed: false,
            };
        }
        let passed_rule = match self.apply_rule(event, rules, now) {
            RuleEval::Decided(decision) => return decision,
            RuleEval::Continue(rule_id) => rule_id,
        };
        if !matched_routes.iter().any(|r| r.allow_wake) {
            let (reply, suppressed) = self.gated_notice(
                "quarantine",
                config.channel_id,
                &event.chat_id,
                config.quarantine_reply.as_deref(),
                config.reply_cooldown_secs,
                now,
            );
            return AdmissionDecision::Quarantined { reply, suppressed };
        }
        let outcome = self
            .breaker
            .check_and_record(event, config, quota_minimum.as_ref(), now);
        self.apply_breaker(outcome, passed_rule, event, config, now)
    }

    fn apply_breaker(
        &mut self,
        outcome: BreakerOutcome,
        matched_rule_id: Option<RuleId>,
        event: &IngressEvent,
        config: &BreakerConfig,
        now: OffsetDateTime,
    ) -> AdmissionDecision {
        if matches!(outcome, BreakerOutcome::Allowed) {
            return AdmissionDecision::AllowWake {
                matched_rule_id,
                silent_candidate: event.direct_bot_reply,
            };
        }
        match outcome {
            BreakerOutcome::CircuitBlocked {
                reason,
                cooldown_until,
            } => {
                let fallback = CIRCUIT_DEGRADE_REPLY;
                let (reply, suppressed) = self.degrade_notice(event, config, fallback, now);
                blocked_decision(reason, reply, suppressed, cooldown_until)
            }
            BreakerOutcome::QuotaShed {
                reason,
                quota_min_pct,
            } => {
                let fallback = QUOTA_DEGRADE_REPLY;
                let (reply, suppressed) = self.degrade_notice(event, config, fallback, now);
                quota_decision(reason, reply, suppressed, quota_min_pct)
            }
            BreakerOutcome::Allowed => unreachable!(),
        }
    }

    fn degrade_notice(
        &mut self,
        event: &IngressEvent,
        config: &BreakerConfig,
        fallback: &str,
        now: OffsetDateTime,
    ) -> (Option<String>, bool) {
        if config.silent_degrade {
            return (None, false);
        }
        let template = config
            .degrade_reply
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(fallback);
        self.gated_notice(
            "degrade",
            config.channel_id,
            &event.chat_id,
            Some(template),
            config.reply_cooldown_secs,
            now,
        )
    }

    fn apply_rule(
        &mut self,
        event: &IngressEvent,
        rules: &[StaticRule],
        now: OffsetDateTime,
    ) -> RuleEval {
        let Some(rule) = select_rule(event, rules) else {
            return RuleEval::Continue(None);
        };
        match &rule.action {
            RuleAction::StaticReply { text, card_json } => {
                RuleEval::Decided(self.static_reply(rule, text, card_json, event, now))
            }
            RuleAction::DropSilent => {
                RuleEval::Decided(AdmissionDecision::DropSilent { rule_id: rule.id })
            }
            RuleAction::PassToBreaker => RuleEval::Continue(Some(rule.id)),
        }
    }

    fn static_reply(
        &mut self,
        rule: &StaticRule,
        text: &Option<String>,
        card_json: &Option<serde_json::Value>,
        event: &IngressEvent,
        now: OffsetDateTime,
    ) -> AdmissionDecision {
        let allowed = self.rules.allow_reply(
            rule.id,
            &event.chat_id,
            &event.sender_id,
            rule.cooldown_secs,
            now,
        );
        if !allowed {
            return AdmissionDecision::StaticReply {
                rule_id: rule.id,
                payload: None,
                suppressed: true,
            };
        }
        AdmissionDecision::StaticReply {
            rule_id: rule.id,
            payload: Some(StaticPayload {
                text: text.clone(),
                card_json: card_json.clone(),
            }),
            suppressed: false,
        }
    }

    fn gated_notice(
        &mut self,
        kind: &'static str,
        channel_id: ChannelId,
        chat_id: &str,
        template: Option<&str>,
        cooldown_secs: u64,
        now: OffsetDateTime,
    ) -> (Option<String>, bool) {
        let Some(text) = template.map(str::trim).filter(|v| !v.is_empty()) else {
            return (None, false);
        };
        if self
            .breaker
            .allow_notice(kind, channel_id, chat_id, cooldown_secs, now)
        {
            (Some(text.to_string()), false)
        } else {
            (None, true)
        }
    }
}
