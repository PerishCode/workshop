use crate::*;
use std::collections::BTreeMap;
use time::OffsetDateTime;

pub const INTERACT_TTL_DEFAULT: u64 = 600;
pub const INTERACT_TTL_HUMAN_DEFAULT: u64 = 14_400;
pub const INTERACT_TTL_MIN: u64 = 1;
pub const INTERACT_TTL_MAX: u64 = 86_400;
pub const INTERACT_TITLE_MAX: usize = 80;
pub const INTERACT_FACTS_MAX: usize = 3;
pub const INTERACT_FACT_MAX: usize = 140;
pub const INTERACT_FACTS_TOTAL_MAX: usize = 320;
pub const INTERACT_OPTIONS_MAX: usize = 4;
pub const INTERACT_OPTION_MAX: usize = 40;

pub fn default_interact_ttl() -> u64 {
    INTERACT_TTL_DEFAULT
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InteractionTarget {
    Leader,
    Secretary,
    Operator,
    External(String),
}

impl serde::Serialize for InteractionTarget {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match self {
            Self::External(value) => value,
            _ => self.as_str(),
        })
    }
}

impl<'de> serde::Deserialize<'de> for InteractionTarget {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        value.parse().map_err(serde::de::Error::custom)
    }
}

impl InteractionTarget {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Leader => "leader",
            Self::Secretary => "secretary",
            Self::Operator => HUMAN_TAG,
            Self::External(value) => value,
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
        } else if key.starts_with("channel:") {
            Ok(Self::External(key.to_string()))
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
    DeferredToSession,
}

impl InteractionStatus {
    pub fn is_terminal(self) -> bool {
        !matches!(self, Self::Pending | Self::Held)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct JumpTarget {
    pub group_id: GroupId,
    pub agent_id: AgentId,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consumer_group_id: Option<GroupId>,
    pub source_agent_id: Option<AgentId>,
    pub task_id: Option<TaskId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch_id: Option<DispatchId>,
    #[serde(default)]
    pub material_id: Option<MaterialId>,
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
    #[serde(default)]
    pub discuss: bool,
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

pub fn validate_budget(
    title: &str,
    facts: &[String],
    schema: &serde_json::Value,
) -> Result<(), String> {
    let title = title.trim();
    if title.is_empty()
        || title.contains(['\n', '\r'])
        || title.chars().count() > INTERACT_TITLE_MAX
    {
        return Err("title must be non-empty, single-line, and at most 80 characters".into());
    }
    if facts.len() > INTERACT_FACTS_MAX {
        return Err("facts must contain at most 3 single-line bullets, each at most 140 characters and 320 characters total".into());
    }
    let mut total = 0;
    for fact in facts {
        if fact.contains(['\n', '\r']) || fact.chars().count() > INTERACT_FACT_MAX {
            return Err("facts must contain at most 3 single-line bullets, each at most 140 characters and 320 characters total".into());
        }
        total += fact.chars().count();
    }
    if total > INTERACT_FACTS_TOTAL_MAX {
        return Err("facts must contain at most 3 single-line bullets, each at most 140 characters and 320 characters total".into());
    }
    if secret_paths(schema).is_empty() {
        let values = schema
            .get("properties")
            .and_then(|value| value.get("decision"))
            .and_then(|value| value.get("enum"))
            .and_then(serde_json::Value::as_array);
        if let Some(values) = values {
            if values.len() > INTERACT_OPTIONS_MAX || values.iter().any(option_over_budget) {
                return Err(options_error());
            }
        }
    }
    Ok(())
}

fn option_over_budget(value: &serde_json::Value) -> bool {
    value
        .as_str()
        .is_none_or(|item| item.chars().count() > INTERACT_OPTION_MAX)
}

fn options_error() -> String {
    "options must contain at most 4 values, each at most 40 characters".into()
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

    #[test]
    fn budgets_reject_oversized_content_and_preserve_secret_schemas() {
        let schema = serde_json::json!({"properties":{"decision":{"enum":["a","b","c","d","e"]}}});
        assert!(validate_budget(&"x".repeat(81), &[], &schema).is_err());
        assert!(validate_budget("x", &["a\nb".into()], &schema).is_err());
        assert!(
            validate_budget(
                "x",
                &["a".into(), "b".into(), "c".into(), "d".into()],
                &schema
            )
            .is_err()
        );
        let secret = serde_json::json!({"properties":{"decision":{"enum":["a","b","c","d","e"],"writeOnly":true}}});
        assert!(validate_budget("x", &[], &secret).is_ok());
    }

    #[test]
    fn scope_guard_is_in_defaults_and_prompt() {
        assert!(default_charter_body().contains("Mutual Sanity-Check"));
        assert!(default_secretary_bylaws().contains("Scope guard"));
    }
}
