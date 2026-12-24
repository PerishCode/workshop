use workshop_channel::delivery::{
    DeliveryAction,
    cage::{CageConfig, CageLayer, Ironcage},
};

fn send(content: &str) -> DeliveryAction {
    DeliveryAction::SendMessage {
        receive_id_type: "chat_id".into(),
        receive_id: "chat".into(),
        msg_type: "text".into(),
        content: content.into(),
    }
}

#[test]
fn allows_clean_template_card_and_blocks_sensitive_content() {
    let card = workshop_channel::render_card_template(
        "status",
        &serde_json::json!({"title":"Work","stage":"Done","stages":[{"label":"Done","state":"done"}]}),
    )
    .unwrap()
    .to_string();
    let clean = DeliveryAction::PatchCard {
        message_id: "m".into(),
        card: serde_json::from_str(&card).unwrap(),
    };
    let cage = Ironcage::new(CageConfig::default());
    assert!(cage.check(&clean).is_ok());
    for bad in ["/Users/private", "sk-abcdefghijklmnop", "@all"] {
        let action = DeliveryAction::PatchCard {
            message_id: "m".into(),
            card: serde_json::json!({"body":{"elements":[{"tag":"markdown","content":bad}]}}),
        };
        let error = cage.check(&action).unwrap_err();
        assert!(!error.reason.contains(bad));
    }
}

#[test]
fn blocks_trailing_mentions_and_paths() {
    let cage = Ironcage::new(CageConfig::default());
    assert_eq!(
        cage.check(&send("hello @all")).unwrap_err().layer,
        CageLayer::TextLimit
    );
    assert_eq!(
        cage.check(&send("/Users/example")).unwrap_err().layer,
        CageLayer::SensitivePath
    );
    assert!(cage.check(&send("email@allison.com")).is_ok());
    assert!(
        Ironcage::new(CageConfig::default())
            .check(&send("call"))
            .is_ok()
    );
}

#[test]
fn recalls_bypass_business_text_and_duplicate_checks() {
    let cage = Ironcage::new(CageConfig::default());
    let recall = DeliveryAction::DeleteMessage {
        message_id: "om_1".into(),
    };
    assert!(cage.check(&recall).is_ok());
    assert!(cage.check(&recall).is_ok());
}

#[test]
fn blocks_credentials_without_echoing() {
    let cage = Ironcage::new(CageConfig::default());
    let result = cage.check(&send("sk-abcdefghijklmnop"));
    let violation = result.unwrap_err();
    assert_eq!(violation.layer, CageLayer::CredentialLeak);
    assert!(!violation.reason.contains("abcdefghijklmnop"));
    assert!(violation.force_leader_fallback);
    assert!(cage.check(&send("task-123 disk-full ASIA-Pacific")).is_ok());
}

#[test]
fn attributes_credential_rules_and_allows_documentation() {
    let cage = Ironcage::new(CageConfig::default());
    let clean = [
        "https://example.com/docs https://example.com:8443/path role: developer",
        "--token <your-token> Authorization: Bearer <access_token> Bearer $API_TOKEN",
        "Bearer YOUR_TOKEN Bearer xxxx... postgres://user:<password>@db.local:5432/app",
        "Bearer <very_long_your_access_token_placeholder> $LONG_API_ACCESS_TOKEN_VAR",
    ];
    for text in clean {
        assert!(
            !workshop_channel::delivery::cage::has_credential(text, &[]),
            "{text}"
        );
        assert!(cage.check_content(&send(text)).is_ok(), "{text}");
    }
    let cases = [
        (
            "postgres://admin:S3cr3tPass99@db.local:5432/app",
            "uri_userinfo",
        ),
        (
            "A sentence. eyJabcdefgh.eyJijklmnop.randomsecretvalue!",
            "jwt_token",
        ),
        ("Bearer aB4dE6fG8hJ2kL5mN7pQ9rS1tU3vW5xY", "bearer_token"),
        (
            "Bearer \"aB4dE6fG8hJ2kL5mN7pQ9rS1tU3vW5xY\"",
            "bearer_token",
        ),
        ("sk-abcdefghijklmnop", "secret_prefix"),
        (concat!("AK", "IAABCDEFGHIJKLMNOP"), "aws_access_key"),
    ];
    for (text, rule) in cases {
        let violation = cage.check_content(&send(text)).unwrap_err();
        assert_eq!(violation.code, "credential_leak");
        assert_eq!(violation.subrule, Some(rule));
        assert!(!violation.reason.contains(text));
    }
    let private_key = format!("-----BEGIN {}-----", "PRIVATE KEY");
    let violation = cage.check_content(&send(&private_key)).unwrap_err();
    assert_eq!(violation.subrule, Some("private_key_pem"));
}

#[test]
fn rate_limits_repeated_sends() {
    let cage = Ironcage::new(CageConfig {
        chat_per_minute: 1,
        ..CageConfig::default()
    });
    assert!(cage.check(&send("first")).is_ok());
    assert!(cage.check(&send("second")).is_err());
}

#[test]
fn exempts_platform_native_ids_and_reports_inbound_secret_rules() {
    let cage = Ironcage::new(CageConfig::default());
    let native_ids = [
        "img_v3_029a_abc123def456ghi789".to_string(),
        "file_v3_029a_xyz987uvw654".to_string(),
        "ste_abc123def456ghi78901234".to_string(),
        format!("{}{}", "ou_", "abcdef0123456789abcdef0123456789"),
        format!("{}{}", "oc_", "abcdef0123456789abcdef0123456789"),
        format!("{}{}", "om_", "abcdef0123456789abcdef0123456789"),
        format!("{}{}", "cli_", "a1b2c3d4e5f67890"),
        "550e8400-e29b-41d4-a716-446655440000".to_string(),
        "https://example.com/a/b".to_string(),
        format!("{}{}{}", "img_v3_029a_", "sk-", "abcdef1234567890xyz"),
        "Bearer img_v3_029a_abc123def456ghi789".to_string(),
    ];
    for sample in &native_ids {
        let raw = serde_json::json!({"image_key": sample, "text": sample}).to_string();
        let report = workshop_channel::scan_inbound("interactive", sample, &raw);
        assert!(
            !report.flags.iter().any(|f| f == "secret_pattern"),
            "unexpected secret_pattern for {sample}: {:?}",
            report.flags
        );
        assert!(
            !workshop_channel::delivery::cage::has_credential(sample, &[]),
            "unexpected credential match for {sample}"
        );
        assert!(cage.check_content(&send(sample)).is_ok(), "{sample}");
    }
    let synthetic_sk = format!("{}{}", "sk-", "1234567890abcdef1234");
    let synthetic_ak = format!("{}{}", "AK", "IAABCDEFGHIJKLMNOP");
    let cases = [
        (synthetic_sk, "secret_prefix"),
        (synthetic_ak, "aws_access_key"),
        (
            "eyJabcdefgh.eyJijklmnop.randomsecretvalue".into(),
            "jwt_token",
        ),
        (
            "postgres://admin:S3cr3tPass99@db.local/db".into(),
            "uri_userinfo",
        ),
    ];
    for (secret, rule) in cases {
        let report = workshop_channel::scan_inbound("text", &secret, &secret);
        assert!(report.flags.iter().any(|f| f == "secret_pattern"));
        assert!(report.rules.iter().any(|r| r == rule), "{:?}", report.rules);
        assert!(!report.rules.iter().any(|r| r.contains(&secret)));
    }
}
