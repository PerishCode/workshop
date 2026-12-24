use super::*;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::{AlertId, AlertKind, AlertSeverity, AlertState, GroupId, InternalAlert};
use workshop_store::Store;

fn seed_alert(db: &Store, kind: AlertKind, fp: &str, at: OffsetDateTime, summary: &str) -> AlertId {
    let id = AlertId::new();
    let alert = InternalAlert {
        id,
        kind,
        severity: AlertSeverity::Warn,
        fingerprint: fp.into(),
        state: AlertState::Firing,
        occurrences: 1,
        first_fired_at: at,
        last_fired_at: at,
        last_notified_at: Some(at),
        cooldown_secs: 900,
        resolved_at: None,
        resolve_reason: None,
        source_group_id: None,
        source_agent_id: None,
        subject_id: Some("sub".into()),
        summary: summary.into(),
        suggested_action: "inspect".into(),
        evidence_json: json!({"ok": true}),
        routed_agent_id: None,
    };
    db.put_alert(&alert).unwrap();
    id
}

#[tokio::test]
async fn alerts_rest_rbac_pagination_and_resolve() {
    let env = setup_env();
    let sec = env
        .post(
            "groups",
            json!({"title": "Secretary", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let sec_id = sec["group"]["id"].as_str().unwrap();
    let sec_token = sec["lease_token"].as_str().unwrap();
    let other = env
        .post(
            "groups",
            json!({"title": "WorkerGroup", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let other_token = other["lease_token"].as_str().unwrap();
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let base = OffsetDateTime::parse("2026-12-24T01:00:00Z", &Rfc3339).unwrap();
    let (id1, id2, id3) = {
        let db = Store::open(env.state.join("workshop.db")).unwrap();
        let a = seed_alert(
            &db,
            AlertKind::ToolCallOversizedArgs,
            "fp:1",
            base,
            "first alert",
        );
        let b = seed_alert(
            &db,
            AlertKind::ToolCallRepeatedPrefix,
            "fp:2",
            base + Duration::seconds(10),
            "second alert",
        );
        let c = seed_alert(
            &db,
            AlertKind::ChannelIngressUnreplied,
            "fp:3",
            base + Duration::seconds(20),
            "third alert",
        );
        (a, b, c)
    };
    let (bad_code, _) = env
        .send_raw(
            env.client
                .get(format!("{}/alerts", env.api))
                .bearer_auth(other_token),
        )
        .await;
    assert_eq!(bad_code, 403);
    let (bad_show, _) = env
        .send_raw(
            env.client
                .get(format!("{}/alerts/{id1}", env.api))
                .bearer_auth(other_token),
        )
        .await;
    assert_eq!(bad_show, 403);
    let (bad_res, _) = env
        .send_raw(
            env.client
                .post(format!("{}/alerts/{id1}/resolve", env.api))
                .bearer_auth(other_token)
                .json(&json!({"reason": "nope"})),
        )
        .await;
    assert_eq!(bad_res, 403);

    let page1 = env
        .send(
            env.client
                .get(format!("{}/alerts?state=firing&limit=2", env.api))
                .bearer_auth(sec_token),
            200,
        )
        .await;
    assert_eq!(page1["alerts"].as_array().unwrap().len(), 2);
    assert_eq!(page1["has_more"], true);
    let cursor = page1["next_cursor"].as_str().unwrap();
    let page2 = env
        .send(
            env.client.get(format!(
                "{}/alerts?state=firing&limit=2&cursor={cursor}",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(page2["alerts"].as_array().unwrap().len(), 1);
    assert_eq!(page2["has_more"], false);
    let mut seen = vec![
        page1["alerts"][0]["id"].as_str().unwrap().to_string(),
        page1["alerts"][1]["id"].as_str().unwrap().to_string(),
        page2["alerts"][0]["id"].as_str().unwrap().to_string(),
    ];
    seen.sort();
    let mut expected = vec![id1.to_string(), id2.to_string(), id3.to_string()];
    expected.sort();
    assert_eq!(seen, expected);

    let filtered = env
        .send(
            env.client
                .get(format!("{}/alerts?kind=tool_call_repeated_prefix", env.api)),
            200,
        )
        .await;
    assert_eq!(filtered["alerts"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["alerts"][0]["id"], id2.to_string());

    let shown = env
        .send(
            env.client
                .get(format!("{}/alerts/{id1}", env.api))
                .bearer_auth(sec_token),
            200,
        )
        .await;
    assert_eq!(shown["alert"]["summary"], "first alert");
    let resolved = env
        .send(
            env.client
                .post(format!("{}/alerts/{id1}/resolve", env.api))
                .bearer_auth(sec_token)
                .json(&json!({"reason": "handled"})),
            200,
        )
        .await;
    assert_eq!(resolved["resolved"], true);
    assert_eq!(resolved["alert"]["state"], "resolved");
    let second = env
        .send(
            env.client
                .post(format!("{}/alerts/{id1}/resolve", env.api))
                .json(&json!({})),
            200,
        )
        .await;
    assert_eq!(second["resolved"], false);

    let (bad_state, _) = env
        .send_raw(env.client.get(format!("{}/alerts?state=bogus", env.api)))
        .await;
    assert_eq!(bad_state, 400);
    let missing_id = GroupId::new();
    let (not_found, _) = env
        .send_raw(env.client.get(format!("{}/alerts/{missing_id}", env.api)))
        .await;
    assert_eq!(not_found, 404);
}
