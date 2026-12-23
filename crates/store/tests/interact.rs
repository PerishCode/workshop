use serde_json::json;
use std::collections::BTreeMap;
use time::{Duration, OffsetDateTime};
use workshop_core::*;
use workshop_store::*;

fn group() -> Group {
    let now = OffsetDateTime::now_utc();
    Group {
        id: GroupId::new(),
        parent_group_id: None,
        title: "g".into(),
        goal: None,
        scope: None,
        bylaws_rev: 0,
        labels: Vec::new(),
        leader_agent_id: None,
        status: GroupStatus::Active,
        sort_order: None,
        retired_at: None,
        retire_reason: None,
        hint_muted: false,
        hint_until_human: false,
        hint_snoozed_until: None,
        hint_interval_mins: None,
        hint_consecutive: 0,
        last_hint_at: None,
        created_at: now,
        updated_at: now,
    }
}

fn item(group_id: GroupId, target: InteractionTarget) -> Interaction {
    let now = OffsetDateTime::now_utc();
    Interaction {
        id: InteractionId::new(),
        source_group_id: group_id,
        consumer_group_id: None,
        source_agent_id: None,
        task_id: None,
        dispatch_id: None,
        material_id: None,
        target,
        holder_group_id: None,
        route: InteractionRoute::Escalate,
        priority: InteractionPriority::Normal,
        title: "t".into(),
        facts: Vec::new(),
        schema: json!({"type":"object","properties":{"a":{"type":"string"}}}),
        ttl_secs: 60,
        expires_at: now + Duration::seconds(60),
        on_timeout: TimeoutPolicy::Hold,
        action: None,
        status: InteractionStatus::Pending,
        discuss: false,
        redacted_payload: None,
        secret_digests: BTreeMap::new(),
        secret_burned: false,
        note: None,
        resolved_by: None,
        created_at: now,
        updated_at: now,
        resolved_at: None,
    }
}

#[test]
fn interaction_crud_filters_and_secret_lifecycle() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("s.db")).unwrap();
    let g = group();
    db.create_group(&g).unwrap();
    let mut a = item(g.id, InteractionTarget::Leader);
    let b = item(g.id, InteractionTarget::Operator);
    db.create_interaction(&a).unwrap();
    db.create_interaction(&b).unwrap();
    assert_eq!(db.get_interaction(a.id).unwrap(), Some(a.clone()));
    let ops = db
        .list_interactions(None, Some(InteractionTarget::Operator), None, 10)
        .unwrap();
    assert_eq!(ops.len(), 1);
    a.status = InteractionStatus::Resolved;
    db.update_interaction(&a).unwrap();
    let pending = db
        .list_interactions(Some(InteractionStatus::Pending), None, Some(g.id), 10)
        .unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, b.id);

    let now = OffsetDateTime::now_utc();
    db.put_interaction_secret(a.id, "ct", "nn", now - Duration::seconds(1))
        .unwrap();
    db.put_interaction_secret(b.id, "ct2", "nn2", now + Duration::hours(1))
        .unwrap();
    let (ct, nonce, _) = db.get_interaction_secret(b.id).unwrap().unwrap();
    assert_eq!((ct.as_str(), nonce.as_str()), ("ct2", "nn2"));
    let purged = db.purge_expired_interaction_secrets(now).unwrap();
    assert_eq!(purged, vec![a.id]);
    assert!(db.get_interaction_secret(a.id).unwrap().is_none());
    assert!(db.delete_interaction_secret(b.id).unwrap());
    assert!(!db.delete_interaction_secret(b.id).unwrap());

    let legacy = item(g.id, InteractionTarget::Operator);
    let mut raw = serde_json::to_value(&legacy).unwrap();
    raw["target"] = json!("operator");
    let conn = rusqlite::Connection::open(dir.path().join("s.db")).unwrap();
    conn.execute(
        "INSERT INTO interactions(data) VALUES (?)",
        [serde_json::to_string(&raw).unwrap()],
    )
    .unwrap();
    let compat = db
        .list_interactions(None, Some(InteractionTarget::Operator), None, 10)
        .unwrap();
    assert_eq!(compat.len(), 2);
    assert!(
        compat
            .iter()
            .all(|row| row.target == InteractionTarget::Operator)
    );
    assert!(compat.iter().any(|row| row.id == b.id));
    assert!(compat.iter().any(|row| row.id == legacy.id));
}

#[test]
fn interaction_material_status_and_discuss_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("s.db")).unwrap();
    let g = group();
    db.create_group(&g).unwrap();
    let mut value = item(g.id, InteractionTarget::Leader);
    value.material_id = Some(MaterialId::new());
    value.status = InteractionStatus::DeferredToSession;
    value.discuss = true;
    db.create_interaction(&value).unwrap();
    assert_eq!(db.get_interaction(value.id).unwrap(), Some(value));
}
