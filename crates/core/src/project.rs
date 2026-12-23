use crate::*;
use std::path::PathBuf;
use time::OffsetDateTime;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProjectRepo {
    pub alias: String,
    pub repo_root: PathBuf,
    pub default_branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Project {
    pub id: ProjectId,
    pub group_id: GroupId,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub repos: Vec<ProjectRepo>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ItemLane {
    #[default]
    Backlog,
    Ready,
    InProgress,
    InReview,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ItemPriority {
    P0,
    #[default]
    P1,
    P2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CheckoutState {
    #[default]
    Active,
    Verified,
    Integrated,
    Retained,
    Retired,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Checkout {
    pub id: CheckoutId,
    pub group_id: GroupId,
    #[serde(default)]
    pub item_id: Option<ItemId>,
    pub repo_root: PathBuf,
    pub base_branch: String,
    pub item: String,
    pub target: String,
    pub branch: String,
    pub worktree_path: PathBuf,
    #[serde(default)]
    pub base_sha: Option<String>,
    #[serde(default)]
    pub head_sha: Option<String>,
    #[serde(default)]
    pub owner_agent_id: Option<AgentId>,
    pub state: CheckoutState,
    #[serde(default)]
    pub finish_outcome: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Verification {
    pub command: String,
    pub passed: bool,
    #[serde(default)]
    pub head_sha: Option<String>,
    #[serde(default)]
    pub material_id: Option<MaterialId>,
    pub actor: String,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Integration {
    pub target_branch: String,
    pub merge_sha: String,
    pub confirmed_by: String,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Item {
    pub id: ItemId,
    pub project_id: ProjectId,
    pub group_id: GroupId,
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub lane: ItemLane,
    pub priority: ItemPriority,
    #[serde(default)]
    pub wave: Option<String>,
    #[serde(default)]
    pub external_ref: Option<String>,
    #[serde(default)]
    pub repo_root: Option<PathBuf>,
    #[serde(default)]
    pub base_branch: Option<String>,
    #[serde(default)]
    pub checkout_id: Option<CheckoutId>,
    #[serde(default)]
    pub assignee_agent_id: Option<AgentId>,
    #[serde(default)]
    pub task_ids: Vec<TaskId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch_id: Option<DispatchId>,
    #[serde(default)]
    pub verifications: Vec<Verification>,
    #[serde(default)]
    pub integration: Option<Integration>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}
