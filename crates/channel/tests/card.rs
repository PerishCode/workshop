use serde_json::json;
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};
use workshop_channel::{
    AlertCard, CallbackSignature, ChannelError, build_auto_footer, build_interaction_card,
    markdown_card, parse_alert, plain_with_footer, render_card_template, sanitize_card_markdown,
    strip_trailing_cjk_periods, verify_and_parse_callback,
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
        consumer_group_id: None,
        source_agent_id: None,
        task_id: None,
        dispatch_id: None,
        material_id: None,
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
        discuss: false,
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
fn p93_period_sanitizer_is_idempotent_and_respects_zones() {
    let input = "正文。\n- 要点。\n1. 项目。\n• 项目。\n根因已锁定。下一步正在验证。\n```\n代码。\n~~~\n仍在代码。\n```\n`代码。`\n「已完成。」\n“已完成。”\n『已完成。』\n省略。。。";
    let output = strip_trailing_cjk_periods(input);
    assert_eq!(
        output,
        "正文\n- 要点\n1. 项目\n• 项目\n根因已锁定。下一步正在验证\n```\n代码。\n~~~\n仍在代码。\n```\n`代码。`\n「已完成。」\n“已完成。”\n『已完成。』\n省略。。。"
    );
    assert_eq!(strip_trailing_cjk_periods(&output), output);
}

#[test]
fn p93_cards_and_footer_helpers() {
    let card = plain_with_footer(
        "## **A very long preview line that should be shortened cleanly**",
        Some("<&"),
    );
    assert!(card.get("header").is_none());
    assert_eq!(card["body"]["padding"], "12px 14px");
    assert_eq!(card["body"]["vertical_spacing"], "8px");
    assert!(card["config"]["summary"]["content"].as_str().unwrap().len() <= 60);
    assert!(
        card["body"]["elements"].as_array().unwrap().iter().any(
            |v| v["text_size"] == "notation" && v["content"].as_str().unwrap().contains("&lt;")
        )
    );
    let mut value = json!({"body":{"elements":[{"tag":"markdown","content":"正文。"},{"tag":"markdown","text_size":"notation","content":"保留。"}]}});
    sanitize_card_markdown(&mut value);
    assert_eq!(value["body"]["elements"][0]["content"], "正文");
    assert_eq!(value["body"]["elements"][1]["content"], "保留。");
    let footer = build_auto_footer(Some("agent"), Some("provider/model-name"), Some(3)).unwrap();
    assert!(footer.len() <= 64 && footer.contains("agent") && footer.contains("3s"));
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
        .find(|e| e["tag"] == "button" && e["behaviors"][0]["value"]["choice"] == "approve")
        .unwrap();
    assert_eq!(
        approve_btn["behaviors"][0]["value"]["interaction_id"],
        interaction.id.to_string()
    );
    assert_eq!(approve_btn["behaviors"][0]["value"]["action_nonce"], nonce);

    let event = json!({
        "callback_id": "cb_1",
        "operator": {"open_id": "ou_operator"},
        "context": {"open_message_id": "om_card_9"},
        "action": { "value": approve_btn["behaviors"][0]["value"] }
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

#[test]
fn card_templates_render_root_headers_and_collapsed_details() {
    let cases = [
        (
            "digest",
            json!({"title":"D","items":[{"status":"ready","title":"A","summary":"Done"}],"details":"More"}),
            "green",
        ),
        (
            "decision",
            json!({"title":"D","context":"Choose","options":[{"label":"A","title":"Alpha","summary":"Good"}]}),
            "orange",
        ),
        (
            "diagnosis",
            json!({"title":"D","verdict":"V","root_cause":"C","action_plan":"P","evidence":"E"}),
            "red",
        ),
        (
            "status",
            json!({"title":"D","stage":"A","stages":[{"label":"A","state":"active"}]}),
            "turquoise",
        ),
    ];
    for (kind, data, color) in cases {
        let card = render_card_template(kind, &data).unwrap();
        assert_eq!(card["schema"], "2.0");
        assert_eq!(card["config"]["update_multi"], true);
        assert_eq!(card["config"]["width_mode"], "default");
        assert!(card["config"].get("wide_screen_mode").is_none());
        assert_eq!(card["header"]["template"], color);
        assert!(card["body"].get("header").is_none());
        if kind == "digest" {
            assert_eq!(card["body"]["elements"][1]["expanded"], false);
        }
    }
}

fn assert_keys(value: &serde_json::Value, allowed: &[&str]) {
    for key in value.as_object().unwrap().keys() {
        assert!(allowed.contains(&key.as_str()), "unexpected key: {key}");
    }
}

fn validate_markdown(value: &serde_json::Value) {
    assert_keys(
        value,
        &[
            "tag",
            "content",
            "text_size",
            "text_align",
            "margin",
            "icon",
            "element_id",
        ],
    );
    assert_eq!(value["tag"], "markdown");
}

fn validate_panel(value: &serde_json::Value) {
    assert_keys(
        value,
        &[
            "tag",
            "expanded",
            "background_color",
            "header",
            "border",
            "vertical_spacing",
            "padding",
            "elements",
            "element_id",
        ],
    );
    assert_eq!(value["tag"], "collapsible_panel");
    assert!(value.get("width").is_none());
    assert_eq!(value["padding"], "0px");
    let header = &value["header"];
    assert_keys(
        header,
        &[
            "title",
            "background_color",
            "vertical_align",
            "padding",
            "width",
            "icon",
            "icon_position",
            "icon_expanded_angle",
        ],
    );
    let title = &header["title"];
    assert_keys(title, &["tag", "content"]);
    assert!(title.get("text_size").is_none());
    assert_eq!(header["width"], "auto_when_fold");
    assert_eq!(header["icon_position"], "follow_text");
    assert_eq!(header["icon_expanded_angle"], -180);
    assert_keys(
        &header["icon"],
        &["tag", "token", "color", "size", "img_key"],
    );
    for element in value["elements"].as_array().unwrap() {
        validate_markdown(element);
    }
}

fn validate_card_v2(value: &serde_json::Value) {
    assert_keys(value, &["schema", "config", "header", "body"]);
    assert_keys(&value["config"], &["update_multi", "width_mode", "summary"]);
    assert_keys(&value["config"]["summary"], &["content"]);
    if let Some(header) = value.get("header") {
        assert_keys(header, &["title", "template", "subtitle"]);
        assert_keys(&header["title"], &["tag", "content"]);
    }
    let body = &value["body"];
    assert_keys(
        body,
        &[
            "elements",
            "padding",
            "vertical_spacing",
            "direction",
            "horizontal_spacing",
            "horizontal_align",
            "vertical_align",
        ],
    );
    for element in body["elements"].as_array().unwrap() {
        match element["tag"].as_str() {
            Some("markdown") => validate_markdown(element),
            Some("collapsible_panel") => validate_panel(element),
            Some(tag) => panic!("unexpected element: {tag}"),
            None => panic!("element tag required"),
        }
    }
}

#[test]
fn p93b_all_templates_and_cards_conform_to_card_v2_whitelist() {
    let cases = [
        (
            "digest",
            json!({"title":"D","items":[{"status":"ready","title":"A","summary":"Done"}],"details":"More","footer":"Digest footer"}),
        ),
        (
            "decision",
            json!({"title":"D","context":"Choose","options":[{"label":"A","title":"Alpha","summary":"Good"}],"reply_hint":"Reply","footer":"Decision footer"}),
        ),
        (
            "diagnosis",
            json!({"title":"D","verdict":"V","root_cause":"C","action_plan":"P","evidence":"E","footer":"Diagnosis footer"}),
        ),
        (
            "status",
            json!({"title":"D","stage":"A","stages":[{"label":"A","state":"active"}],"footer":"Status footer"}),
        ),
    ];
    for (kind, data) in cases {
        let card = render_card_template(kind, &data).unwrap();
        validate_card_v2(&card);
        if kind == "status" {
            let footers = card["body"]["elements"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|element| element["text_size"] == "notation")
                .count();
            assert_eq!(footers, 1);
        }
    }
    validate_card_v2(&plain_with_footer("Body", Some("Footer")));
    validate_card_v2(&markdown_card(Some("Title"), "Body"));
    validate_card_v2(&markdown_card(None, "Body"));
}

#[test]
fn card_templates_reject_unknown_and_missing_fields() {
    assert!(render_card_template("unknown", &json!({})).is_err());
    assert!(render_card_template("status", &json!({"title":"x"})).is_err());
}

#[test]
fn flattens_interactive_cards_v1_and_v2() {
    let v1 = json!({
        "config": {"wide_screen_mode": true},
        "header": {"title": {"tag": "plain_text", "content": "Legacy Report"}},
        "elements": [
            {"tag": "div", "text": {"tag": "lark_md", "content": "Summary line"}, "fields": [{"text": {"tag": "plain_text", "content": "Owner: team-a"}}]},
            {"tag": "markdown", "content": "Markdown body"},
            {"tag": "note", "elements": [{"tag": "plain_text", "content": "Footnote text"}]},
            {"tag": "column_set", "columns": [{"tag": "column", "elements": [{"tag": "plain_text", "content": "Col cell"}]}]},
            {"tag": "action", "actions": [{"tag": "button", "text": {"tag": "plain_text", "content": "Open"}}]},
            {"tag": "img", "img_key": "img_v3_029a_abc123def456ghi789"}
        ]
    });
    let out1 = workshop_channel::flatten_message("interactive", &v1.to_string());
    assert_ne!(out1, "[card]");
    assert!(out1.contains("Legacy Report"), "{out1}");
    assert!(out1.contains("Summary line"), "{out1}");
    assert!(out1.contains("Owner: team-a"), "{out1}");
    assert!(out1.contains("Markdown body"), "{out1}");
    assert!(out1.contains("Footnote text"), "{out1}");
    assert!(out1.contains("Col cell"), "{out1}");
    assert!(out1.contains("[button: Open]"), "{out1}");
    assert!(!out1.contains("img_v3_029a_"), "{out1}");

    let panel = json!({
        "tag": "collapsible_panel",
        "header": {"title": {"tag": "plain_text", "content": "Details"}},
        "elements": [{"tag": "markdown", "content": "Nested detail text"}]
    });
    let v2 = json!({
        "schema": "2.0",
        "config": {"summary": {"content": "ignored"}},
        "header": {"title": {"tag": "plain_text", "content": "Release Digest"}},
        "body": {
            "elements": [
                {"tag": "markdown", "content": "All checks passed"},
                panel
            ]
        }
    });
    let out2 = workshop_channel::flatten_message("interactive", &v2.to_string());
    assert_ne!(out2, "[card]");
    assert!(out2.contains("Release Digest"), "{out2}");
    assert!(out2.contains("All checks passed"), "{out2}");
    assert!(out2.contains("Details"), "{out2}");
    assert!(out2.contains("Nested detail text"), "{out2}");

    let empty = json!({"config": {"update_multi": true}, "body": {"elements": [{"tag": "img", "img_key": "img_v3_empty"}]}});
    assert_eq!(
        workshop_channel::flatten_message("interactive", &empty.to_string()),
        "[card]"
    );
}
