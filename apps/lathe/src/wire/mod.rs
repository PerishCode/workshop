pub mod anthropic;
pub mod chat;
pub mod responses;
pub mod retry;

use crate::engine::Cancel;
use crate::types::{
    Effort, HarnessError, Message, ProviderConfig, StreamEvent, ToolSpec, TurnReply, WireApi,
};
use futures_util::StreamExt;
use reqwest::Client;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct SseFrame {
    pub event: Option<String>,
    pub data: String,
}

#[derive(Default)]
pub struct SseParser {
    buffer: Vec<u8>,
    event: Option<String>,
    data: Vec<String>,
}

impl SseParser {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<SseFrame> {
        self.buffer.extend_from_slice(chunk);
        let mut frames = Vec::new();
        while let Some(pos) = self.buffer.iter().position(|b| *b == b'\n') {
            let mut line: Vec<u8> = self.buffer.drain(..=pos).collect();
            if line.last() == Some(&b'\n') {
                line.pop();
            }
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            let text = String::from_utf8_lossy(&line).into_owned();
            if let Some(frame) = self.handle_line(&text) {
                frames.push(frame);
            }
        }
        frames
    }

    pub fn finish(&mut self) -> Option<SseFrame> {
        if !self.buffer.is_empty() {
            let rest = std::mem::take(&mut self.buffer);
            let text = String::from_utf8_lossy(&rest).into_owned();
            let _ = self.handle_line(text.trim_end_matches('\r'));
        }
        self.flush()
    }

    fn handle_line(&mut self, line: &str) -> Option<SseFrame> {
        if line.is_empty() {
            return self.flush();
        }
        if line.starts_with(':') {
            return None;
        }
        let (field, raw) = match line.split_once(':') {
            Some((k, v)) => (k, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        match field {
            "event" => self.event = Some(raw.to_string()),
            "data" => self.data.push(raw.to_string()),
            _ => {}
        }
        None
    }

    fn flush(&mut self) -> Option<SseFrame> {
        if self.data.is_empty() {
            self.event = None;
            return None;
        }
        let frame = SseFrame {
            event: self.event.take(),
            data: self.data.join("\n"),
        };
        self.data.clear();
        Some(frame)
    }
}

pub fn endpoint(base_url: &str, suffix: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if base.ends_with(suffix) {
        return base.to_string();
    }
    if suffix == "/v1/messages" && base.ends_with("/v1") {
        return format!("{base}/messages");
    }
    if suffix == "/v1/messages" && base.ends_with("/messages") {
        return base.to_string();
    }
    if suffix.starts_with('/') {
        return format!("{base}{suffix}");
    }
    format!("{base}/{suffix}")
}

pub fn build_client(timeout: Duration) -> Result<Client, HarnessError> {
    Client::builder()
        .connect_timeout(timeout.min(Duration::from_secs(30)))
        .build()
        .map_err(|err| HarnessError::Transient {
            status: None,
            message: err.to_string(),
        })
}

pub struct WireRequest<'a> {
    pub provider: &'a ProviderConfig,
    pub model: &'a str,
    pub system: &'a str,
    pub tools: &'a [ToolSpec],
    pub messages: &'a [Message],
    pub max_tokens: u32,
    pub effort: Option<Effort>,
    pub session_id: Option<&'a str>,
}

pub async fn stream_once(
    client: &Client,
    req: &WireRequest<'_>,
    stall_timeout: Duration,
    cancel: &Cancel,
    emit: &mut impl FnMut(StreamEvent),
) -> Result<TurnReply, HarnessError> {
    let response = send_request(client, req, stall_timeout, cancel).await?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(read_error_response(response, status).await);
    }
    read_stream(response, req.provider.wire_api, stall_timeout, cancel, emit).await
}

async fn send_request(
    client: &Client,
    req: &WireRequest<'_>,
    stall_timeout: Duration,
    cancel: &Cancel,
) -> Result<reqwest::Response, HarnessError> {
    let builder = match req.provider.wire_api {
        WireApi::Chat => chat::request(client, req),
        WireApi::Responses => responses::request(client, req),
        WireApi::Anthropic => anthropic::request(client, req),
    };
    tokio::select! {
        _ = cancel.cancelled() => Err(HarnessError::Cancelled),
        res = tokio::time::timeout(stall_timeout, builder.send()) => {
            let inner = res.map_err(|_| HarnessError::Stalled(stall_timeout))?;
            inner.map_err(|err| HarnessError::Transient {
                status: err.status().map(|s| s.as_u16()),
                message: err.to_string(),
            })
        }
    }
}

async fn read_error_response(response: reqwest::Response, status: u16) -> HarnessError {
    let retry_after = retry::parse_retry_after(response.headers());
    let body = response.text().await.unwrap_or_default();
    let message = extract_error_message(&body);
    retry::classify_http(status, message, retry_after)
}

fn extract_error_message(body: &str) -> String {
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(msg) = json["error"]["message"].as_str() {
            return msg.to_string();
        }
        if let Some(msg) = json["error"].as_str() {
            return msg.to_string();
        }
        if let Some(msg) = json["message"].as_str() {
            return msg.to_string();
        }
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return "empty error response".into();
    }
    trimmed.chars().take(400).collect()
}

async fn read_stream(
    response: reqwest::Response,
    api: WireApi,
    stall_timeout: Duration,
    cancel: &Cancel,
    emit: &mut impl FnMut(StreamEvent),
) -> Result<TurnReply, HarnessError> {
    let mut stream = response.bytes_stream();
    let mut parser = SseParser::default();
    let mut state = Decoder::new(api);
    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => return Err(HarnessError::Cancelled),
            res = tokio::time::timeout(stall_timeout, stream.next()) => {
                res.map_err(|_| HarnessError::Stalled(stall_timeout))?
            }
        };
        let Some(chunk) = next else {
            break;
        };
        let bytes = chunk.map_err(|err| HarnessError::Transient {
            status: None,
            message: err.to_string(),
        })?;
        emit(StreamEvent::Heartbeat);
        for frame in parser.push(&bytes) {
            for event in state.push(frame)? {
                emit(event);
            }
        }
    }
    if let Some(frame) = parser.finish() {
        for event in state.push(frame)? {
            emit(event);
        }
    }
    state.finish(emit)
}

enum Decoder {
    Chat(chat::State),
    Responses(responses::State),
    Anthropic(anthropic::State),
}

impl Decoder {
    fn new(api: WireApi) -> Self {
        match api {
            WireApi::Chat => Self::Chat(chat::State::default()),
            WireApi::Responses => Self::Responses(responses::State::default()),
            WireApi::Anthropic => Self::Anthropic(anthropic::State::default()),
        }
    }

    fn push(&mut self, frame: SseFrame) -> Result<Vec<StreamEvent>, HarnessError> {
        match self {
            Self::Chat(s) => s.push(frame),
            Self::Responses(s) => s.push(frame),
            Self::Anthropic(s) => s.push(frame),
        }
    }

    fn finish(self, emit: &mut impl FnMut(StreamEvent)) -> Result<TurnReply, HarnessError> {
        match self {
            Self::Chat(s) => s.finish(emit),
            Self::Responses(s) => s.finish(emit),
            Self::Anthropic(s) => s.finish(emit),
        }
    }
}
