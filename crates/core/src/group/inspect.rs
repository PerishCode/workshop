use crate::{AgentId, GroupId, MaterialId};
use std::collections::BTreeSet;
use time::OffsetDateTime;
use uuid::Uuid;

pub const MAX_GROUP_LABELS: usize = 16;
pub const MAX_GROUP_LABEL_LEN: usize = 32;
pub const INSPECTION_TRIGGER_PERIODIC: &str = "periodic";
pub const INSPECTION_TRIGGER_MANUAL: &str = "manual";
pub const INSPECTION_STATUS_RUNNING: &str = "running";
pub const INSPECTION_STATUS_COMPLETED: &str = "completed";
pub const INSPECTION_STATUS_FAILED: &str = "failed";

pub fn normalize_label(raw: &str) -> Result<String, String> {
    let label = raw.trim().to_ascii_lowercase();
    if label.is_empty() || label.len() > MAX_GROUP_LABEL_LEN {
        return Err(format!("invalid group label: {raw}"));
    }
    let bytes = label.as_bytes();
    let first = bytes[0];
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return Err(format!("invalid group label: {raw}"));
    }
    let valid = bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b':' | b'_' | b'-'));
    if !valid {
        return Err(format!("invalid group label: {raw}"));
    }
    Ok(label)
}

pub fn normalize_labels(raw: Vec<String>) -> Result<Vec<String>, String> {
    let mut set = BTreeSet::new();
    for item in raw {
        set.insert(normalize_label(&item)?);
    }
    if set.len() > MAX_GROUP_LABELS {
        return Err(format!("too many group labels (max {MAX_GROUP_LABELS})"));
    }
    Ok(set.into_iter().collect())
}

pub fn apply_label_patch(
    existing: &[String],
    replace: Option<Vec<String>>,
    add: Vec<String>,
    remove: Vec<String>,
) -> Result<Vec<String>, String> {
    let mut set: BTreeSet<String> = match replace {
        Some(next) => normalize_labels(next)?.into_iter().collect(),
        None => existing.iter().cloned().collect(),
    };
    for item in add {
        set.insert(normalize_label(&item)?);
    }
    for item in remove {
        let key = normalize_label(&item)?;
        set.remove(&key);
    }
    if set.len() > MAX_GROUP_LABELS {
        return Err(format!("too many group labels (max {MAX_GROUP_LABELS})"));
    }
    Ok(set.into_iter().collect())
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GroupInspection {
    pub id: String,
    pub group_id: GroupId,
    pub trigger: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspector_agent_id: Option<AgentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_id: Option<MaterialId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub ended_at: Option<OffsetDateTime>,
}

impl GroupInspection {
    pub fn new_id() -> String {
        Uuid::now_v7().to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StalledGroup {
    pub group_id: GroupId,
    pub group_title: String,
    pub reason: String,
    pub idle_mins: u64,
    #[serde(default)]
    pub last_leader_seq: Option<i64>,
    #[serde(default)]
    pub excerpt: Option<String>,
    pub fingerprint: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_labels_trims_sorts_dedups_and_validates() {
        let got = normalize_labels(vec![
            " Domain:Warehouse ".into(),
            "resident".into(),
            "RESIDENT".into(),
            "inspect:auto".into(),
            "team_1-a".into(),
        ])
        .unwrap();
        assert_eq!(
            got,
            vec!["domain:warehouse", "inspect:auto", "resident", "team_1-a"]
        );

        for bad in [
            "",
            "   ",
            "-leading",
            ":leading",
            "_leading",
            "has space",
            "bad/char",
            "bad.dot",
            &"a".repeat(33),
        ] {
            assert!(normalize_label(bad).is_err(), "{bad}");
        }
        assert!(normalize_label(&"a".repeat(32)).is_ok());

        let too_many: Vec<String> = (0..17).map(|i| format!("lbl-{i}")).collect();
        assert!(normalize_labels(too_many).is_err());
    }

    #[test]
    fn apply_label_patch_supports_replace_add_and_remove() {
        let base = vec!["ephemeral".into(), "resident".into()];
        let added = apply_label_patch(
            &base,
            None,
            vec!["Inspect:Auto".into()],
            vec!["EPHEMERAL".into()],
        )
        .unwrap();
        assert_eq!(added, vec!["inspect:auto", "resident"]);

        let replaced = apply_label_patch(
            &added,
            Some(vec!["domain:infra".into()]),
            vec!["resident".into()],
            vec![],
        )
        .unwrap();
        assert_eq!(replaced, vec!["domain:infra", "resident"]);
    }

    #[test]
    fn group_inspection_serde_roundtrip() {
        let now = OffsetDateTime::now_utc();
        let item = GroupInspection {
            id: GroupInspection::new_id(),
            group_id: GroupId::new(),
            trigger: INSPECTION_TRIGGER_PERIODIC.into(),
            status: INSPECTION_STATUS_RUNNING.into(),
            inspector_agent_id: Some(AgentId::new()),
            material_id: None,
            summary: None,
            started_at: now,
            ended_at: None,
        };
        let raw = serde_json::to_string(&item).unwrap();
        let back: GroupInspection = serde_json::from_str(&raw).unwrap();
        assert_eq!(back, item);
        let stalled = StalledGroup {
            group_id: item.group_id,
            group_title: "Ephemeral".into(),
            reason: "silent_stall".into(),
            idle_mins: 65,
            last_leader_seq: Some(4),
            excerpt: None,
            fingerprint: format!("{}:silent_stall:4", item.group_id),
        };
        let sraw = serde_json::to_string(&stalled).unwrap();
        let sback: StalledGroup = serde_json::from_str(&sraw).unwrap();
        assert_eq!(sback, stalled);
    }
}
