use super::{SseFrame, WireRequest, endpoint};
use crate::types::{
    Effort, HarnessError, Message, Role, StopReason, StreamEvent, TokenUsage, ToolCall, ToolSpec,
    TurnReply, normalize_usage,
};
use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const VERSION: &str = "2023-06-01";

pub fn request(client: &Client, req: &WireRequest<'_>) -> RequestBuilder {
    let url = endpoint(&req.provider.base_url, "/v1/messages");
    let mut body = json!({
        "model": req.model,
        "stream": true,
        "max_tokens": req.max_tokens,
        "messages": encode_messages(req.messages),
    });
    if !req.system.is_empty() {
        body["system"] = json!([
            {
                "type": "text",
                "text": req.system,
                "cache_control": { "type": "ephemeral" },
            }
        ]);
    }
    if !req.tools.is_empty() {
        body["tools"] = encode_tools(req.tools);
    }
    if let Some(effort) = req.effort {
        let budget = match effort {
            Effort::Low => 1024,
            Effort::Medium => 4096,
            Effort::High => 8192,
            Effort::XHigh => 16384,
        };
        if req.max_tokens as usize > budget + 1024 {
            body["thinking"] = json!({ "type": "enabled", "budget_tokens": budget });
        }
    }
    let mut request = client
        .post(url)
        .header("x-api-key", &req.provider.api_key)
        .header("anthropic-version", VERSION);
    if let Some(session) = req.session_id.filter(|value| !value.is_empty()) {
        request = request.header("x-session-id", session);
    }
    request.json(&body)
}

fn encode_tools(tools: &[ToolSpec]) -> Value {
    let last = tools.len().saturating_sub(1);
    let items: Vec<Value> = tools
        .iter()
        .enumerate()
        .map(|(idx, t)| {
            let mut item = json!({
                "name": t.name,
                "description": t.description,
                "input_schema": t.parameters,
            });
            if idx == last {
                item["cache_control"] = json!({ "type": "ephemeral" });
            }
            item
        })
        .collect();
    Value::Array(items)
}

fn encode_messages(messages: &[Message]) -> Value {
    let mut out: Vec<Value> = Vec::new();
    let mut pending_tools: Vec<Value> = Vec::new();
    for msg in messages {
        if msg.role != Role::Tool && !pending_tools.is_empty() {
            out.push(json!({ "role": "user", "content": std::mem::take(&mut pending_tools) }));
        }
        match msg.role {
            Role::User => out.push(json!({ "role": "user", "content": msg.text })),
            Role::Assistant => out.push(encode_assistant(msg)),
            Role::Tool => push_tool_result(&mut pending_tools, msg),
        }
    }
    if !pending_tools.is_empty() {
        out.push(json!({ "role": "user", "content": pending_tools }));
    }
    Value::Array(out)
}

fn push_tool_result(pending_tools: &mut Vec<Value>, msg: &Message) {
    let Some(res) = &msg.tool_result else {
        return;
    };
    pending_tools.push(json!({
        "type": "tool_result",
        "tool_use_id": res.call_id,
        "content": res.content,
        "is_error": res.is_error,
    }));
}

fn encode_assistant(msg: &Message) -> Value {
    let mut blocks = Vec::new();
    if !msg.text.is_empty() {
        blocks.push(json!({ "type": "text", "text": msg.text }));
    }
    for call in &msg.tool_calls {
        blocks.push(json!({
            "type": "tool_use",
            "id": call.id,
            "name": call.name,
            "input": call.arguments,
        }));
    }
    if blocks.is_empty() {
        blocks.push(json!({ "type": "text", "text": "" }));
    }
    json!({ "role": "assistant", "content": blocks })
}

struct Block {
    kind: String,
    id: String,
    name: String,
    json: String,
}

#[derive(Default)]
pub struct State {
    text: String,
    reasoning: String,
    blocks: BTreeMap<usize, Block>,
    tool_calls: Vec<ToolCall>,
    input_tokens: u64,
    cache_read: u64,
    cache_create: u64,
    output_tokens: u64,
    stop: StopReason,
}

impl State {
    pub fn push(&mut self, frame: SseFrame) -> Result<Vec<StreamEvent>, HarnessError> {
        let data = frame.data.trim();
        let payload: Value = serde_json::from_str(data)
            .map_err(|err| HarnessError::Protocol(format!("anthropic sse json: {err}")))?;
        let kind = frame
            .event
            .as_deref()
            .or_else(|| payload["type"].as_str())
            .unwrap_or_default();
        let mut events = Vec::new();
        match kind {
            "message_start" => self.on_start(&payload["message"]["usage"], &mut events),
            "content_block_start" => self.on_block_start(&payload),
            "content_block_delta" => self.on_block_delta(&payload, &mut events),
            "content_block_stop" => self.on_block_stop(&payload, &mut events),
            "message_delta" => self.on_message_delta(&payload, &mut events),
            "error" => return Err(stream_error(&payload)),
            _ => {}
        }
        Ok(events)
    }

    fn on_start(&mut self, usage: &Value, events: &mut Vec<StreamEvent>) {
        if !usage.is_object() {
            return;
        }
        self.input_tokens = usage["input_tokens"].as_u64().unwrap_or(0);
        self.cache_read = usage["cache_read_input_tokens"].as_u64().unwrap_or(0);
        self.cache_create = usage["cache_creation_input_tokens"].as_u64().unwrap_or(0);
        self.output_tokens = usage["output_tokens"].as_u64().unwrap_or(0);
        events.push(StreamEvent::Usage(self.current_usage()));
    }

    fn on_block_start(&mut self, payload: &Value) {
        let idx = payload["index"].as_u64().unwrap_or(0) as usize;
        let block = &payload["content_block"];
        let kind = block["type"].as_str().unwrap_or_default().to_string();
        let id = block["id"].as_str().unwrap_or_default().to_string();
        let name = block["name"].as_str().unwrap_or_default().to_string();
        let seed = block
            .get("input")
            .filter(|v| v.is_object() && !v.as_object().is_some_and(serde_json::Map::is_empty))
            .map(Value::to_string)
            .unwrap_or_default();
        self.blocks.insert(
            idx,
            Block {
                kind,
                id,
                name,
                json: seed,
            },
        );
    }

    fn on_block_delta(&mut self, payload: &Value, events: &mut Vec<StreamEvent>) {
        let idx = payload["index"].as_u64().unwrap_or(0) as usize;
        let delta = &payload["delta"];
        match delta["type"].as_str() {
            Some("text_delta") => self.push_text(delta, events),
            Some("thinking_delta") => self.push_thinking(delta, events),
            Some("input_json_delta") => self.push_json(idx, delta),
            _ => {}
        }
    }

    fn push_text(&mut self, delta: &Value, events: &mut Vec<StreamEvent>) {
        if let Some(chunk) = delta["text"].as_str().filter(|s| !s.is_empty()) {
            self.text.push_str(chunk);
            events.push(StreamEvent::TextDelta(chunk.to_string()));
        }
    }

    fn push_thinking(&mut self, delta: &Value, events: &mut Vec<StreamEvent>) {
        if let Some(chunk) = delta["thinking"].as_str().filter(|s| !s.is_empty()) {
            self.reasoning.push_str(chunk);
            events.push(StreamEvent::ReasoningDelta(chunk.to_string()));
        }
    }

    fn push_json(&mut self, idx: usize, delta: &Value) {
        if let Some(part) = delta["partial_json"].as_str()
            && let Some(block) = self.blocks.get_mut(&idx)
        {
            block.json.push_str(part);
        }
    }

    fn on_block_stop(&mut self, payload: &Value, events: &mut Vec<StreamEvent>) {
        let idx = payload["index"].as_u64().unwrap_or(0) as usize;
        let Some(block) = self.blocks.remove(&idx) else {
            return;
        };
        if block.kind != "tool_use" {
            return;
        }
        let call = finalize_block(idx, block);
        events.push(StreamEvent::ToolCall(call.clone()));
        self.tool_calls.push(call);
    }

    fn on_message_delta(&mut self, payload: &Value, events: &mut Vec<StreamEvent>) {
        if let Some(reason) = payload["delta"]["stop_reason"].as_str() {
            self.stop = map_stop(reason);
        }
        if let Some(out) = payload["usage"]["output_tokens"].as_u64() {
            self.output_tokens = self.output_tokens.max(out);
            events.push(StreamEvent::Usage(self.current_usage()));
        }
    }

    fn current_usage(&self) -> TokenUsage {
        let total_input = self
            .input_tokens
            .saturating_add(self.cache_read)
            .saturating_add(self.cache_create);
        normalize_usage(total_input, self.cache_read, self.output_tokens, 0)
    }

    pub fn finish(mut self, emit: &mut impl FnMut(StreamEvent)) -> Result<TurnReply, HarnessError> {
        let pending = std::mem::take(&mut self.blocks);
        for (idx, block) in pending {
            if block.kind != "tool_use" {
                continue;
            }
            let call = finalize_block(idx, block);
            emit(StreamEvent::ToolCall(call.clone()));
            self.tool_calls.push(call);
        }
        let usage = self.current_usage();
        let stop = if !self.tool_calls.is_empty() {
            StopReason::ToolUse
        } else {
            self.stop
        };
        emit(StreamEvent::Done(stop.clone()));
        Ok(TurnReply {
            text: self.text,
            reasoning: self.reasoning,
            tool_calls: self.tool_calls,
            usage,
            stop,
        })
    }
}

fn stream_error(payload: &Value) -> HarnessError {
    let msg = payload["error"]["message"]
        .as_str()
        .unwrap_or("anthropic stream error");
    HarnessError::Transient {
        status: None,
        message: msg.to_string(),
    }
}

fn finalize_block(idx: usize, block: Block) -> ToolCall {
    let id = if block.id.is_empty() {
        format!("toolu_{idx}")
    } else {
        block.id
    };
    let trimmed = block.json.trim();
    let arguments = if trimmed.is_empty() {
        json!({})
    } else {
        serde_json::from_str(trimmed).unwrap_or_else(|_| json!({ "raw": block.json }))
    };
    ToolCall {
        id,
        name: block.name,
        arguments,
        extra_content: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::WireApi;

    #[test]
    fn session_affinity_sets_header() {
        let provider = crate::types::ProviderConfig {
            base_url: "https://example.test".into(),
            wire_api: WireApi::Anthropic,
            api_key: "key".into(),
        };
        let messages = [Message::user("hello")];
        let request = request(
            &Client::new(),
            &WireRequest {
                provider: &provider,
                model: "model",
                system: "",
                tools: &[],
                messages: &messages,
                max_tokens: 32,
                effort: None,
                session_id: Some("session-1"),
            },
        )
        .build()
        .unwrap();
        assert_eq!(request.headers()["x-session-id"], "session-1");
    }
}

fn map_stop(reason: &str) -> StopReason {
    match reason {
        "end_turn" => StopReason::EndTurn,
        "tool_use" => StopReason::ToolUse,
        "max_tokens" => StopReason::MaxTokens,
        "stop_sequence" => StopReason::StopSequence,
        other => StopReason::Other(other.to_string()),
    }
}
