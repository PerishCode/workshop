use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
use tempfile::tempdir;
use time::{Duration, OffsetDateTime};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use workshop_channel::{
    BotSecret, ChannelError, ChannelRuntimeSpec, ChannelVault, DevicePollResult, FeishuOAuthClient,
    KeyProvider, MachineKeyProvider, MemoryKeyProvider, OFFLINE_ACCESS_SCOPE, PrivateFile,
    UserSecret, build_http_client, token_stamp, verified_user_token,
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
                expected_open_id: None,
                bound_open_id: None,
                token_stamp: None,
                retained_return: None,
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

#[derive(Clone)]
struct MockReply {
    status: u16,
    body: String,
}

async fn handle_mock(mut stream: tokio::net::TcpStream, queue: Arc<Mutex<VecDeque<MockReply>>>) {
    let mut buf = vec![0u8; 8192];
    let _ = stream.read(&mut buf).await;
    let reply = queue.lock().unwrap().pop_front().unwrap_or(MockReply {
        status: 500,
        body: r#"{"error":"unexpected"}"#.into(),
    });
    let resp = format!(
        "HTTP/1.1 {} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        reply.status,
        reply.body.len(),
        reply.body
    );
    let _ = stream.write_all(resp.as_bytes()).await;
}

async fn spawn_mock_oauth(replies: Vec<MockReply>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let queue = Arc::new(Mutex::new(VecDeque::from(replies)));
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(handle_mock(stream, queue.clone()));
        }
    });
    format!("http://{addr}")
}

fn reply(status: u16, body: &str) -> MockReply {
    MockReply {
        status,
        body: body.to_string(),
    }
}

fn sample_user(
    tok: &str,
    expected: Option<&str>,
    bound: Option<&str>,
    stamp: Option<String>,
) -> UserSecret {
    UserSecret {
        app_id: "app_sample".into(),
        access_token: tok.into(),
        refresh_token: Some("user_refresh_alpha".into()),
        scopes: vec!["im:message".into(), OFFLINE_ACCESS_SCOPE.into()],
        expires_at: Some(OffsetDateTime::now_utc() + Duration::hours(1)),
        refresh_expires_at: Some(OffsetDateTime::now_utc() + Duration::days(30)),
        expected_open_id: expected.map(String::from),
        bound_open_id: bound.map(String::from),
        token_stamp: stamp,
        retained_return: None,
        status: UserGrantStatus::Active,
        last_error: None,
    }
}

#[test]
fn identity_stamp_and_expected_open_id_enforcement() {
    let dir = tempdir().unwrap();
    let vault = ChannelVault::with_provider(
        dir.path().join("vault"),
        Arc::new(MemoryKeyProvider::random().unwrap()),
    );
    let cid = ChannelId::new();
    let tok = "user_access_sample_alpha";
    let expected_stamp = token_stamp(tok);
    assert_eq!(expected_stamp.len(), 64);
    assert!(!expected_stamp.contains(tok));

    let mismatch = vault
        .put_user(
            cid,
            "user",
            &sample_user(tok, Some("ou_expected"), Some("ou_other"), None),
        )
        .unwrap_err();
    assert!(
        mismatch
            .to_string()
            .contains("bound open_id does not match expected_open_id")
    );

    let bad_stamp = vault.put_user(
        cid,
        "user",
        &sample_user(
            tok,
            Some("ou_expected"),
            Some("ou_expected"),
            Some("0".repeat(64)),
        ),
    );
    assert!(matches!(bad_stamp, Err(ChannelError::Auth(_))));

    let ok_state = vault
        .put_user(
            cid,
            "user",
            &sample_user(tok, Some("ou_expected"), Some("ou_expected"), None),
        )
        .unwrap();
    assert_eq!(
        ok_state.token_stamp.as_deref(),
        Some(expected_stamp.as_str())
    );
    assert_eq!(ok_state.bound_open_id.as_deref(), Some("ou_expected"));
    let handle = vault
        .issue_handle(cid, ActorKind::User, "user", CapabilityScope::UserRead, 60)
        .unwrap();
    let resolved = verified_user_token(&vault, &handle, CapabilityScope::UserRead).unwrap();
    assert_eq!(resolved.as_str(), tok);
}

#[tokio::test]
async fn oauth_device_refresh_uncertain_recover_and_revoke_cycle() {
    let dir = tempdir().unwrap();
    let keys = Arc::new(MemoryKeyProvider::random().unwrap());
    let vault = ChannelVault::with_provider(dir.path().join("vault"), keys);
    let cid = ChannelId::new();
    vault
        .put_bot(
            cid,
            "bot",
            &BotSecret {
                app_id: "app_dual".into(),
                app_secret: "bot_secret_dual".into(),
                encrypt_key: None,
                verification_token: None,
            },
        )
        .unwrap();

    let grant_v1 = r#"{"access_token":"tok_v1_secret","refresh_token":"ref_v1_secret","scope":"im:message offline_access","expires_in":3600,"refresh_token_expires_in":86400}"#;
    let grant_v2 = r#"{"access_token":"tok_v2_secret","refresh_token":"ref_v2_secret","scope":"im:message offline_access","expires_in":3600,"refresh_token_expires_in":86400}"#;
    let base = spawn_mock_oauth(vec![
        reply(
            200,
            r#"{"device_code":"raw_dev_code_hidden","user_code":"ABCD-1234","verification_uri":"https://auth.example/verify","expires_in":300,"interval":2}"#,
        ),
        reply(200, r#"{"error":"authorization_pending"}"#),
        reply(200, grant_v1),
        reply(200, r#"{"code":0,"data":{"open_id":"ou_wrong"}}"#),
        reply(200, grant_v2),
        reply(200, r#"{"code":0,"data":{"open_id":"ou_target"}}"#),
    ])
    .await;

    let oauth = FeishuOAuthClient::new(vault.clone(), build_http_client().unwrap(), Some(base));
    let started = oauth
        .start_device_login(
            cid,
            "user",
            &["im:message".into()],
            Some("ou_target"),
            false,
            None,
        )
        .await
        .unwrap();
    assert!(started.scopes.iter().any(|s| s == OFFLINE_ACCESS_SCOPE));
    assert_ne!(started.device_code_handle, "raw_dev_code_hidden");

    let pending = oauth
        .poll_device_login(cid, "user", Some(&started.session_id), false, None)
        .await
        .unwrap();
    assert!(matches!(pending, DevicePollResult::Pending { .. }));

    let mismatch = oauth
        .poll_device_login(cid, "user", Some(&started.session_id), false, None)
        .await
        .unwrap_err();
    assert!(
        mismatch
            .to_string()
            .contains("bound open_id does not match")
    );
    let mid = oauth.status(cid, "user").unwrap();
    assert_eq!(mid.user_status, UserGrantStatus::Uncertain);
    assert!(mid.has_retained_return);

    let recovered = oauth.recover(cid, "user", None, Some("ou_target")).unwrap();
    assert_eq!(recovered.status, UserGrantStatus::Active);
    assert!(!recovered.has_retained_return);
    assert_eq!(
        recovered.token_stamp.as_deref(),
        Some(token_stamp("tok_v1_secret").as_str())
    );

    let overwrite = oauth
        .start_device_login(cid, "user", &["im:message".into()], None, false, None)
        .await;
    assert!(matches!(overwrite, Err(ChannelError::Auth(_))));

    let refreshed = oauth.refresh_user_grant(cid, "user", None).await.unwrap();
    assert_eq!(refreshed.status, UserGrantStatus::Active);
    assert_eq!(
        refreshed.token_stamp.as_deref(),
        Some(token_stamp("tok_v2_secret").as_str())
    );

    let base_bad = spawn_mock_oauth(vec![reply(502, "partial-gateway-body")]).await;
    let err = oauth
        .refresh_user_grant(cid, "user", Some(&base_bad))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("502"));
    let st = oauth.status(cid, "user").unwrap();
    assert_eq!(st.user_status, UserGrantStatus::Uncertain);
    assert!(st.has_retained_return);

    let replay = oauth
        .refresh_user_grant(cid, "user", None)
        .await
        .unwrap_err();
    assert!(replay.to_string().contains("uncertain"));
    let handle = vault
        .issue_handle(cid, ActorKind::User, "user", CapabilityScope::UserRead, 60)
        .unwrap();
    assert!(verified_user_token(&vault, &handle, CapabilityScope::UserRead).is_err());

    let grant_v3 = r#"{"access_token":"tok_v3_secret","refresh_token":"ref_v3_secret","scope":"im:message offline_access","expires_in":3600}"#;
    let restored = oauth
        .recover(cid, "user", Some(grant_v3), Some("ou_target"))
        .unwrap();
    assert_eq!(restored.status, UserGrantStatus::Active);
    assert!(!restored.has_retained_return);
    assert_eq!(
        restored.token_stamp.as_deref(),
        Some(token_stamp("tok_v3_secret").as_str())
    );

    let revoked = oauth.revoke(cid, "user").unwrap();
    assert_eq!(revoked.status, UserGrantStatus::Revoked);
    assert!(!revoked.has_retained_return);
    assert!(revoked.token_stamp.is_none());
    let final_st = oauth.status(cid, "user").unwrap();
    assert!(final_st.has_bot_credentials);
    assert_eq!(final_st.user_status, UserGrantStatus::Revoked);
    let json = serde_json::to_string(&final_st).unwrap();
    assert!(!json.contains("bot_secret_dual"));
    assert!(!json.contains("tok_v3_secret"));
    assert!(!json.contains("ref_v3_secret"));
}
