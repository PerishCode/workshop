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
