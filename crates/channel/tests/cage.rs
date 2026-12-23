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
fn rate_limits_repeated_sends() {
    let cage = Ironcage::new(CageConfig {
        chat_per_minute: 1,
        ..CageConfig::default()
    });
    assert!(cage.check(&send("first")).is_ok());
    assert!(cage.check(&send("second")).is_err());
}
