use serde_json::json;
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};
use workshop_channel::{
    AlertCard, CallbackSignature, ChannelError, build_interaction_card, markdown_card, parse_alert,
    verify_and_parse_callback,
};
use workshop_core::{
    ChannelId, GroupId, Interaction, InteractionAction, InteractionId, InteractionPriority,
    InteractionRoute, InteractionStatus, InteractionTarget, TimeoutPolicy,
};

fn base_interaction(schema: serde_json::Value, action: Option<InteractionAction>) -> Interaction {
    let now = OffsetDateTime::now_utc();
    Interaction {
        id: InteractionId::new(),
        source_group_id: GroupId::new(),
        source_agent_id: None,
        task_id: None,
        target: InteractionTarget::Operator,
        holder_group_id: None,
        route: InteractionRoute::Direct,
        priority: InteractionPriority::High,
        title: "Approve release".into(),
        facts: vec!["Target: prod".into(), "Risk: low".into()],
        schema,
        ttl_secs: 600,
        expires_at: now + Duration::seconds(600),
        on_timeout: TimeoutPolicy::Hold,
        action,
        status: InteractionStatus::Pending,
        redacted_payload: None,
        secret_digests: Default::default(),
        secret_burned: false,
        note: None,
        resolved_by: None,
        created_at: now,
        updated_at: now,
        resolved_at: None,
    }
}

#[test]
fn markdown_card_places_and_omits_header_correctly() {
    let card = markdown_card(Some("  Title  "), "body");
    assert_eq!(card["schema"], "2.0");
    assert!(card["body"].get("header").is_none());
    assert_eq!(card["header"]["title"]["content"], "Title");
    assert!(markdown_card(None, "body").get("header").is_none());
    assert!(markdown_card(Some("  "), "body").get("header").is_none());
}

#[test]
fn card_builder_projects_non_secret_interaction_and_verifies_callback() {
    let decision = json!({
        "type": "string",
        "oneOf": [
            {"const": "approve", "title": "Approve"},
            {"const": "reject", "title": "Reject"}
        ]
    });
    let schema = json!({
        "type": "object",
        "properties": { "decision": decision },
        "required": ["decision"]
    });
    let interaction = base_interaction(schema, None);
    let nonce = "nonce_card_42";
    let card = build_interaction_card(&interaction, nonce).unwrap();
    assert_eq!(card.schema, "2.0");
    let elements = card.body["elements"].as_array().unwrap();
    let approve_btn = elements
        .iter()
        .find(|e| e["tag"] == "button" && e["value"]["choice"] == "approve")
        .unwrap();
    assert_eq!(
        approve_btn["value"]["interaction_id"],
        interaction.id.to_string()
    );
    assert_eq!(approve_btn["value"]["action_nonce"], nonce);

    let event = json!({
        "callback_id": "cb_1",
        "operator": {"open_id": "ou_operator"},
        "context": {"open_message_id": "om_card_9"},
        "action": { "value": approve_btn["value"] }
    });
    let callback_payload = json!({ "header": {"event_id": "evt_1"}, "event": event });
    let raw = serde_json::to_vec(&callback_payload).unwrap();
    let encrypt_key = "feishu_enc_key";
    let mut hasher = Sha256::new();
    hasher.update(b"1700000000");
    hasher.update(b"cbnonce");
    hasher.update(encrypt_key.as_bytes());
    hasher.update(&raw);
    let sig = CallbackSignature {
        timestamp: "1700000000".into(),
        nonce: "cbnonce".into(),
        signature: hex::encode(hasher.finalize()),
    };

    let parsed = verify_and_parse_callback(&raw, nonce, Some(encrypt_key), Some(&sig)).unwrap();
    assert_eq!(parsed.interaction_id, interaction.id);
    assert_eq!(parsed.field, "decision");
    assert_eq!(parsed.choice, json!("approve"));
    assert_eq!(parsed.payload, json!({"decision": "approve"}));
    assert_eq!(parsed.operator_open_id.as_deref(), Some("ou_operator"));

    assert!(matches!(
        verify_and_parse_callback(&raw, "wrong_nonce", Some(encrypt_key), Some(&sig)),
        Err(ChannelError::Auth(_))
    ));
    let mut bad_sig = sig;
    bad_sig.signature = "0000".into();
    assert!(matches!(
        verify_and_parse_callback(&raw, nonce, Some(encrypt_key), Some(&bad_sig)),
        Err(ChannelError::Auth(_))
    ));
}

#[test]
fn card_builder_rejects_writeonly_secret_and_onboarding_interactions() {
    let write_only = json!({
        "type": "object",
        "properties": {
            "token": {"type": "string", "writeOnly": true}
        }
    });
    let err = build_interaction_card(&base_interaction(write_only, None), "n1").unwrap_err();
    assert!(matches!(err, ChannelError::SecretProjectionForbidden(_)));

    let api_key = json!({"type": "string", "format": "secret"});
    let creds = json!({"type": "object", "properties": {"api_key": api_key}});
    let nested_secret = json!({"type": "object", "properties": {"creds": creds}});
    let err = build_interaction_card(&base_interaction(nested_secret, None), "n1").unwrap_err();
    assert!(matches!(err, ChannelError::SecretProjectionForbidden(_)));

    let onboard = base_interaction(
        json!({"type": "object", "properties": {"app_id": {"type": "string"}}}),
        Some(InteractionAction::OnboardChannel {
            channel_id: Some(ChannelId::new()),
            name: Some("Feishu".into()),
            mode: None,
            delivery_policy: None,
        }),
    );
    let err = build_interaction_card(&onboard, "n1").unwrap_err();
    assert!(matches!(err, ChannelError::SecretProjectionForbidden(_)));
}

#[test]
fn alert_parser_preserves_explicit_fingerprint_and_hashes_missing_one() {
    let explicit = parse_alert(
        &json!({"title":"CPU high","severity":"critical","service":"api","fingerprint":"fp-1"}),
        "",
    )
    .unwrap();
    assert_eq!(
        explicit,
        AlertCard {
            title: "CPU high".into(),
            severity: "critical".into(),
            service: "api".into(),
            component: None,
            fingerprint: "fp-1".into()
        }
    );
    let hashed = parse_alert(
        &json!({"title":"CPU high","severity":"critical","service":"api","component":"worker"}),
        "",
    )
    .unwrap();
    assert!(hashed.fingerprint.starts_with("sha256:"));
    assert_eq!(
        hashed.fingerprint,
        workshop_channel::alert_fingerprint("CPU high", "critical", "api", Some("worker"))
    );
    assert!(parse_alert(&json!({"title":"x","severity":"debug","service":"api"}), "").is_none());
}

#[test]
fn card_callback_accepts_card20_payload_value() {
    let id = InteractionId::new();
    let payload = json!({"event":{"action":{"value":{"interaction_id":id,"action_nonce":"nonce","payload":{"decision":"approve"}}}}});
    let parsed = workshop_channel::parse_card_callback(&payload, "nonce").unwrap();
    assert_eq!(parsed.interaction_id, id);
    assert_eq!(parsed.payload, json!({"decision":"approve"}));
}
