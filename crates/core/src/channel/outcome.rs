use crate::{ActorKind, ChannelId, DeliveryStatus};
use time::OffsetDateTime;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeliveryReceipt {
    pub channel_id: ChannelId,
    pub intent_id: String,
    pub idempotency_key: String,
    pub external_message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
    pub target: String,
    pub actor: ActorKind,
    pub status: DeliveryStatus,
    pub code: Option<String>,
    pub summary: String,
    #[serde(with = "time::serde::rfc3339")]
    pub recorded_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DeliveryOutcome {
    Pending,
    Applied {
        external_message_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chat_id: Option<String>,
        receipt: DeliveryReceipt,
    },
    FailedTerminal {
        code: String,
        reason: String,
    },
    Unknown {
        reason: String,
        intent_id: String,
    },
    Cancelled,
}

impl DeliveryOutcome {
    pub fn status(&self) -> DeliveryStatus {
        match self {
            Self::Pending => DeliveryStatus::Pending,
            Self::Applied { .. } => DeliveryStatus::Applied,
            Self::FailedTerminal { .. } => DeliveryStatus::FailedTerminal,
            Self::Unknown { .. } => DeliveryStatus::Unknown,
            Self::Cancelled => DeliveryStatus::Cancelled,
        }
    }

    pub fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown { .. })
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Applied { .. } | Self::FailedTerminal { .. } | Self::Cancelled
        )
    }

    pub fn may_auto_retry(&self) -> bool {
        false
    }

    pub fn transition(self, next: Self) -> Result<Self, String> {
        match (&self, &next) {
            (Self::Pending, Self::Applied { .. })
            | (Self::Pending, Self::FailedTerminal { .. })
            | (Self::Pending, Self::Unknown { .. })
            | (Self::Pending, Self::Cancelled) => Ok(next),
            (Self::Unknown { .. }, Self::Pending) => {
                Err("unknown delivery outcome must never be blindly retried".into())
            }
            (Self::Unknown { .. }, _) => {
                Err("unknown delivery outcome requires explicit reconciliation".into())
            }
            _ => Err(format!(
                "invalid delivery transition from {:?} to {:?}",
                self.status(),
                next.status()
            )),
        }
    }

    pub fn reconcile_unknown(self, resolved: Self) -> Result<Self, String> {
        if !self.is_unknown() {
            return Err("only unknown outcomes can be reconciled".into());
        }
        if !resolved.is_terminal() {
            return Err("reconciliation must resolve to a terminal outcome".into());
        }
        Ok(resolved)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeliveryIntent {
    pub intent_id: String,
    pub idempotency_key: String,
    pub channel_id: ChannelId,
    pub actor: ActorKind,
    pub target: String,
    pub kind: String,
    pub outcome: DeliveryOutcome,
    pub receipt: Option<DeliveryReceipt>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl DeliveryIntent {
    pub fn can_dispatch(&self) -> bool {
        matches!(self.outcome, DeliveryOutcome::Pending)
    }
}
