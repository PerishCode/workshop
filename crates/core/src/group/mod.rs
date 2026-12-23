use crate::*;
use std::path::{Path, PathBuf};
use time::OffsetDateTime;

pub mod charter;
pub use charter::*;
pub mod guard;
pub use guard::*;
pub mod identity;
pub use identity::*;
pub mod people;
pub use people::*;

pub const SYSTEM_PREFIX: &str = "system:";
pub const SYSTEM_LEADER: &str = "system:leader";
pub const SYSTEM_WORKER: &str = "system:worker";

pub fn is_system_tag(tag: &str) -> bool {
    tag.trim().to_ascii_lowercase().starts_with(SYSTEM_PREFIX)
}

pub fn clean_user_tags(tags: Vec<String>) -> Result<Vec<String>, CoreError> {
    let mut out = Vec::new();
    for raw in tags {
        let tag = raw.trim();
        if tag.is_empty() {
            continue;
        }
        if is_system_tag(tag) {
            return Err(CoreError::ReservedTag(tag.to_string()));
        }
        if !out.iter().any(|item: &String| item == tag) {
            out.push(tag.to_string());
        }
    }
    Ok(out)
}

pub fn merge_tags(system_tags: &[&str], user_tags: Vec<String>) -> Result<Vec<String>, CoreError> {
    let cleaned = clean_user_tags(user_tags)?;
    let mut out: Vec<String> = system_tags.iter().map(|t| (*t).to_string()).collect();
    out.extend(cleaned);
    Ok(out)
}

pub fn replace_user_tags(
    existing: &[String],
    next_user_tags: Vec<String>,
) -> Result<Vec<String>, CoreError> {
    let cleaned = clean_user_tags(next_user_tags)?;
    let mut out: Vec<String> = existing
        .iter()
        .filter(|t| is_system_tag(t))
        .cloned()
        .collect();
    out.extend(cleaned);
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy)]
#[serde(rename_all = "snake_case")]
pub enum GroupStatus {
    Active,
    Paused,
    Completed,
    Archived,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Group {
    pub id: GroupId,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_group_id: Option<GroupId>,
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default)]
    pub bylaws_rev: u64,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub leader_agent_id: Option<AgentId>,
    pub status: GroupStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_order: Option<i64>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub retired_at: Option<OffsetDateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retire_reason: Option<String>,
    #[serde(default)]
    pub hint_muted: bool,
    #[serde(default)]
    pub hint_until_human: bool,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub hint_snoozed_until: Option<OffsetDateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint_interval_mins: Option<u32>,
    #[serde(default)]
    pub hint_consecutive: u32,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub last_hint_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl Group {
    pub fn is_child(&self) -> bool {
        self.parent_group_id.is_some()
    }

    pub fn is_retired(&self) -> bool {
        self.retired_at.is_some() || self.status == GroupStatus::Archived
    }

    pub fn has_label(&self, label: &str) -> bool {
        self.labels.iter().any(|l| l == label)
    }

    pub fn effective_cadence(&self, global_interval_mins: u32) -> HintCadence {
        if self.hint_muted {
            return HintCadence::Off;
        }
        if self.hint_until_human {
            return HintCadence::UntilHuman;
        }
        HintCadence::snap_minutes(self.hint_interval_mins.unwrap_or(global_interval_mins))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum HintCadence {
    #[serde(rename = "15m")]
    M15,
    #[default]
    #[serde(rename = "30m")]
    M30,
    #[serde(rename = "1h")]
    H1,
    #[serde(rename = "2h")]
    H2,
    #[serde(rename = "6h")]
    H6,
    #[serde(rename = "24h")]
    H24,
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "until_human", alias = "until-human")]
    UntilHuman,
}

impl HintCadence {
    pub const TIERS: [(HintCadence, u32); 6] = [
        (HintCadence::M15, 15),
        (HintCadence::M30, 30),
        (HintCadence::H1, 60),
        (HintCadence::H2, 120),
        (HintCadence::H6, 360),
        (HintCadence::H24, 1440),
    ];

    pub fn minutes(self) -> Option<u32> {
        match self {
            Self::M15 => Some(15),
            Self::M30 => Some(30),
            Self::H1 => Some(60),
            Self::H2 => Some(120),
            Self::H6 => Some(360),
            Self::H24 => Some(1440),
            Self::Off | Self::UntilHuman => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::M15 => "15m",
            Self::M30 => "30m",
            Self::H1 => "1h",
            Self::H2 => "2h",
            Self::H6 => "6h",
            Self::H24 => "24h",
            Self::Off => "off",
            Self::UntilHuman => "until_human",
        }
    }

    pub fn snap_minutes(mins: u32) -> Self {
        Self::TIERS
            .iter()
            .min_by_key(|(_, tier)| mins.abs_diff(*tier))
            .map(|(cadence, _)| *cadence)
            .unwrap_or(Self::M30)
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "15m" => Some(Self::M15),
            "30m" => Some(Self::M30),
            "1h" => Some(Self::H1),
            "2h" => Some(Self::H2),
            "6h" => Some(Self::H6),
            "24h" => Some(Self::H24),
            "off" => Some(Self::Off),
            "until_human" | "until-human" => Some(Self::UntilHuman),
            _ => None,
        }
    }
}

impl std::fmt::Display for HintCadence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for HintCadence {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or_else(|| format!("invalid hint cadence: {s}"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy)]
#[serde(rename_all = "snake_case")]
pub enum HintCondition {
    OpenWork,
    Always,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HintConfig {
    pub enabled: bool,
    pub interval_mins: u32,
    pub condition: HintCondition,
    pub max_consecutive: u32,
    pub message: String,
}

impl Default for HintConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_mins: 30,
            condition: HintCondition::OpenWork,
            max_consecutive: 3,
            message: "Idle check: review open tasks/items and board updates. Advance work if needed, or run `workshop group hint mute` to silence idle hints for this group.".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Template {
    pub id: TemplateId,
    pub name: String,
    pub harness: HarnessKind,
    pub tier: Tier,
    pub model: String,
    pub effort: Effort,
    #[serde(default)]
    pub description: String,
    #[serde(default, alias = "primer")]
    pub context: String,
    #[serde(default)]
    pub builtin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<ProviderId>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Agent {
    pub id: AgentId,
    pub group_id: GroupId,
    #[serde(default)]
    pub template_id: Option<TemplateId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<ProviderId>,
    pub name: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub harness: HarnessKind,
    pub tier: Tier,
    pub model: String,
    pub effort: Effort,
    #[serde(default, alias = "primer")]
    pub context: Option<String>,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    #[serde(default)]
    pub repo_root: Option<PathBuf>,
    #[serde(default)]
    pub base_branch: Option<String>,
    pub worktree_path: Option<PathBuf>,
    pub branch: Option<String>,
    pub active_lease: Option<LeaseId>,
    pub turn_state: TurnState,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub retired_at: Option<OffsetDateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retire_reason: Option<String>,
}

impl Agent {
    pub fn is_leader(&self) -> bool {
        self.tags.iter().any(|t| t == SYSTEM_LEADER)
    }

    pub fn is_worker(&self) -> bool {
        self.tags.iter().any(|t| t == SYSTEM_WORKER)
    }

    pub fn is_retired(&self) -> bool {
        self.retired_at.is_some()
    }

    pub fn effective_dir(&self) -> Option<&Path> {
        self.worktree_path
            .as_deref()
            .or(self.cwd.as_deref())
            .or(self.repo_root.as_deref())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Lease {
    pub id: LeaseId,
    pub agent_id: AgentId,
    pub group_id: GroupId,
    pub generation: u64,
    pub harness: HarnessKind,
    pub model: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub token_hash: String,
    pub thread_ref: Option<String>,
    #[serde(default)]
    pub charter_rev: u64,
    #[serde(default)]
    pub bylaws_rev: u64,
    pub active: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub ended_at: Option<OffsetDateTime>,
}

impl Lease {
    pub fn is_prompt_synced(&self, charter_rev: u64, bylaws_rev: u64) -> bool {
        self.charter_rev == charter_rev && self.bylaws_rev == bylaws_rev
    }

    pub fn check(&self, generation: u64) -> Result<(), CoreError> {
        if self.active && self.ended_at.is_none() && self.generation == generation {
            Ok(())
        } else {
            Err(CoreError::Stale)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_cadence_snaps_minutes_and_parses() {
        assert_eq!(HintCadence::snap_minutes(0), HintCadence::M15);
        assert_eq!(HintCadence::snap_minutes(5), HintCadence::M15);
        assert_eq!(HintCadence::snap_minutes(22), HintCadence::M15);
        assert_eq!(HintCadence::snap_minutes(23), HintCadence::M30);
        assert_eq!(HintCadence::snap_minutes(45), HintCadence::M30);
        assert_eq!(HintCadence::snap_minutes(50), HintCadence::H1);
        assert_eq!(HintCadence::snap_minutes(90), HintCadence::H1);
        assert_eq!(HintCadence::snap_minutes(100), HintCadence::H2);
        assert_eq!(HintCadence::snap_minutes(240), HintCadence::H2);
        assert_eq!(HintCadence::snap_minutes(300), HintCadence::H6);
        assert_eq!(HintCadence::snap_minutes(1000), HintCadence::H24);
        assert_eq!(HintCadence::snap_minutes(5000), HintCadence::H24);
        assert_eq!(
            HintCadence::parse("until-human"),
            Some(HintCadence::UntilHuman)
        );
        assert_eq!(
            HintCadence::parse("until_human"),
            Some(HintCadence::UntilHuman)
        );
        assert_eq!(
            HintCadence::parse("24h").and_then(HintCadence::minutes),
            Some(1440)
        );
        let wire = serde_json::to_string(&HintCadence::UntilHuman).unwrap();
        assert_eq!(wire, "\"until_human\"");
        let parsed: HintCadence = serde_json::from_str("\"until-human\"").unwrap();
        assert_eq!(parsed, HintCadence::UntilHuman);
    }

    #[test]
    fn group_effective_cadence_respects_flags_and_global_fallback() {
        let now = OffsetDateTime::now_utc();
        let mut group = Group {
            id: GroupId::new(),
            title: "test".into(),
            parent_group_id: None,
            goal: None,
            scope: None,
            bylaws_rev: 0,
            labels: Vec::new(),
            leader_agent_id: None,
            status: GroupStatus::Active,
            sort_order: Some(0),
            retired_at: None,
            retire_reason: None,
            hint_muted: false,
            hint_snoozed_until: None,
            hint_until_human: false,
            hint_interval_mins: None,
            hint_consecutive: 0,
            last_hint_at: None,
            created_at: now,
            updated_at: now,
        };
        assert_eq!(group.effective_cadence(30), HintCadence::M30);
        assert_eq!(group.effective_cadence(45), HintCadence::M30);
        assert_eq!(group.effective_cadence(120), HintCadence::H2);
        group.hint_interval_mins = Some(50);
        assert_eq!(group.effective_cadence(30), HintCadence::H1);
        group.hint_until_human = true;
        assert_eq!(group.effective_cadence(30), HintCadence::UntilHuman);
        group.hint_muted = true;
        assert_eq!(group.effective_cadence(30), HintCadence::Off);
    }
}

pub mod secretary;
pub use secretary::*;

pub mod inspect;
pub use inspect::*;

pub mod interact;
pub use interact::*;
pub mod schema;
pub use schema::*;
pub mod page;
pub use page::*;
