use crate::*;
use std::collections::BTreeMap;
use time::OffsetDateTime;

pub const INTERACT_TTL_DEFAULT: u64 = 600;
pub const INTERACT_TTL_MIN: u64 = 1;
pub const INTERACT_TTL_MAX: u64 = 86_400;
pub const INTERACT_TITLE_MAX: usize = 60;
pub const INTERACT_FACTS_MAX: usize = 3;

pub fn default_interact_ttl() -> u64 {
    INTERACT_TTL_DEFAULT
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionTarget {
    Leader,
    Secretary,
    #[serde(
        rename = "hanyuanxi#human",
        alias = "hanyuanxi",
        alias = "human",
        alias = "operator"
    )]
    Operator,
}

impl InteractionTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Leader => "leader",
            Self::Secretary => "secretary",
            Self::Operator => HUMAN_TAG,
        }
    }
}

impl std::fmt::Display for InteractionTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for InteractionTarget {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let key = s.trim();
        if key.eq_ignore_ascii_case("leader") {
            Ok(Self::Leader)
        } else if key.eq_ignore_ascii_case("secretary") {
            Ok(Self::Secretary)
        } else if is_human_mention(key) {
            Ok(Self::Operator)
        } else {
            Err(format!("invalid interaction target: {s}"))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InteractionRoute {
    #[default]
    #[serde(alias = "hierarchical")]
    Escalate,
    Direct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InteractionPriority {
    #[default]
    Normal,
    High,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TimeoutPolicy {
    AdoptDefault,
    #[default]
    Escalate,
    Hold,
    Expire,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionStatus {
    Pending,
    Resolved,
    AdoptedDefault,
    Escalated,
    Held,
    Expired,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InteractionAction {
    SettleTask {
        task_id: TaskId,
        #[serde(default)]
        verdict: Option<String>,
    },
    OnboardChannel {
        #[serde(default)]
        channel_id: Option<ChannelId>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        mode: Option<ChannelMode>,
        #[serde(default)]
        delivery_policy: Option<DeliveryPolicy>,
    },
    OnboardProvider {
        #[serde(default)]
        create_template: Option<bool>,
        #[serde(default)]
        template_name: Option<String>,
        #[serde(default)]
        tier: Option<Tier>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        effort: Option<Effort>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Interaction {
    pub id: InteractionId,
    pub source_group_id: GroupId,
    pub source_agent_id: Option<AgentId>,
    pub task_id: Option<TaskId>,
    pub target: InteractionTarget,
    pub holder_group_id: Option<GroupId>,
    pub route: InteractionRoute,
    pub priority: InteractionPriority,
    pub title: String,
    pub facts: Vec<String>,
    pub schema: serde_json::Value,
    pub ttl_secs: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    pub on_timeout: TimeoutPolicy,
    pub action: Option<InteractionAction>,
    pub status: InteractionStatus,
    pub redacted_payload: Option<serde_json::Value>,
    #[serde(default)]
    pub secret_digests: BTreeMap<String, String>,
    #[serde(default)]
    pub secret_burned: bool,
    pub note: Option<String>,
    pub resolved_by: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub resolved_at: Option<OffsetDateTime>,
}

impl Interaction {
    pub fn is_open(&self) -> bool {
        matches!(
            self.status,
            InteractionStatus::Pending | InteractionStatus::Held
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interaction_target_serializes_canonical_and_parses_aliases() {
        assert_eq!(
            serde_json::to_string(&InteractionTarget::Operator).unwrap(),
            "\"hanyuanxi#human\""
        );
        assert_eq!(InteractionTarget::Operator.as_str(), "hanyuanxi#human");
        for alias in ["hanyuanxi#human", "hanyuanxi", "human", "operator"] {
            let parsed: InteractionTarget = serde_json::from_str(&format!("\"{alias}\"")).unwrap();
            assert_eq!(parsed, InteractionTarget::Operator, "{alias}");
            assert_eq!(
                alias.parse::<InteractionTarget>().unwrap(),
                InteractionTarget::Operator,
                "{alias}"
            );
        }
        assert_eq!(
            "leader".parse::<InteractionTarget>().unwrap(),
            InteractionTarget::Leader
        );
        assert_eq!(
            "secretary".parse::<InteractionTarget>().unwrap(),
            InteractionTarget::Secretary
        );
    }
}
