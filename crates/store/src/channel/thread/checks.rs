use crate::Store;
use time::{Duration, OffsetDateTime};
use workshop_core::*;

fn mk_channel() -> Channel {
    let now = OffsetDateTime::now_utc();
    Channel {
        id: ChannelId::new(),
        name: "p2p-test".into(),
        kind: ChannelKind::Feishu,
        mode: ChannelMode::IngressAndDelivery,
        status: ChannelStatus::Connected,
        delivery_policy: DeliveryPolicy::SecretaryOnly,
        preserve_periods: false,
        footer_mode: FooterMode::Auto,
        app_id: Some("app_mock".into()),
        bot_open_id: Some("ou_bot".into()),
        admin_open_id: Some("ou_admin".into()),
        has_credentials: true,
        credential_hint: None,
        last_event_at: None,
        last_error: None,
        created_at: now,
        updated_at: now,
        retired_at: None,
        alert_agent_id: None,
    }
}

fn mk_delivery(
    channel_id: ChannelId,
    key: &str,
    at: OffsetDateTime,
    data: serde_json::Value,
) -> ChannelDelivery {
    ChannelDelivery {
        id: DeliveryId::new(),
        channel_id,
        idempotency_key: key.into(),
        status: DeliveryStatus::Applied,
        delivery_kind: DeliveryKind::Message,
        data,
        created_at: at,
        updated_at: at,
    }
}

fn mk_p2p_ingress(
    channel_id: ChannelId,
    ext: &str,
    chat_id: &str,
    sender_id: &str,
    text: &str,
    at: OffsetDateTime,
) -> IngressEvent {
    IngressEvent {
        id: IngressId::new(),
        channel_id,
        external_id: ext.into(),
        chat_id: chat_id.into(),
        chat_type: "p2p".into(),
        root_id: None,
        parent_id: None,
        anchor_key: format!("p2p:{chat_id}"),
        sender_id: sender_id.into(),
        sender_name: Some("Alice".into()),
        sender_type: "user".into(),
        mentions: Vec::new(),
        mentioned_bot: false,
        direct_bot_reply: false,
        text: text.into(),
        raw_event_type: "im.message.receive_v1".into(),
        msg_type: Some("text".into()),
        raw_payload_json: None,
        risk_flags: Vec::new(),
        matched_route_ids: Vec::new(),
        status: IngressStatus::Recorded,
        disposition_reason: None,
        ack_reaction_id: None,
        live_message_id: None,
        live_stages: Vec::new(),
        matched_rule_id: None,
        posted_group_ids: Vec::new(),
        created_at: at,
    }
}

#[test]
fn pure_legacy_open_id_outbound_infers_p2p_and_collapses_on_inbound() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("state")).unwrap();
    let ch = mk_channel();
    db.save_channel(&ch).unwrap();
    db.upsert_person(
        "alice",
        &PersonUpsert {
            name: Some("Alice".into()),
            nickname: Some("ali".into()),
            role: Some("engineer".into()),
            domains: Some(vec!["core".into()]),
            feishu_open_id: Some("ou_alice".into()),
            trust: Some(ProfileTrust::Verified),
            ..Default::default()
        },
    )
    .unwrap();
    let t0 = OffsetDateTime::now_utc() - Duration::minutes(5);
    db.create_channel_delivery(&mk_delivery(
        ch.id,
        "legacy-ou-1",
        t0,
        serde_json::json!({
            "kind": "send_message",
            "chat_id": null,
            "receive_id": "ou_alice",
            "msg_type": "text",
            "rendered_text": "hello alice"
        }),
    ))
    .unwrap();

    let page = db
        .list_channel_threads_with_type(
            ch.id,
            None,
            None,
            Some("p2p"),
            Some("Alice"),
            None,
            20,
            None,
        )
        .unwrap();
    assert_eq!(page.threads.len(), 1);
    let row = &page.threads[0];
    assert_eq!(row.chat_id, "ou_alice");
    assert_eq!(row.chat_type.as_deref(), Some("p2p"));
    assert_eq!(row.peer_open_id.as_deref(), Some("ou_alice"));
    assert_eq!(row.display_name.as_deref(), Some("Alice"));
    assert!(row.peer_profile.is_some());

    for needle in ["ali", "alice", "core"] {
        let hit = db
            .list_channel_threads_with_type(
                ch.id,
                None,
                None,
                Some("p2p"),
                Some(needle),
                None,
                20,
                None,
            )
            .unwrap();
        assert_eq!(hit.threads.len(), 1, "expected match for {needle}");
    }

    let unhealed_tl = db
        .get_channel_thread_timeline(ch.id, "ou_alice", None, 20, None, false, false)
        .unwrap();
    assert_eq!(unhealed_tl.chat_id, "ou_alice");
    assert_eq!(unhealed_tl.items.len(), 1);
    assert_eq!(unhealed_tl.chat_type.as_deref(), Some("p2p"));
    assert_eq!(unhealed_tl.peer_open_id.as_deref(), Some("ou_alice"));
    assert_eq!(unhealed_tl.display_name.as_deref(), Some("Alice"));
    assert!(unhealed_tl.peer_profile.is_some());

    let t1 = t0 + Duration::minutes(2);
    db.record_ingress(&mk_p2p_ingress(
        ch.id,
        "om_alice_in",
        "oc_p2p_alice",
        "ou_alice",
        "hi back",
        t1,
    ))
    .unwrap();

    let merged = db.list_channel_threads(ch.id, None, 20, None).unwrap();
    assert_eq!(merged.threads.len(), 1);
    assert_eq!(merged.threads[0].chat_id, "oc_p2p_alice");
    assert_eq!(merged.threads[0].inbound_count, 1);
    assert_eq!(merged.threads[0].outbound_count, 1);
    assert_eq!(merged.threads[0].message_count, 2);

    let canonical_tl = db
        .get_channel_thread_timeline(ch.id, "oc_p2p_alice", None, 20, None, false, false)
        .unwrap();
    assert_eq!(canonical_tl.chat_id, "oc_p2p_alice");
    assert_eq!(canonical_tl.items.len(), 2);
    assert!(canonical_tl.items[0].at() < canonical_tl.items[1].at());
    assert!(matches!(canonical_tl.items[0], ThreadItem::Outbound { .. }));
    assert!(matches!(canonical_tl.items[1], ThreadItem::Inbound { .. }));

    let aliased_tl = db
        .get_channel_thread_timeline(ch.id, "ou_alice", None, 20, None, false, false)
        .unwrap();
    assert_eq!(aliased_tl.chat_id, "oc_p2p_alice");
    assert_eq!(aliased_tl.items.len(), 2);
}

#[test]
fn backfill_preserves_existing_chat_and_person_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("state")).unwrap();
    let ch = mk_channel();
    db.save_channel(&ch).unwrap();
    let gid = GroupId::new();
    db.set_chat_profile(
        ch.id,
        "oc_p2p_alice",
        &ChatProfilePatch {
            kind: Some(Some(ChatKind::Project)),
            purpose: Some(Some("direct updates".into())),
            tags: Some(vec!["vip".into()]),
            linked_group_id: Some(Some(gid)),
            trust: Some(ProfileTrust::Verified),
        },
        ProfileTrust::Verified,
    )
    .unwrap();
    db.upsert_person(
        "alice",
        &PersonUpsert {
            name: Some("Alice".into()),
            nickname: Some("ali".into()),
            role: Some("staff".into()),
            domains: Some(vec!["infra".into()]),
            feishu_open_id: Some("ou_alice".into()),
            trust: Some(ProfileTrust::Verified),
            ..Default::default()
        },
    )
    .unwrap();

    db.backfill_p2p_outbound_chat(ch.id, "ou_alice", "oc_p2p_alice")
        .unwrap();

    let chat = db.get_channel_chat(ch.id, "oc_p2p_alice").unwrap().unwrap();
    assert_eq!(chat.chat_type.as_deref(), Some("p2p"));
    assert_eq!(chat.peer_open_id.as_deref(), Some("ou_alice"));
    assert_eq!(chat.chat_kind, Some(ChatKind::Project));
    assert_eq!(chat.purpose.as_deref(), Some("direct updates"));
    assert_eq!(chat.tags, vec!["vip"]);
    assert_eq!(chat.linked_group_id, Some(gid));
    assert_eq!(chat.trust, ProfileTrust::Verified);

    let person = db.get_person("alice").unwrap().unwrap();
    assert_eq!(person.feishu_p2p_chat_id.as_deref(), Some("oc_p2p_alice"));
    assert_eq!(person.nickname.as_deref(), Some("ali"));
    assert_eq!(person.role.as_deref(), Some("staff"));
    assert_eq!(person.domains, vec!["infra"]);
    assert_eq!(person.trust, ProfileTrust::Verified);

    db.backfill_p2p_outbound_chat(ch.id, "ou_alice", "oc_other")
        .unwrap();
    assert_eq!(
        db.get_person("alice")
            .unwrap()
            .unwrap()
            .feishu_p2p_chat_id
            .as_deref(),
        Some("oc_p2p_alice")
    );
}

#[test]
fn canonical_priority_and_draft_open_id_collapse() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("state")).unwrap();
    let ch = mk_channel();
    db.save_channel(&ch).unwrap();
    let now = OffsetDateTime::now_utc();
    db.upsert_person(
        "bob",
        &PersonUpsert {
            name: Some("Bob".into()),
            feishu_open_id: Some("ou_bob".into()),
            feishu_p2p_chat_id: Some("oc_from_person".into()),
            trust: Some(ProfileTrust::Verified),
            ..Default::default()
        },
    )
    .unwrap();
    db.create_channel_draft(&ChannelDraft {
        id: ChannelDraftId::new(),
        channel_id: ch.id,
        status: DraftStatus::Pending,
        author_group_id: None,
        author_agent_id: None,
        author_label: "bot".into(),
        source_ingress_id: None,
        dedupe_key: None,
        target: DraftTarget::SendMessage {
            receive_id_type: "open_id".into(),
            receive_id: "ou_bob".into(),
        },
        title: None,
        markdown: "draft hi".into(),
        footer: None,
        raw_text: true,
        preserve_periods: None,
        card_template: None,
        template_data: None,
        overwrite_ingress: None,
        gate_verdict: "allow".into(),
        gate_reason: None,
        delivery_id: None,
        safe_receipt: None,
        published_by: None,
        published_at: None,
        created_at: now - Duration::minutes(3),
        updated_at: now - Duration::minutes(3),
    })
    .unwrap();

    let via_person = db.list_channel_threads(ch.id, None, 10, None).unwrap();
    assert_eq!(via_person.threads.len(), 1);
    assert_eq!(via_person.threads[0].chat_id, "oc_from_person");
    assert_eq!(via_person.threads[0].chat_type.as_deref(), Some("p2p"));
    assert_eq!(
        via_person.threads[0].peer_open_id.as_deref(),
        Some("ou_bob")
    );

    db.record_ingress(&mk_p2p_ingress(
        ch.id,
        "om_bob_in",
        "oc_from_ingress",
        "ou_bob",
        "ping",
        now - Duration::minutes(2),
    ))
    .unwrap();
    let via_ingress = db
        .get_channel_thread_timeline(ch.id, "ou_bob", None, 10, None, false, false)
        .unwrap();
    assert_eq!(via_ingress.chat_id, "oc_from_ingress");
    assert_eq!(via_ingress.items.len(), 2);

    db.upsert_channel_chat(&ChannelChat {
        channel_id: ch.id,
        chat_id: "oc_from_chat".into(),
        chat_name: None,
        chat_type: Some("p2p".into()),
        peer_open_id: Some("ou_bob".into()),
        peer_name: Some("Bob".into()),
        fetched_at: None,
        negative_until: None,
        tags: Vec::new(),
        chat_kind: None,
        purpose: None,
        linked_group_id: None,
        trust: ProfileTrust::Inferred,
    })
    .unwrap();
    let via_chat = db
        .get_channel_thread_timeline(ch.id, "ou_bob", None, 10, None, false, false)
        .unwrap();
    assert_eq!(via_chat.chat_id, "oc_from_chat");
    assert_eq!(via_chat.items.len(), 1);
}
