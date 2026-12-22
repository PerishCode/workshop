use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tempfile::tempdir;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use workshop_channel::{
    BotSecret, ChannelError, ChannelVault, DeliveryAction, DeliveryClient, DeliveryCommand,
    DeliveryEngine, DeliveryJournal, DeliveryTransport, FeishuDelivery, MemoryKeyProvider,
    ReconcileAction, Result, SessionAuth, TenantTokenCache, TransportResult, build_http_client,
    serve_delivery_host_with,
};
use workshop_core::{
    ActorKind, CapabilityScope, ChannelId, DeliveryOutcome, DeliveryStatus, HostRole,
};

struct MockTransport {
    calls: Arc<AtomicUsize>,
    result: TransportResult,
}

impl DeliveryTransport for MockTransport {
    fn execute<'a>(
        &'a self,
        _command: &'a DeliveryCommand,
    ) -> Pin<Box<dyn Future<Output = Result<TransportResult>> + Send + 'a>> {
        let calls = self.calls.clone();
        let result = self.result.clone();
        Box::pin(async move {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(result)
        })
    }
}

fn sample_command(
    vault: &ChannelVault,
    channel_id: ChannelId,
    key: &str,
    scope: CapabilityScope,
) -> DeliveryCommand {
    let credential = vault
        .issue_handle(channel_id, ActorKind::Bot, "bot", scope, 300)
        .unwrap();
    DeliveryCommand {
        idempotency_key: key.into(),
        credential,
        api_base: None,
        action: DeliveryAction::SendMessage {
            receive_id_type: "chat_id".into(),
            receive_id: "oc_1".into(),
            msg_type: "text".into(),
            content: "{\"text\":\"SECRET_PAYLOAD_SHOULD_NOT_BE_IN_RECEIPT\"}".into(),
        },
    }
}

#[tokio::test]
async fn delivery_engine_forbids_blind_retry_on_unknown_and_redacts_journal() {
    let dir = tempdir().unwrap();
    let keys = Arc::new(MemoryKeyProvider::random().unwrap());
    let vault = ChannelVault::with_provider(dir.path().join("vault"), keys);
    let channel_id = ChannelId::new();
    vault
        .put_bot(
            channel_id,
            "bot",
            &BotSecret {
                app_id: "cli_1".into(),
                app_secret: "sec_123456".into(),
                encrypt_key: None,
                verification_token: None,
            },
        )
        .unwrap();

    let calls = Arc::new(AtomicUsize::new(0));
    let transport = Arc::new(MockTransport {
        calls: calls.clone(),
        result: TransportResult::Unknown {
            reason: "upstream 504 timeout".into(),
        },
    });
    let journal = DeliveryJournal::from_state_dir(dir.path());
    let engine = DeliveryEngine::new(journal.clone(), transport);
    let cmd = sample_command(
        &vault,
        channel_id,
        "idem-unknown-1",
        CapabilityScope::Delivery,
    );

    let first = engine.dispatch(&cmd).await.unwrap();
    assert!(first.outcome.is_unknown());
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let journal_raw = std::fs::read_to_string(journal.path()).unwrap();
    assert!(!journal_raw.contains("SECRET_PAYLOAD_SHOULD_NOT_BE_IN_RECEIPT"));
    assert!(!journal_raw.contains("sec_123456"));

    let retry = engine.dispatch(&cmd).await;
    assert!(matches!(retry, Err(ChannelError::UnknownOutcome { .. })));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let reconciled = engine
        .reconcile(
            &first.intent_id,
            ReconcileAction::MarkApplied {
                external_message_id: "om_recovered".into(),
                summary: Some("confirmed via audit".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(reconciled.outcome.status(), DeliveryStatus::Applied);
}

#[tokio::test]
async fn delivery_host_isolates_socket_and_enforces_idempotency() {
    let dir = tempdir().unwrap();
    let keys = Arc::new(MemoryKeyProvider::random().unwrap());
    let vault = ChannelVault::with_provider(dir.path().join("vault"), keys.clone());
    let auth = SessionAuth::with_provider(keys.clone());
    let channel_id = ChannelId::new();
    vault
        .put_bot(
            channel_id,
            "bot",
            &BotSecret {
                app_id: "cli_2".into(),
                app_secret: "sec_223456".into(),
                encrypt_key: None,
                verification_token: None,
            },
        )
        .unwrap();

    let calls = Arc::new(AtomicUsize::new(0));
    let transport = Arc::new(MockTransport {
        calls: calls.clone(),
        result: TransportResult::Applied {
            external_message_id: "om_applied_1".into(),
            summary: "sent".into(),
        },
    });
    let engine = DeliveryEngine::new(DeliveryJournal::from_state_dir(dir.path()), transport);
    let state_dir = dir.path().to_path_buf();
    let host_auth = auth.clone();
    let server =
        tokio::spawn(
            async move { serve_delivery_host_with(&state_dir, engine, host_auth, 3).await },
        );

    let sock = dir.path().join(HostRole::Delivery.socket_name());
    for _ in 0..80 {
        if sock.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(sock.exists());

    let client = DeliveryClient::connect_with_auth(&sock, &auth)
        .await
        .unwrap();
    let status = client.status().await.unwrap();
    assert_eq!(status.role, HostRole::Delivery);
    assert_eq!(status.generation, 3);

    let cmd = sample_command(&vault, channel_id, "idem-ok-1", CapabilityScope::Delivery);
    let first = client.execute(cmd.clone()).await.unwrap();
    let second = client.execute(cmd).await.unwrap();
    assert_eq!(first.intent_id, second.intent_id);
    assert!(matches!(first.outcome, DeliveryOutcome::Applied { .. }));
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    client.shutdown().await.unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(2), server).await;
}

#[tokio::test]
async fn feishu_delivery_reuses_pooled_http_client_and_caches_tenant_token() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let token_hits = Arc::new(AtomicUsize::new(0));
    let msg_hits = Arc::new(AtomicUsize::new(0));
    let th = token_hits.clone();
    let mh = msg_hits.clone();

    let server = tokio::spawn(async move {
        for _ in 0..3 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            let body = if req.contains("/tenant_access_token/internal") {
                th.fetch_add(1, Ordering::SeqCst);
                r#"{"code":0,"tenant_access_token":"t-cached-token","expire":7200}"#
            } else {
                mh.fetch_add(1, Ordering::SeqCst);
                r#"{"code":0,"data":{"message_id":"om_mock_42"}}"#
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        }
    });

    let dir = tempdir().unwrap();
    let keys = Arc::new(MemoryKeyProvider::random().unwrap());
    let vault = ChannelVault::with_provider(dir.path().join("vault"), keys);
    let channel_id = ChannelId::new();
    vault
        .put_bot(
            channel_id,
            "bot",
            &BotSecret {
                app_id: "cli_pool".into(),
                app_secret: "sec_pool_12345".into(),
                encrypt_key: None,
                verification_token: None,
            },
        )
        .unwrap();

    let http = build_http_client().unwrap();
    let delivery = FeishuDelivery::new(vault.clone(), TenantTokenCache::new(http));
    let mut cmd = sample_command(&vault, channel_id, "pool-1", CapabilityScope::Delivery);
    cmd.api_base = Some(format!("http://{addr}"));

    let r1 = delivery.send(&cmd).await.unwrap();
    let r2 = delivery.send(&cmd).await.unwrap();
    assert!(matches!(r1, TransportResult::Applied { .. }));
    assert!(matches!(r2, TransportResult::Applied { .. }));
    assert_eq!(token_hits.load(Ordering::SeqCst), 1);
    assert_eq!(msg_hits.load(Ordering::SeqCst), 2);

    let bad_cmd = sample_command(&vault, channel_id, "pool-bad", CapabilityScope::Ingress);
    assert!(matches!(
        delivery.send(&bad_cmd).await,
        Err(ChannelError::CapabilityDenied(_))
    ));
    let _ = server.await;
}

#[test]
fn high_frequency_actions_serialize_wire_shapes() {
    let edit = DeliveryAction::EditMessage {
        message_id: "om_1".into(),
        msg_type: "text".into(),
        content: "{\"text\":\"x\"}".into(),
    };
    let delete = DeliveryAction::DeleteReaction {
        message_id: "om_1".into(),
        reaction_id: "or_1".into(),
    };
    let reply = DeliveryAction::ReplyMessage {
        message_id: "om_1".into(),
        msg_type: "text".into(),
        content: "{}".into(),
        reply_in_thread: true,
    };
    assert_eq!(
        serde_json::to_value(edit).unwrap()["action"],
        "edit_message"
    );
    assert_eq!(
        serde_json::to_value(delete).unwrap()["action"],
        "delete_reaction"
    );
    assert_eq!(
        serde_json::to_value(reply).unwrap()["reply_in_thread"],
        true
    );
}

#[test]
fn read_queries_validate_tagged_actions() {
    let query: workshop_channel::ImReadQuery = serde_json::from_value(serde_json::json!({"action":"list_messages","container_id_type":"thread","container_id":"omt_1","page_size":999})).unwrap();
    assert!(matches!(
        query,
        workshop_channel::ImReadQuery::ListMessages { .. }
    ));
    let resource: workshop_channel::ImReadQuery = serde_json::from_value(serde_json::json!({"action":"download_resource","message_id":"om_1","file_key":"file_1","resource_type":"image"})).unwrap();
    assert!(matches!(
        resource,
        workshop_channel::ImReadQuery::DownloadResource { .. }
    ));
}
