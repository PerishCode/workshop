use crate::*;
use serde::{Deserialize, Serialize};

fn is_zero_usize(value: &usize) -> bool {
    *value == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpgradeState {
    Idle,
    Queued,
    Draining,
    Restarting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonStatus {
    pub status: String,
    pub version: String,
    pub host: String,
    pub harnesses: Vec<HarnessKind>,
    pub boot_id: uuid::Uuid,
    pub pid: u32,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: time::OffsetDateTime,
    pub upgrade_available: bool,
    pub binary_changed: bool,
    pub web_changed: bool,
    #[serde(default)]
    pub web_version: Option<String>,
    pub upgrade_state: UpgradeState,
    pub active_agents: usize,
    pub busy_agents: usize,
    pub busy_names: Vec<String>,
    pub upgrade_error: Option<String>,
    #[serde(default)]
    pub event_seq: i64,
    #[serde(default)]
    pub runtime_host_pid: Option<u32>,
    #[serde(default)]
    pub runtime_protocol_version: Option<u32>,
    #[serde(default)]
    pub hot_upgrade_ready: bool,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_host_pid: Option<u32>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_protocol_version: Option<u32>,
    #[serde(default)]
    #[serde(skip_serializing_if = "is_zero_usize")]
    pub connected_channels: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpgradeNotice {
    pub group_id: GroupId,
    pub agent_id: AgentId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_boot_id: Option<uuid::Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_sha: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub requested_at: time::OffsetDateTime,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handoff {
    pub agents: Vec<HandoffAgent>,
    #[serde(default)]
    pub hot_attach: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_last_seq: Option<u64>,
    #[serde(default)]
    pub channel_hot_attach: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_last_seq: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffAgent {
    pub agent_id: AgentId,
    pub thread_ref: Option<String>,
    pub inbox: Vec<HandoffMessage>,
    #[serde(default)]
    pub inbox_reminded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffTask {
    pub id: TaskId,
    pub kind: String,
    pub action: String,
    pub actor: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffMessage {
    pub seq: i64,
    pub author: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<HandoffTask>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waited_ms: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wire() {
        let legacy = json!({
            "status":"ready","version":"1","host":"localhost","harnesses":["codex","antigravity"],
            "boot_id":uuid::Uuid::now_v7(),"pid":123,"started_at":"2026-12-17T13:00:00Z",
            "upgrade_available":true,"binary_changed":true,"web_changed":false,"web_version":"1.0-12",
            "upgrade_state":"draining","active_agents":2,"busy_agents":1,
            "busy_names":["Leader"],"upgrade_error":null,"event_seq":42
        });
        let legacy_event: EventPayload =
            serde_json::from_value(json!({"type":"daemon_changed","data":legacy})).unwrap();
        assert!(matches!(
            legacy_event,
            EventPayload::DaemonChanged(DaemonStatus {
                runtime_host_pid: None,
                runtime_protocol_version: None,
                hot_upgrade_ready: false,
                ..
            })
        ));
        let data = json!({
            "status":"ready","version":"1","host":"localhost","harnesses":["codex","antigravity"],
            "boot_id":uuid::Uuid::now_v7(),"pid":123,"started_at":"2026-12-17T13:00:00Z",
            "upgrade_available":true,"binary_changed":true,"web_changed":false,"web_version":"1.0-12",
            "upgrade_state":"draining","active_agents":2,"busy_agents":1,
            "busy_names":["Leader"],"upgrade_error":null,"event_seq":42,
            "runtime_host_pid":456,"runtime_protocol_version":1,"hot_upgrade_ready":true
        });
        let wire = json!({"type":"daemon_changed","data":data});
        let event: EventPayload = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(json!(event), wire);

        for (raw, state) in [
            ("idle", UpgradeState::Idle),
            ("queued", UpgradeState::Queued),
            ("draining", UpgradeState::Draining),
            ("restarting", UpgradeState::Restarting),
        ] {
            assert_eq!(serde_json::to_value(state).unwrap(), json!(raw));
        }

        let message = HandoffMessage {
            seq: 42,
            author: "Leader".into(),
            body: "resume work".into(),
            task: None,
            waited_ms: Some(1500),
        };
        let agent = HandoffAgent {
            agent_id: AgentId::new(),
            thread_ref: Some("thread-1".into()),
            inbox: vec![message],
            inbox_reminded: true,
        };
        let handoff = Handoff {
            agents: vec![agent],
            hot_attach: true,
            runtime_last_seq: Some(42),
            channel_hot_attach: false,
            channel_last_seq: None,
        };
        let encoded = serde_json::to_value(&handoff).unwrap();
        assert_eq!(serde_json::from_value::<Handoff>(encoded).unwrap(), handoff);
        let legacy_handoff: Handoff = serde_json::from_value(json!({
            "agents": [{
                "agent_id": AgentId::new(),
                "thread_ref": null,
                "inbox": [{"seq": 1, "author": "A", "body": "B"}]
            }]
        }))
        .unwrap();
        assert!(!legacy_handoff.hot_attach);
        assert_eq!(legacy_handoff.runtime_last_seq, None);
        assert!(!legacy_handoff.agents[0].inbox_reminded);
        assert_eq!(legacy_handoff.agents[0].inbox[0].waited_ms, None);

        let notice = UpgradeNotice {
            group_id: GroupId::new(),
            agent_id: AgentId::new(),
            from_boot_id: Some(uuid::Uuid::now_v7()),
            target_sha: Some("abc1234".into()),
            requested_at: time::OffsetDateTime::now_utc(),
        };
        let encoded_notice = serde_json::to_value(&notice).unwrap();
        assert_eq!(
            serde_json::from_value::<UpgradeNotice>(encoded_notice).unwrap(),
            notice
        );
    }
}
