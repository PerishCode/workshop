use std::sync::Arc;
use tempfile::tempdir;
use time::{Duration, OffsetDateTime};
use workshop_channel::{
    BotSecret, ChannelError, ChannelRuntimeSpec, ChannelVault, KeyProvider, MachineKeyProvider,
    MemoryKeyProvider, PrivateFile, UserSecret,
};
use workshop_core::{
    ActorKind, CapabilityScope, ChannelId, ChannelKind, HostRole, UserGrantStatus,
};
use zeroize::Zeroize;

#[test]
fn machine_key_provider_atomic_0600_and_rotation() {
    let dir = tempdir().unwrap();
    let provider = MachineKeyProvider::from_state_dir(dir.path());
    let first = provider.load_or_create().unwrap();
    let second = provider.load_or_create().unwrap();
    assert_eq!(*first, *second);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir_mode = std::fs::metadata(provider.path().parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        let file_mode = std::fs::metadata(provider.path())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir_mode, 0o700);
        assert_eq!(file_mode, 0o600);
    }

    let rotated = provider.rotate().unwrap();
    assert_ne!(*first, *rotated);
    let loaded = provider.load_or_create().unwrap();
    assert_eq!(*rotated, *loaded);
}

#[cfg(unix)]
#[test]
fn private_file_rejects_world_readable_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let path = dir.path().join("secrets/test.bin");
    let file = PrivateFile::new(&path);
    file.write_atomic(b"top-secret").unwrap();
    assert_eq!(file.read().unwrap().as_slice(), b"top-secret");

    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let err = file.read().unwrap_err();
    assert!(matches!(err, ChannelError::Permission(_)));
}

#[test]
fn zeroize_and_debug_redaction_protect_secrets() {
    let mut raw = String::from("cli_super_secret_token_9999");
    raw.zeroize();
    assert!(raw.is_empty());

    let bot = BotSecret {
        app_id: "cli_app_1".into(),
        app_secret: "secret_bot_value_12345".into(),
        encrypt_key: Some("enc_key_value_67890".into()),
        verification_token: Some("verify_token_abcde".into()),
    };
    let debug = format!("{bot:?}");
    assert!(!debug.contains("secret_bot_value_12345"));
    assert!(!debug.contains("enc_key_value_67890"));
    assert!(!debug.contains("verify_token_abcde"));
    assert!(debug.contains("[redacted]"));
}

#[test]
fn dual_actor_isolation_and_handle_only_ipc_contain_zero_plaintext() {
    let dir = tempdir().unwrap();
    let keys = Arc::new(MemoryKeyProvider::random().unwrap());
    let vault = ChannelVault::with_provider(dir.path().join("vault"), keys);
    let channel_id = ChannelId::new();

    let bot_secret_val = "sec_bot_plaintext_never_in_ipc_987654";
    let enc_key_val = "enc_key_plaintext_never_in_ipc_456789";
    let user_access_val = "u_access_secret_token_only_delivery_111";
    let user_refresh_val = "u_refresh_secret_token_only_delivery_222";

    let bot_slot = vault
        .put_bot(
            channel_id,
            "bot",
            &BotSecret {
                app_id: "cli_same_app".into(),
                app_secret: bot_secret_val.into(),
                encrypt_key: Some(enc_key_val.into()),
                verification_token: Some("vt_plain_333".into()),
            },
        )
        .unwrap();
    assert_eq!(bot_slot.generation, 1);

    let user_state = vault
        .put_user(
            channel_id,
            "user",
            &UserSecret {
                app_id: "cli_same_app".into(),
                access_token: user_access_val.into(),
                refresh_token: Some(user_refresh_val.into()),
                scopes: vec!["im:message".into()],
                expires_at: Some(OffsetDateTime::now_utc() + Duration::hours(2)),
                refresh_expires_at: Some(OffsetDateTime::now_utc() + Duration::days(30)),
                status: UserGrantStatus::Active,
                last_error: None,
            },
        )
        .unwrap();
    assert_eq!(user_state.generation, 1);
    let state_json = serde_json::to_string(&user_state).unwrap();
    assert!(!state_json.contains(user_access_val));
    assert!(!state_json.contains(user_refresh_val));

    let ingress_handle = vault
        .issue_handle(
            channel_id,
            ActorKind::Bot,
            "bot",
            CapabilityScope::Ingress,
            300,
        )
        .unwrap();
    let delivery_handle = vault
        .issue_handle(
            channel_id,
            ActorKind::Bot,
            "bot",
            CapabilityScope::Delivery,
            300,
        )
        .unwrap();
    let user_handle = vault
        .issue_handle(
            channel_id,
            ActorKind::User,
            "user",
            CapabilityScope::UserRead,
            300,
        )
        .unwrap();

    let spec = ChannelRuntimeSpec {
        channel_id,
        name: "Feishu".into(),
        kind: ChannelKind::Feishu,
        api_base: None,
        app_id: "cli_same_app".into(),
        bot_open_id: Some("ou_bot".into()),
        credential: ingress_handle.clone(),
        enabled: true,
    };
    let wire = serde_json::to_string(&spec).unwrap();
    assert!(!wire.contains(bot_secret_val));
    assert!(!wire.contains(enc_key_val));
    assert!(!wire.contains("vt_plain_333"));
    assert!(!wire.contains(user_access_val));
    assert!(!wire.contains(user_refresh_val));

    let resolved_ingress = vault
        .resolve_bot(HostRole::Ingress, &ingress_handle, CapabilityScope::Ingress)
        .unwrap();
    assert_eq!(resolved_ingress.app_secret, bot_secret_val);

    assert!(matches!(
        vault.resolve_bot(
            HostRole::Delivery,
            &ingress_handle,
            CapabilityScope::Delivery
        ),
        Err(ChannelError::CapabilityDenied(_))
    ));
    assert!(matches!(
        vault.resolve_bot(
            HostRole::Ingress,
            &delivery_handle,
            CapabilityScope::Delivery
        ),
        Err(ChannelError::CapabilityDenied(_))
    ));
    assert!(matches!(
        vault.resolve_user(HostRole::Ingress, &user_handle, CapabilityScope::UserRead),
        Err(ChannelError::CapabilityDenied(_))
    ));
    assert!(matches!(
        vault.resolve_user(
            HostRole::Delivery,
            &ingress_handle,
            CapabilityScope::UserRead
        ),
        Err(ChannelError::CapabilityDenied(_))
    ));

    let resolved_user = vault
        .resolve_user(HostRole::Delivery, &user_handle, CapabilityScope::UserRead)
        .unwrap();
    assert_eq!(resolved_user.access_token, user_access_val);

    let bot_slot_v2 = vault
        .put_bot(
            channel_id,
            "bot",
            &BotSecret {
                app_id: "cli_same_app".into(),
                app_secret: "rotated_secret_value".into(),
                encrypt_key: None,
                verification_token: None,
            },
        )
        .unwrap();
    assert_eq!(bot_slot_v2.generation, 2);
    assert!(matches!(
        vault.resolve_bot(HostRole::Ingress, &ingress_handle, CapabilityScope::Ingress),
        Err(ChannelError::CapabilityDenied(_))
    ));
    assert!(
        vault
            .resolve_user(HostRole::Delivery, &user_handle, CapabilityScope::UserRead)
            .is_ok()
    );
}
