pub use crate::pbbp2::{Frame, Header};
use crate::{
    ChannelError, ChannelRuntimeSpec, HostEvent, RawIngress, Result, host_log, sanitize_error,
    vault::ChannelVault,
};
use futures_util::{SinkExt, StreamExt};
use prost::Message as ProstMessage;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use workshop_core::{
    CapabilityScope, ChannelId, ChannelStatus, HostRole, IngressMention, compute_anchor_key,
    normalize_mentions,
};
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ClientConfig {
    #[serde(rename = "PingInterval", default)]
    pub ping_interval: u64,
    #[serde(rename = "ReconnectCount", default)]
    pub reconnect_count: i32,
    #[serde(rename = "ReconnectInterval", default)]
    pub reconnect_interval: u64,
    #[serde(rename = "ReconnectNonce", default)]
    pub reconnect_nonce: serde_json::Value,
}
#[derive(Clone, Debug)]
pub struct FeishuEvent {
    pub event_type: String,
    pub ingress: Option<RawIngress>,
    pub card: Option<(String, serde_json::Value)>,
}
#[derive(Default)]
pub struct FragmentBuffer {
    entries: HashMap<(String, u64), (u32, HashMap<u32, Vec<u8>>, Instant)>,
}
impl FragmentBuffer {
    pub fn insert(
        &mut self,
        key: String,
        seq: u64,
        index: u32,
        sum: u32,
        payload: Vec<u8>,
    ) -> Option<Vec<u8>> {
        self.evict();
        let entry = self
            .entries
            .entry((key.clone(), seq))
            .or_insert_with(|| (sum, HashMap::new(), Instant::now()));
        entry.1.insert(index, payload);
        if entry.1.len() != entry.0 as usize {
            return None;
        }
        let mut out = Vec::new();
        for i in 0..entry.0 {
            out.extend(entry.1.remove(&i)?);
        }
        self.entries.remove(&(key, seq));
        Some(out)
    }
    pub fn evict(&mut self) {
        self.entries
            .retain(|_, (_, _, at)| at.elapsed() < Duration::from_secs(30));
    }
}
#[derive(Deserialize)]
struct EndpointResponse {
    code: i32,
    #[serde(default)]
    msg: Option<String>,
    #[serde(default)]
    data: Option<EndpointData>,
}
#[derive(Deserialize)]
struct EndpointData {
    #[serde(rename = "URL")]
    url: String,
    #[serde(rename = "ClientConfig", default)]
    client_config: ClientConfig,
}
pub async fn run(
    spec: ChannelRuntimeSpec,
    http: reqwest::Client,
    vault: ChannelVault,
    tx: mpsc::UnboundedSender<HostEvent>,
) {
    let mut delay = Duration::from_millis(100);
    let mut last_error;
    log_driver(spec.channel_id, "driver started");
    send_status(&tx, spec.channel_id, ChannelStatus::Connecting, None);
    loop {
        match connect_once(&spec, &http, &vault, &tx).await {
            Ok(()) => {
                delay = Duration::from_millis(100);
                last_error = None;
                log_driver(spec.channel_id, "websocket closed, reconnecting");
            }
            Err(err) => {
                let msg = sanitize_error(&err.to_string());
                let note = format!("connect error: {msg} (retry in {}ms)", delay.as_millis());
                log_driver(spec.channel_id, &note);
                last_error = Some(msg.clone());
                send_status(&tx, spec.channel_id, ChannelStatus::Degraded, Some(msg));
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(Duration::from_secs(30));
            }
        }
        send_status(
            &tx,
            spec.channel_id,
            ChannelStatus::Connecting,
            last_error.clone(),
        );
    }
}
fn proto_err(prefix: &str, err: impl ToString) -> ChannelError {
    ChannelError::Protocol(format!("{prefix}: {}", sanitize_error(&err.to_string())))
}
#[rustfmt::skip]
fn endpoint_decode_error(status: u16, body: &str, error: serde_json::Error) -> ChannelError {
    let safe = serde_json::from_str::<serde_json::Value>(body).ok().and_then(|value| value.as_object().map(|object| format!(" keys={} code={} msg={}", object.keys().cloned().collect::<Vec<_>>().join(","), object.get("code").and_then(serde_json::Value::as_i64).unwrap_or_default(), sanitize_error(object.get("msg").and_then(serde_json::Value::as_str).unwrap_or_default())))).unwrap_or_default();
    proto_err("endpoint decode failed", format!("http_status={status} serde={error}{safe}"))
}
async fn negotiate_endpoint(
    spec: &ChannelRuntimeSpec,
    http: &reqwest::Client,
    vault: &ChannelVault,
) -> Result<EndpointData> {
    let secret = vault.resolve_bot(
        HostRole::Ingress,
        &spec.credential,
        CapabilityScope::Ingress,
    )?;
    let base = spec
        .api_base
        .as_deref()
        .unwrap_or("https://open.feishu.cn")
        .trim_end_matches('/');
    let request = http
        .post(format!("{base}/callback/ws/endpoint"))
        .header("locale", "zh")
        .json(&serde_json::json!({"AppID": secret.app_id, "AppSecret": secret.app_secret}));
    drop(secret);
    let response = request
        .send()
        .await
        .map_err(|e| proto_err("endpoint request failed", e))?;
    let status = response.status();
    if !status.is_success() {
        return Err(ChannelError::Protocol(format!(
            "endpoint http status {}",
            status.as_u16()
        )));
    }
    let body = response
        .text()
        .await
        .map_err(|e| proto_err("endpoint decode failed", e))?;
    let endpoint: EndpointResponse = serde_json::from_str(&body)
        .map_err(|error| endpoint_decode_error(status.as_u16(), &body, error))?;
    if endpoint.code != 0 {
        let hint = endpoint
            .msg
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .map(|m| format!(": {}", sanitize_error(m)))
            .unwrap_or_default();
        return Err(ChannelError::Protocol(format!(
            "endpoint code {}{hint}",
            endpoint.code
        )));
    }
    endpoint
        .data
        .ok_or_else(|| ChannelError::Protocol("endpoint missing data".into()))
}
async fn connect_once(
    spec: &ChannelRuntimeSpec,
    http: &reqwest::Client,
    vault: &ChannelVault,
    tx: &mpsc::UnboundedSender<HostEvent>,
) -> Result<()> {
    log_driver(spec.channel_id, "negotiating endpoint");
    let endpoint = negotiate_endpoint(spec, http, vault).await?;
    let service_id = endpoint
        .url
        .split("service_id=")
        .nth(1)
        .and_then(|value| value.split('&').next())
        .and_then(|value| value.parse().ok())
        .unwrap_or_default();
    let (mut socket, _) = connect_async(endpoint.url)
        .await
        .map_err(|e| proto_err("websocket connect failed", e))?;
    let ping_secs = if endpoint.client_config.ping_interval == 0 {
        120
    } else {
        endpoint.client_config.ping_interval.clamp(10, 300)
    };
    log_driver(
        spec.channel_id,
        &format!("connected ping_interval_secs={ping_secs}"),
    );
    send_status(tx, spec.channel_id, ChannelStatus::Connected, None);
    let mut fragments = FragmentBuffer::default();
    let mut tick = tokio::time::interval(Duration::from_secs(ping_secs));
    while step_socket(spec, &mut socket, &mut fragments, tx, &mut tick, service_id).await? {}
    Ok(())
}
async fn step_socket<S>(
    spec: &ChannelRuntimeSpec,
    socket: &mut S,
    fragments: &mut FragmentBuffer,
    tx: &mpsc::UnboundedSender<HostEvent>,
    tick: &mut tokio::time::Interval,
    service_id: i32,
) -> Result<bool>
where
    S: futures_util::Stream<
            Item = std::result::Result<Message, tokio_tungstenite::tungstenite::Error>,
        > + futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error>
        + Unpin,
{
    tokio::select! {
        _ = tick.tick() => {
            let ping = Frame { seq_id: 0, log_id: 0, service: service_id, method: 0, headers: vec![Header { key: "type".into(), value: "ping".into() }], ..Default::default() };
            if service_id == 0 {
                socket.send(Message::Ping(Vec::new().into())).await?;
            } else {
                socket.send(Message::Binary(ping.encode_to_vec().into())).await?;
            }
            Ok(true)
        }
        message = socket.next() => {
            step_ws(spec, socket, fragments, tx, message).await
        }
    }
}
async fn step_ws<S>(
    spec: &ChannelRuntimeSpec,
    socket: &mut S,
    fragments: &mut FragmentBuffer,
    tx: &mpsc::UnboundedSender<HostEvent>,
    message: Option<std::result::Result<Message, tokio_tungstenite::tungstenite::Error>>,
) -> Result<bool>
where
    S: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
{
    let Some(message) = message else {
        return Ok(false);
    };
    handle_ws_message(spec, socket, fragments, tx, message?).await
}
async fn handle_ws_message<S>(
    spec: &ChannelRuntimeSpec,
    socket: &mut S,
    fragments: &mut FragmentBuffer,
    tx: &mpsc::UnboundedSender<HostEvent>,
    message: Message,
) -> Result<bool>
where
    S: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
{
    match message {
        Message::Binary(bytes) => {
            handle_binary_frame(spec, socket, fragments, tx, bytes.as_ref()).await?;
            Ok(true)
        }
        Message::Ping(v) => {
            socket.send(Message::Pong(v)).await?;
            Ok(true)
        }
        Message::Close(_) => Ok(false),
        _ => Ok(true),
    }
}
async fn handle_binary_frame<S>(
    spec: &ChannelRuntimeSpec,
    socket: &mut S,
    fragments: &mut FragmentBuffer,
    tx: &mpsc::UnboundedSender<HostEvent>,
    bytes: &[u8],
) -> Result<()>
where
    S: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
{
    let frame = Frame::decode(bytes).map_err(|e| ChannelError::Protocol(e.to_string()))?;
    if frame.method == Frame::CONTROL {
        return Ok(());
    }
    let Some((id, index, sum, data)) = frame_parts(&frame) else {
        return Ok(());
    };
    let Some(payload) = fragments.insert(id, frame.seq_id, index, sum, data) else {
        return Ok(());
    };
    let is_card = frame
        .headers
        .iter()
        .any(|header| header.key == "type" && header.value == "card")
        || std::str::from_utf8(&payload)
            .is_ok_and(|value| value.contains("\"event_type\":\"card.action.trigger\""));
    let mut ack = frame;
    let data = is_card
        .then(crate::card::callback_ack_data)
        .unwrap_or_default();
    ack.payload =
        serde_json::to_vec(&serde_json::json!({"code": 200, "headers": {}, "data": data}))?;
    ack.payload_encoding = "json".into();
    socket
        .send(Message::Binary(ack.encode_to_vec().into()))
        .await?;
    emit_parsed(spec, tx, &payload)
}

fn emit_parsed(
    spec: &ChannelRuntimeSpec,
    tx: &mpsc::UnboundedSender<HostEvent>,
    payload: &[u8],
) -> Result<()> {
    let Some(event) = parse_event(spec.channel_id, spec.bot_open_id.as_deref(), payload)? else {
        return Ok(());
    };
    if let Some(ingress) = event.ingress {
        let _ = tx.send(HostEvent::Ingress(ingress));
    } else if let Some((callback_id, payload)) = event.card {
        let _ = tx.send(HostEvent::CardAction {
            channel_id: spec.channel_id,
            callback_id,
            payload,
        });
    }
    Ok(())
}
fn frame_parts(frame: &Frame) -> Option<(String, u32, u32, Vec<u8>)> {
    let mut id = frame.seq_id.to_string();
    let mut index = 0;
    let mut sum = 1;
    for header in &frame.headers {
        match header.key.as_str() {
            "message_id" => id = header.value.clone(),
            "seq" => index = header.value.parse().ok()?,
            "sum" => sum = header.value.parse().ok()?,
            _ => {}
        }
    }
    Some((id, index, sum, frame.payload.clone()))
}
pub fn parse_event(
    channel_id: ChannelId,
    bot_open_id: Option<&str>,
    bytes: &[u8],
) -> Result<Option<FeishuEvent>> {
    let value: serde_json::Value = serde_json::from_slice(bytes)?;
    let event_type = value
        .pointer("/header/event_type")
        .or_else(|| value.get("type"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let data = value
        .get("event")
        .or_else(|| value.get("data"))
        .unwrap_or(&value);
    if event_type == "card.action.trigger" {
        let callback_id = data
            .get("callback_id")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .into();
        return Ok(Some(FeishuEvent {
            event_type,
            ingress: None,
            card: Some((callback_id, data.clone())),
        }));
    }
    if event_type != "im.message.receive_v1" {
        return Ok(None);
    }
    parse_message_event(channel_id, bot_open_id, event_type, data)
}
fn parse_message_event(
    channel_id: ChannelId,
    bot_open_id: Option<&str>,
    event_type: String,
    data: &serde_json::Value,
) -> Result<Option<FeishuEvent>> {
    let message = data.get("message").unwrap_or(data);
    let sender = data.get("sender").unwrap_or(&serde_json::Value::Null);
    let sender_id = sender
        .pointer("/sender_id/open_id")
        .or_else(|| sender.pointer("/sender_id/user_id"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let sender_type = string_field(sender, "sender_type");
    if sender_type == "bot" || bot_open_id.is_some_and(|id| id == sender_id) {
        return Ok(None);
    }
    let message_type = message
        .get("message_type")
        .and_then(|v| v.as_str())
        .unwrap_or("text");
    let raw = string_field(message, "content");
    let text = crate::card::flatten_message(message_type, &raw);
    let risk = crate::delivery::cage::risk::scan_inbound(message_type, &text, &raw);
    let mentions = message
        .get("mentions")
        .and_then(|v| v.as_array())
        .map(|xs| xs.iter().map(parse_mention).collect::<Vec<_>>())
        .unwrap_or_default();
    let mentioned_bot =
        bot_open_id.is_some_and(|id| mentions.iter().any(|m| m.open_id.as_deref() == Some(id)));
    let chat_type = string_field(message, "chat_type");
    let chat_id = string_field(message, "chat_id");
    let external_id = message
        .get("message_id")
        .or_else(|| message.get("external_id"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let root_id = message
        .get("root_id")
        .and_then(|v| v.as_str())
        .map(String::from);
    let parent_id = message
        .get("parent_id")
        .or_else(|| message.get("parent_message_id"))
        .and_then(|v| v.as_str())
        .map(String::from);
    let text = normalize_mentions(&text, &mentions);
    let ingress = RawIngress {
        channel_id,
        external_id: external_id.clone(),
        chat_id: chat_id.clone(),
        chat_type: chat_type.clone(),
        root_id: root_id.clone(),
        parent_id,
        anchor_key: compute_anchor_key(&chat_type, &chat_id, root_id.as_deref(), &external_id),
        sender_id,
        sender_name: sender
            .get("sender_name")
            .and_then(|v| v.as_str())
            .map(String::from),
        sender_type,
        mentions,
        mentioned_bot,
        text,
        raw_event_type: event_type.clone(),
        msg_type: Some(message_type.to_string()),
        raw_payload_json: Some(raw),
        risk_flags: risk.flags,
    };
    Ok(Some(FeishuEvent {
        event_type,
        ingress: Some(ingress),
        card: None,
    }))
}
fn log_driver(channel_id: ChannelId, msg: &str) {
    host_log("driver", &format!("channel={channel_id} {msg}"));
}
fn send_status(
    tx: &mpsc::UnboundedSender<HostEvent>,
    channel_id: ChannelId,
    status: ChannelStatus,
    error: Option<String>,
) {
    let _ = tx.send(HostEvent::StatusChanged {
        channel_id,
        status,
        error,
    });
}
fn string_field(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .into()
}
fn parse_mention(value: &serde_json::Value) -> IngressMention {
    IngressMention {
        key: string_field(value, "key"),
        name: string_field(value, "name"),
        open_id: value
            .pointer("/id/open_id")
            .and_then(|v| v.as_str())
            .map(String::from),
    }
}
