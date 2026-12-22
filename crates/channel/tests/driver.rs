use prost::Message;
use workshop_channel::{FragmentBuffer, Frame, Header, parse_event};
use workshop_core::ChannelId;
#[test]
fn frame_roundtrip() {
    let frame = Frame {
        seq_id: 7,
        log_id: 8,
        service: 1,
        method: Frame::DATA,
        headers: vec![Header {
            key: "x".into(),
            value: "y".into(),
        }],
        payload_encoding: "json".into(),
        payload_type: "event".into(),
        payload: vec![1, 2],
        log_id_new: "z".into(),
    };
    assert_eq!(
        Frame::decode(frame.encode_to_vec().as_slice()).unwrap(),
        frame
    );
}
#[test]
fn fragments_reassemble() {
    let mut buffer = FragmentBuffer::default();
    assert!(buffer.insert("m".into(), 1, 2, 3, b"c".to_vec()).is_none());
    assert!(buffer.insert("m".into(), 1, 0, 3, b"a".to_vec()).is_none());
    assert_eq!(
        buffer.insert("m".into(), 1, 1, 3, b"b".to_vec()).unwrap(),
        b"abc"
    );
}
#[test]
fn parser_normalizes_and_filters() {
    let payload = serde_json::json!({"header":{"event_type":"im.message.receive_v1"},"event":{"sender":{"sender_type":"user","sender_id":{"open_id":"ou_x"}},"message":{"message_id":"m","chat_id":"c","chat_type":"group","root_id":"r","message_type":"text","content":"{\"text\":\"hi @_0\"}","mentions":[{"key":"@_0","name":"Bot","id":{"open_id":"ou_bot"}}]}}});
    let event = parse_event(
        ChannelId::new(),
        Some("ou_bot"),
        serde_json::to_string(&payload).unwrap().as_bytes(),
    )
    .unwrap()
    .unwrap();
    let ingress = event.ingress.unwrap();
    assert_eq!(ingress.text, "hi @Bot");
    assert!(ingress.mentioned_bot);
    assert_eq!(ingress.anchor_key, "thread:c/r");
}
#[test]
fn parser_drops_bot() {
    let payload = serde_json::json!({"header":{"event_type":"im.message.receive_v1"},"event":{"sender":{"sender_type":"bot","sender_id":{"open_id":"ou_bot"}},"message":{"message_id":"m"}}});
    assert!(
        parse_event(
            ChannelId::new(),
            Some("ou_bot"),
            serde_json::to_string(&payload).unwrap().as_bytes()
        )
        .unwrap()
        .is_none()
    );
}

#[tokio::test]
async fn driver_preserves_error_across_reconnect() {
    use std::{sync::Arc, time::Duration};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        sync::mpsc,
    };
    use workshop_channel::{
        BotSecret, ChannelRuntimeSpec, ChannelVault, HostEvent, MemoryKeyProvider, run_driver,
    };
    use workshop_core::{ActorKind, CapabilityScope, ChannelKind, ChannelStatus};

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).await;
            let body = r#"{"code":10003,"msg":"invalid ticket"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let keys = Arc::new(MemoryKeyProvider::random().unwrap());
    let vault = ChannelVault::with_provider(dir.path().join("vault"), keys);
    let cid = ChannelId::new();
    vault
        .put_bot(
            cid,
            "bot",
            &BotSecret {
                app_id: "cli_test".into(),
                app_secret: "sec_test".into(),
                encrypt_key: None,
                verification_token: None,
            },
        )
        .unwrap();
    let credential = vault
        .issue_handle(cid, ActorKind::Bot, "bot", CapabilityScope::Ingress, 60)
        .unwrap();
    let spec = ChannelRuntimeSpec {
        channel_id: cid,
        name: "test".into(),
        kind: ChannelKind::Feishu,
        api_base: Some(format!("http://{addr}")),
        app_id: "cli_test".into(),
        bot_open_id: None,
        credential,
        enabled: true,
    };
    let (tx, mut rx) = mpsc::unbounded_channel();
    let task = tokio::spawn(run_driver(
        spec,
        workshop_channel::build_http_client().unwrap(),
        vault,
        tx,
    ));

    let mut statuses = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(2), async {
        while statuses.len() < 3 {
            if let Some(HostEvent::StatusChanged { status, error, .. }) = rx.recv().await {
                statuses.push((status, error));
            }
        }
    })
    .await;
    task.abort();
    server.abort();

    assert_eq!(statuses.len(), 3, "{statuses:?}");
    assert_eq!(statuses[0].0, ChannelStatus::Connecting);
    assert_eq!(statuses[1].0, ChannelStatus::Degraded);
    assert!(
        statuses[1]
            .1
            .as_deref()
            .is_some_and(|e| e.contains("endpoint code 10003"))
    );
    assert_eq!(statuses[2].0, ChannelStatus::Connecting);
    assert!(
        statuses[2]
            .1
            .as_deref()
            .is_some_and(|e| e.contains("endpoint code 10003"))
    );
}
