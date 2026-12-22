use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tempfile::tempdir;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
};
use workshop_channel::{
    BotSecret, CHANNEL_PROTOCOL_VERSION, ChannelClient, ChannelError, ChannelRuntimeSpec,
    ChannelVault, HandshakeChallenge, HandshakeProof, HostRequest, HostResponse, MemoryKeyProvider,
    SessionAuth, serve_ingress_host_with, verify_peer_uid,
};
use workshop_core::{ActorKind, CapabilityScope, ChannelId, ChannelKind, HostRole};

async fn wait_socket(path: &std::path::Path) {
    for _ in 0..80 {
        if path.exists() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("socket did not appear: {}", path.display());
}

#[tokio::test]
async fn uds_peer_cred_accepts_owner_and_rejects_foreign_uid() {
    let (a, _b) = UnixStream::pair().unwrap();
    let uid = a.peer_cred().unwrap().uid();
    assert_eq!(verify_peer_uid(&a, uid).unwrap(), uid);
    let err = verify_peer_uid(&a, uid.wrapping_add(1)).unwrap_err();
    assert!(matches!(err, ChannelError::Auth(_)));
}

#[tokio::test]
async fn ingress_host_rejects_bad_nonce_and_generation_and_accepts_valid_auth() {
    let dir = tempdir().unwrap();
    let keys = Arc::new(MemoryKeyProvider::random().unwrap());
    let vault = ChannelVault::with_provider(dir.path().join("vault"), keys.clone());
    let auth = SessionAuth::with_provider(keys.clone());
    let state_dir = dir.path().to_path_buf();
    let host_vault = vault.clone();
    let host_auth = auth.clone();
    let server =
        tokio::spawn(
            async move { serve_ingress_host_with(&state_dir, host_vault, host_auth, 7).await },
        );

    let sock = dir.path().join(HostRole::Ingress.socket_name());
    wait_socket(&sock).await;
    assert!(dir.path().join("channel.sock").exists());

    {
        let stream = UnixStream::connect(&sock).await.unwrap();
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        let challenge: HandshakeChallenge =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(challenge.generation, 7);
        let mut proof = auth.prove(&challenge).unwrap();
        proof.nonce = "tampered-nonce-0000000000000000".into();
        let mut bytes = serde_json::to_vec(&proof).unwrap();
        bytes.push(b'\n');
        write.write_all(&bytes).await.unwrap();
        let reply = lines.next_line().await.unwrap().unwrap();
        let resp: HostResponse = serde_json::from_str(&reply).unwrap();
        assert!(matches!(resp, HostResponse::Error { .. }));
    }

    {
        let stream = UnixStream::connect(&sock).await.unwrap();
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        let challenge: HandshakeChallenge =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        let mut proof = auth.prove(&challenge).unwrap();
        proof.generation = 6;
        let mut bytes = serde_json::to_vec(&proof).unwrap();
        bytes.push(b'\n');
        write.write_all(&bytes).await.unwrap();
        let reply = lines.next_line().await.unwrap().unwrap();
        let resp: HostResponse = serde_json::from_str(&reply).unwrap();
        assert!(matches!(resp, HostResponse::Error { .. }));
    }

    {
        let wrong_auth = SessionAuth::with_provider(Arc::new(MemoryKeyProvider::random().unwrap()));
        let err = ChannelClient::connect_with_auth(&sock, &wrong_auth, 0).await;
        assert!(err.is_err());
    }

    let (client, _rx) = ChannelClient::connect_with_auth(&sock, &auth, 0)
        .await
        .unwrap();
    let status = client.status().await.unwrap();
    assert_eq!(status.role, HostRole::Ingress);
    assert_eq!(status.protocol_version, CHANNEL_PROTOCOL_VERSION);
    assert_eq!(status.generation, 7);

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
    let delivery_handle = vault
        .issue_handle(
            channel_id,
            ActorKind::Bot,
            "bot",
            CapabilityScope::Delivery,
            300,
        )
        .unwrap();
    {
        let stream = UnixStream::connect(&sock).await.unwrap();
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        let challenge: HandshakeChallenge =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        let proof: HandshakeProof = auth.prove(&challenge).unwrap();
        let mut pbytes = serde_json::to_vec(&proof).unwrap();
        pbytes.push(b'\n');
        write.write_all(&pbytes).await.unwrap();
        let req = HostRequest::UpsertChannel(ChannelRuntimeSpec {
            channel_id,
            name: "bad".into(),
            kind: ChannelKind::Feishu,
            api_base: None,
            app_id: "cli_1".into(),
            bot_open_id: None,
            credential: delivery_handle,
            enabled: false,
        });
        let mut rbytes = serde_json::to_vec(&req).unwrap();
        rbytes.push(b'\n');
        write.write_all(&rbytes).await.unwrap();
        let reply = lines.next_line().await.unwrap().unwrap();
        let resp: HostResponse = serde_json::from_str(&reply).unwrap();
        assert!(matches!(resp, HostResponse::Error { .. }));
    }

    client.shutdown().await.unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(2), server).await;
}

#[tokio::test]
async fn connect_times_out_on_silent_peer_and_ignores_legacy_socket() {
    let dir = tempdir().unwrap();
    let legacy = dir.path().join("channel.sock");
    let listener = UnixListener::bind(&legacy).unwrap();
    let silent = tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((stream, _)) = listener.accept().await {
            held.push(stream);
        }
    });

    let err = ChannelClient::connect_ingress(dir.path(), 0)
        .await
        .err()
        .expect("connect_ingress must not fall back to legacy channel.sock");
    assert!(matches!(err, ChannelError::Io(_)));

    let auth = SessionAuth::with_provider(Arc::new(MemoryKeyProvider::random().unwrap()));
    let started = Instant::now();
    let outcome = tokio::time::timeout(
        Duration::from_secs(5),
        ChannelClient::connect_with_auth(&legacy, &auth, 0),
    )
    .await
    .expect("handshake must time out instead of hanging");
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(4));
    match outcome {
        Err(ChannelError::Io(io_err)) => {
            assert_eq!(io_err.kind(), std::io::ErrorKind::TimedOut);
        }
        Err(other) => panic!("expected timeout io error, got {other}"),
        Ok(_) => panic!("silent peer must not succeed"),
    }

    silent.abort();
}
