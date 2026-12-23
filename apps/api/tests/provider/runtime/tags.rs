use super::*;
use time::OffsetDateTime;
use workshop_core::*;

fn mk_ingress(
    channel_id: ChannelId,
    external_id: &str,
    chat_id: &str,
    chat_type: &str,
    sender_id: &str,
    sender_name: Option<&str>,
) -> IngressEvent {
    IngressEvent {
        id: IngressId::new(),
        channel_id,
        external_id: external_id.into(),
        chat_id: chat_id.into(),
        chat_type: chat_type.into(),
        root_id: None,
        parent_id: None,
        anchor_key: format!("thread:{chat_id}/{external_id}"),
        sender_id: sender_id.into(),
        sender_name: sender_name.map(String::from),
        sender_type: "user".into(),
        mentions: Vec::new(),
        mentioned_bot: true,
        direct_bot_reply: false,
        text: "ping".into(),
        raw_event_type: "im.message.receive_v1".into(),
        msg_type: Some("text".into()),
        raw_payload_json: None,
        risk_flags: Vec::new(),
        matched_route_ids: Vec::new(),
        posted_group_ids: Vec::new(),
        status: IngressStatus::Recorded,
        disposition_reason: None,
        ack_reaction_id: None,
        live_message_id: None,
        live_stages: Vec::new(),
        matched_rule_id: None,
        created_at: OffsetDateTime::now_utc(),
    }
}

#[tokio::test]
async fn thread_tags_persist_and_filter_by_q_and_tag() {
    let env = setup_env();
    let created = env
        .post(
            "channels",
            json!({
                "name": "tag-test",
                "kind": "feishu",
                "mode": "ingress_and_delivery",
                "delivery_policy": "secretary_only"
            }),
            201,
        )
        .await;
    let cid_str = created["channel"]["id"].as_str().unwrap().to_string();
    let cid: ChannelId = cid_str.parse().unwrap();

    let missing_url = format!(
        "{}/channels/{}/threads/oc_group/tags",
        env.api,
        ChannelId::new()
    );
    let (missing_code, _) = env
        .send_raw(
            env.client
                .patch(missing_url)
                .json(&json!({"tags": ["release"]})),
        )
        .await;
    assert_eq!(missing_code, 404);

    {
        let mut db = workshop_store::Store::open(env.state.join("workshop.db")).unwrap();
        db.record_ingress(&mk_ingress(
            cid,
            "om_group_1",
            "oc_group",
            "group",
            "ou_member",
            Some("Sam"),
        ))
        .unwrap();
        db.record_ingress(&mk_ingress(
            cid,
            "om_p2p_1",
            "oc_p2p",
            "p2p",
            "ou_peer_1",
            Some("Jordan"),
        ))
        .unwrap();
        db.upsert_channel_chat(&ChannelChat {
            channel_id: cid,
            chat_id: "oc_group".into(),
            chat_name: Some("Release War Room".into()),
            chat_type: Some("group".into()),
            peer_open_id: None,
            peer_name: None,
            fetched_at: None,
            negative_until: None,
            tags: Vec::new(),
            chat_kind: None,
            purpose: None,
            linked_group_id: None,
            trust: ProfileTrust::Inferred,
        })
        .unwrap();
        db.upsert_person(
            "jordan-ops",
            &PersonUpsert {
                name: Some("Jordan Lee".into()),
                nickname: Some("jlee".into()),
                clear_nickname: false,
                pronoun: None,
                role: Some("SRE".into()),
                domains: Some(vec!["oncall".into(), "infra".into()]),
                add_domains: Vec::new(),
                clear_domains: false,
                collaboration_scope: None,
                feishu_open_id: Some("ou_peer_1".into()),
                feishu_p2p_chat_id: Some("oc_p2p".into()),
                forgejo_login: None,
                github_login: None,
                email: None,
                trust: Some(ProfileTrust::Verified),
            },
        )
        .unwrap();
    }

    let group_tags_url = format!("{}/channels/{cid_str}/threads/oc_group/tags", env.api);
    let too_many: Vec<String> = (0..17).map(|i| format!("tag-{i}")).collect();
    let (bad_code, _) = env
        .send_raw(
            env.client
                .patch(&group_tags_url)
                .json(&json!({"tags": too_many})),
        )
        .await;
    assert_eq!(bad_code, 400);

    let (long_code, _) = env
        .send_raw(
            env.client
                .patch(&group_tags_url)
                .json(&json!({"tags": ["a".repeat(33)]})),
        )
        .await;
    assert_eq!(long_code, 400);

    let patched = env
        .send(
            env.client
                .patch(&group_tags_url)
                .json(&json!({"tags": [" release ", "ONCALL", "oncall", ""]})),
            200,
        )
        .await;
    assert_eq!(patched["chat_id"], "oc_group");
    assert_eq!(patched["tags"], json!(["release", "ONCALL"]));

    let all = env
        .send(
            env.client
                .get(format!("{}/channels/{cid_str}/threads", env.api)),
            200,
        )
        .await;
    let group_row = all["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["chat_id"] == "oc_group")
        .unwrap();
    assert_eq!(group_row["tags"], json!(["release", "ONCALL"]));
    assert_eq!(group_row["chat_name"], "Release War Room");

    let by_tag = env
        .send(
            env.client
                .get(format!("{}/channels/{cid_str}/threads?tag=oncall", env.api)),
            200,
        )
        .await;
    let mut tag_ids: Vec<&str> = by_tag["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["chat_id"].as_str().unwrap())
        .collect();
    tag_ids.sort();
    assert_eq!(tag_ids, vec!["oc_group", "oc_p2p"]);

    for needle in ["war room", "oc_group", "release"] {
        let q = needle.replace(' ', "%20");
        let url = format!("{}/channels/{cid_str}/threads?q={q}", env.api);
        let res = env.send(env.client.get(url), 200).await;
        let ids: Vec<&str> = res["threads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["chat_id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, vec!["oc_group"], "needle={needle}");
    }

    for needle in ["jordan-ops", "jordan lee", "infra", "oc_p2p"] {
        let q = needle.replace(' ', "%20");
        let url = format!("{}/channels/{cid_str}/threads?q={q}", env.api);
        let res = env.send(env.client.get(url), 200).await;
        let ids: Vec<&str> = res["threads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["chat_id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, vec!["oc_p2p"], "needle={needle}");
    }

    let combined_url = format!("{}/channels/{cid_str}/threads?q=jordan&tag=oncall", env.api);
    let combined = env.send(env.client.get(combined_url), 200).await;
    let combined_ids: Vec<&str> = combined["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["chat_id"].as_str().unwrap())
        .collect();
    assert_eq!(combined_ids, vec!["oc_p2p"]);

    let profile_url = format!("{}/channels/{cid_str}/threads/oc_group/profile", env.api);
    let group_id = GroupId::new();
    let saved_profile = env
        .send(
            env.client.patch(&profile_url).json(&json!({
                "kind": "project",
                "purpose": "Mobile SDK release coordination",
                "tags": ["mobile", "release"],
                "linked_group_id": group_id
            })),
            200,
        )
        .await;
    assert_eq!(saved_profile["chat_id"], "oc_group");
    assert_eq!(saved_profile["chat_profile"]["kind"], "project");
    assert_eq!(
        saved_profile["chat_profile"]["purpose"],
        "Mobile SDK release coordination"
    );
    assert_eq!(saved_profile["chat_profile"]["trust"], "verified");
    assert_eq!(
        saved_profile["chat_profile"]["linked_group_id"],
        group_id.to_string()
    );

    let blocked_profile = env
        .send(
            env.client.patch(&profile_url).json(&json!({
                "kind": "alert",
                "purpose": "Bad inference",
                "tags": ["noise"],
                "trust": "inferred"
            })),
            200,
        )
        .await;
    assert_eq!(blocked_profile["chat_profile"]["kind"], "project");
    assert_eq!(
        blocked_profile["chat_profile"]["purpose"],
        "Mobile SDK release coordination"
    );
    assert_eq!(
        blocked_profile["chat_profile"]["tags"],
        json!(["mobile", "release"])
    );
    assert_eq!(blocked_profile["chat_profile"]["trust"], "verified");

    let blocked_tags = env
        .send(
            env.client
                .patch(&group_tags_url)
                .json(&json!({"tags": ["stale"], "trust": "inferred"})),
            200,
        )
        .await;
    assert_eq!(blocked_tags["tags"], json!(["mobile", "release"]));

    let (bad_type, _) = env
        .send_raw(env.client.get(format!(
            "{}/channels/{cid_str}/threads?chat_type=dm",
            env.api
        )))
        .await;
    assert_eq!(bad_type, 400);

    let only_p2p = env
        .send(
            env.client.get(format!(
                "{}/channels/{cid_str}/threads?chat_type=p2p",
                env.api
            )),
            200,
        )
        .await;
    let p2p_rows = only_p2p["threads"].as_array().unwrap();
    assert_eq!(p2p_rows.len(), 1);
    assert_eq!(p2p_rows[0]["chat_id"], "oc_p2p");
    assert_eq!(p2p_rows[0]["peer_profile"]["nickname"], "jlee");
    assert_eq!(p2p_rows[0]["peer_profile"]["trust"], "verified");

    let only_group = env
        .send(
            env.client.get(format!(
                "{}/channels/{cid_str}/threads?chat_type=group",
                env.api
            )),
            200,
        )
        .await;
    let group_rows = only_group["threads"].as_array().unwrap();
    assert_eq!(group_rows.len(), 1);
    assert_eq!(group_rows[0]["chat_id"], "oc_group");
    assert_eq!(group_rows[0]["chat_profile"]["kind"], "project");
    assert_eq!(group_rows[0]["chat_profile"]["trust"], "verified");

    let group_detail = env
        .send(
            env.client
                .get(format!("{}/channels/{cid_str}/threads/oc_group", env.api)),
            200,
        )
        .await;
    assert_eq!(group_detail["chat_profile"]["kind"], "project");
    assert_eq!(group_detail["tags"], json!(["mobile", "release"]));

    let p2p_detail = env
        .send(
            env.client
                .get(format!("{}/channels/{cid_str}/threads/oc_p2p", env.api)),
            200,
        )
        .await;
    assert_eq!(p2p_detail["peer_profile"]["nickname"], "jlee");
    assert_eq!(p2p_detail["peer_profile"]["trust"], "verified");

    for needle in ["mobile%20sdk", "project"] {
        let url = format!("{}/channels/{cid_str}/threads?q={needle}", env.api);
        let res = env.send(env.client.get(url), 200).await;
        assert_eq!(res["threads"].as_array().unwrap().len(), 1);
        assert_eq!(res["threads"][0]["chat_id"], "oc_group");
    }
    for needle in ["jlee", "sre"] {
        let url = format!("{}/channels/{cid_str}/threads?q={needle}", env.api);
        let res = env.send(env.client.get(url), 200).await;
        assert_eq!(res["threads"].as_array().unwrap().len(), 1);
        assert_eq!(res["threads"][0]["chat_id"], "oc_p2p");
    }
}
