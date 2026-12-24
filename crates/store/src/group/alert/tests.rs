use super::*;
use serde_json::json;
use time::Duration;
use workshop_core::{AgentId, AlertSeverity, GroupId};

fn sample(fp: &str, kind: AlertKind, severity: AlertSeverity, at: OffsetDateTime) -> InternalAlert {
    InternalAlert {
        id: AlertId::new(),
        kind,
        severity,
        fingerprint: fp.into(),
        state: AlertState::Firing,
        occurrences: 1,
        first_fired_at: at,
        last_fired_at: at,
        last_notified_at: None,
        cooldown_secs: 900,
        resolved_at: None,
        resolve_reason: None,
        source_group_id: Some(GroupId::new()),
        source_agent_id: Some(AgentId::new()),
        subject_id: None,
        summary: format!("summary {fp}"),
        suggested_action: "inspect".into(),
        evidence_json: json!({"fp": fp}),
        routed_agent_id: None,
    }
}

#[test]
fn alert_upsert_escalation_resolve_and_pagination() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("state")).unwrap();
    let base = OffsetDateTime::now_utc();
    let fp = "tool_call_oversized_args:agent1:run";
    let first = sample(
        fp,
        AlertKind::ToolCallOversizedArgs,
        AlertSeverity::Warn,
        base,
    );
    let (stored, escalated) = db.upsert_firing_alert(&first).unwrap();
    assert!(!escalated);
    assert_eq!(stored.occurrences, 1);

    let second = sample(
        fp,
        AlertKind::ToolCallOversizedArgs,
        AlertSeverity::High,
        base + Duration::seconds(10),
    );
    let (merged, escalated) = db.upsert_firing_alert(&second).unwrap();
    assert!(escalated);
    assert_eq!(merged.id, first.id);
    assert_eq!(merged.occurrences, 2);
    assert_eq!(merged.severity, AlertSeverity::High);

    let resolved = db
        .resolve_alert_by_fingerprint(fp, base + Duration::seconds(20), Some("clean"))
        .unwrap()
        .unwrap();
    assert_eq!(resolved.state, AlertState::Resolved);
    assert_eq!(resolved.resolve_reason.as_deref(), Some("clean"));
    assert!(
        db.resolve_alert_by_fingerprint(fp, base + Duration::seconds(30), Some("dup"))
            .unwrap()
            .is_none()
    );

    let p1 = sample(
        "pref:a_1",
        AlertKind::ToolCallRepeatedPrefix,
        AlertSeverity::Warn,
        base,
    );
    db.put_alert(&p1).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2));
    let p2 = sample(
        "pref:a_2",
        AlertKind::ToolCallRepeatedPrefix,
        AlertSeverity::Warn,
        base,
    );
    db.put_alert(&p2).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2));
    let p3 = sample(
        "pref:b_1",
        AlertKind::ChannelIngressUnreplied,
        AlertSeverity::High,
        base,
    );
    db.put_alert(&p3).unwrap();

    let (page1, cur1, more1) = db
        .list_alerts(Some(AlertState::Firing), None, 2, None)
        .unwrap();
    assert!(more1);
    assert_eq!(page1.len(), 2);
    assert_eq!(page1[0].id, p3.id);
    assert_eq!(page1[1].id, p2.id);
    assert_eq!(cur1, Some(p2.id));

    let (page2, cur2, more2) = db
        .list_alerts(Some(AlertState::Firing), None, 2, cur1)
        .unwrap();
    assert!(!more2);
    assert_eq!(cur2, None);
    assert_eq!(page2.len(), 1);
    assert_eq!(page2[0].id, p1.id);

    let count = db
        .resolve_alerts_by_prefix("pref:a_", base + Duration::seconds(40), Some("turn_end"))
        .unwrap();
    assert_eq!(count, 2);
    assert!(db.get_firing_by_fingerprint("pref:b_1").unwrap().is_some());
    assert!(db.get_firing_by_fingerprint("pref:a_1").unwrap().is_none());
}

#[test]
fn alert_inherits_last_notified_at_across_resolve() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("state")).unwrap();
    let base = OffsetDateTime::now_utc();
    let fp = "tool_call_repeated_prefix:agent1:git status";
    let mut first = sample(
        fp,
        AlertKind::ToolCallRepeatedPrefix,
        AlertSeverity::Warn,
        base,
    );
    first.last_notified_at = Some(base);
    db.upsert_firing_alert(&first).unwrap();
    db.resolve_alert_by_fingerprint(fp, base + Duration::seconds(30), Some("turn_end"))
        .unwrap();
    let second = sample(
        fp,
        AlertKind::ToolCallRepeatedPrefix,
        AlertSeverity::Warn,
        base + Duration::seconds(60),
    );
    let (stored, escalated) = db.upsert_firing_alert(&second).unwrap();
    assert!(!escalated);
    assert_eq!(stored.last_notified_at, Some(base));
    assert_eq!(
        db.get_latest_by_fingerprint(fp).unwrap().unwrap().id,
        stored.id
    );
}

#[test]
fn has_resolved_by_fingerprint_tracks_state() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::open(dir.path().join("state")).unwrap();
    let base = OffsetDateTime::now_utc();
    let fp = "channel_ingress_unreplied:c1:i1";
    assert!(!db.has_resolved_by_fingerprint(fp).unwrap());
    let alert = sample(
        fp,
        AlertKind::ChannelIngressUnreplied,
        AlertSeverity::Warn,
        base,
    );
    db.put_alert(&alert).unwrap();
    assert!(!db.has_resolved_by_fingerprint(fp).unwrap());
    db.resolve_alert_by_fingerprint(fp, base + Duration::seconds(10), Some("manual"))
        .unwrap();
    assert!(db.has_resolved_by_fingerprint(fp).unwrap());
}
