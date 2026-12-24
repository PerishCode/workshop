use crate::{AgentId, DispatchId, GroupId, IngressId, MaterialId, PostId, TaskId, TurnId, WakeId};
use time::OffsetDateTime;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SecretaryConfig {
    pub group_id: Option<GroupId>,
    #[serde(default = "default_true")]
    pub alert_on_decide: bool,
}
impl Default for SecretaryConfig {
    fn default() -> Self {
        Self {
            group_id: None,
            alert_on_decide: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DispatchTrigger {
    Immediate,
    WhenIdle,
    Scheduled,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DispatchStatus {
    Queued,
    Delivered,
    Cancelled,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Dispatch {
    pub id: DispatchId,
    pub target_group_id: GroupId,
    pub summary: String,
    pub body: String,
    #[serde(default)]
    pub source_ingress_id: Option<IngressId>,
    #[serde(default)]
    pub material_ids: Vec<MaterialId>,
    pub trigger: DispatchTrigger,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub deliver_after: Option<OffsetDateTime>,
    pub auto_deliver: bool,
    pub wake_target: bool,
    pub status: DispatchStatus,
    pub note: Option<String>,
    pub delivered_post_id: Option<PostId>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issuer_group_id: Option<GroupId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issuer_agent_id: Option<AgentId>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub delivered_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub completed_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub preauthorized_reply: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_agent_id: Option<AgentId>,
    #[serde(default)]
    pub direct_readonly: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub readonly_template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_agent_id: Option<AgentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_task_id: Option<TaskId>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WakeStatus {
    Pending,
    Fired,
    Cancelled,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WakeAlarm {
    pub id: WakeId,
    pub group_id: GroupId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<AgentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triggered_turn_id: Option<TurnId>,
    #[serde(with = "time::serde::rfc3339")]
    pub wake_at: OffsetDateTime,
    pub note: String,
    pub status: WakeStatus,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub fired_at: Option<OffsetDateTime>,
}
