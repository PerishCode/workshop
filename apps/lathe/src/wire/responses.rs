use super::{SseFrame, WireRequest, endpoint};
use crate::types::{
    HarnessError, Message, Role, StopReason, StreamEvent, TokenUsage, ToolCall, ToolSpec,
    TurnReply, normalize_usage,
};
use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

pub fn request(client: &Client, req: &WireRequest<'_>) -> RequestBuilder {
    let url = endpoint(&req.provider.base_url, "/responses");
    let mut body = json!({
        "model": req.model,
        "stream": true,
        "input": encode_input(req.messages),
        "max_output_tokens": req.max_tokens,
    });
    if !req.system.is_empty() {
        body["instructions"] = json!(req.system);
    }
    if !req.tools.is_empty() {
        body["tools"] = encode_tools(req.tools);
    }
    if let Some(effort) = req.effort {
        body["reasoning"] = json!({ "effort": effort.slug() });
    }
    let mut request = client.post(url).bearer_auth(&req.provider.api_key);
    if let Some(session) = req.session_id.filter(|value| !value.is_empty()) {
        request = request.header("x-session-id", session);
        body["prompt_cache_key"] = json!(session);
    }
    request.json(&body)
}

fn encode_tools(tools: &[ToolSpec]) -> Value {
    let items: Vec<Value> = tools.iter().map(encode_tool).collect();
    Value::Array(items)
}

fn encode_tool(t: &ToolSpec) -> Value {
    json!({
        "type": "function",
        "name": t.name,
        "description": t.description,
        "parameters": t.parameters,
    })
}

fn encode_input(messages: &[Message]) -> Value {
    let mut items = Vec::new();
    for msg in messages {
        match msg.role {
            Role::User => items.push(json!({ "role": "user", "content": msg.text })),
            Role::Assistant => encode_assistant(msg, &mut items),
            Role::Tool => push_tool_result(&mut items, msg),
        }
    }
    Value::Array(items)
}

fn push_tool_result(items: &mut Vec<Value>, msg: &Message) {
    let Some(res) = &msg.tool_result else {
        return;
    };
    items.push(json!({
        "type": "function_call_output",
        "call_id": res.call_id,
        "output": res.content,
    }));
}

fn encode_assistant(msg: &Message, items: &mut Vec<Value>) {
    if !msg.text.is_empty() {
        items.push(json!({
            "role": "assistant",
            "content": [{ "type": "output_text", "text": msg.text }],
        }));
    }
    for call in &msg.tool_calls {
        items.push(json!({
            "type": "function_call",
            "call_id": call.id,
            "name": call.name,
            "arguments": call.arguments.to_string(),
        }));
    }
}

#[derive(Default)]
struct PendingCall {
    call_id: String,
    name: String,
    args: String,
}

#[derive(Default)]
pub struct State {
    text: String,
    reasoning: String,
    calls: BTreeMap<String, PendingCall>,
    emitted: HashSet<String>,
    usage: Option<TokenUsage>,
    stop: StopReason,
}

impl State {
    pub fn push(&mut self, frame: SseFrame) -> Result<Vec<StreamEvent>, HarnessError> {
        let data = frame.data.trim();
        if data == "[DONE]" {
            return Ok(Vec::new());
        }
        let payload: Value = serde_json::from_str(data)
            .map_err(|err| HarnessError::Protocol(format!("responses sse json: {err}")))?;
        let kind = frame
            .event
            .as_deref()
            .or_else(|| payload["type"].as_str())
            .unwrap_or_default();
        let mut events = Vec::new();
        match kind {
            "response.output_text.delta" => self.push_text(&payload, &mut events),
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                self.push_reasoning(&payload, &mut events)
            }
            "response.output_item.added" => self.item_added(&payload["item"]),
            "response.function_call_arguments.delta" => self.args_delta(&payload),
            "response.function_call_arguments.done" => self.args_done(&payload),
            "response.output_item.done" => self.item_done(&payload["item"], &mut events),
            "response.completed" => self.completed(&payload["response"], &mut events),
            "response.failed" | "error" => return Err(failed_error(&payload)),
            _ => {}
        }
        Ok(events)
    }

    fn push_text(&mut self, payload: &Value, events: &mut Vec<StreamEvent>) {
        if let Some(delta) = payload["delta"].as_str().filter(|s| !s.is_empty()) {
            self.text.push_str(delta);
            events.push(StreamEvent::TextDelta(delta.to_string()));
        }
    }

    fn push_reasoning(&mut self, payload: &Value, events: &mut Vec<StreamEvent>) {
        if let Some(delta) = payload["delta"].as_str().filter(|s| !s.is_empty()) {
            self.reasoning.push_str(delta);
            events.push(StreamEvent::ReasoningDelta(delta.to_string()));
        }
    }

    fn item_added(&mut self, item: &Value) {
        if item["type"] != "function_call" {
            return;
        }
        let key = item_key(item);
        let entry = self.calls.entry(key).or_default();
        if let Some(cid) = item["call_id"].as_str().filter(|s| !s.is_empty()) {
            entry.call_id = cid.to_string();
        }
        if let Some(name) = item["name"].as_str().filter(|s| !s.is_empty()) {
            entry.name = name.to_string();
        }
        if let Some(args) = item["arguments"].as_str().filter(|s| !s.is_empty()) {
            entry.args = args.to_string();
        }
    }

    fn args_delta(&mut self, payload: &Value) {
        let key = payload["item_id"]
            .as_str()
            .or_else(|| payload["call_id"].as_str())
            .unwrap_or("default")
            .to_string();
        let entry = self.calls.entry(key).or_default();
        if let Some(delta) = payload["delta"].as_str() {
            entry.args.push_str(delta);
        }
    }

    fn args_done(&mut self, payload: &Value) {
        let key = payload["item_id"]
            .as_str()
            .or_else(|| payload["call_id"].as_str())
            .unwrap_or("default")
            .to_string();
        let entry = self.calls.entry(key).or_default();
        if let Some(args) = payload["arguments"].as_str() {
            entry.args = args.to_string();
        }
        if let Some(name) = payload["name"].as_str().filter(|s| !s.is_empty()) {
            entry.name = name.to_string();
        }
    }

    fn item_done(&mut self, item: &Value, events: &mut Vec<StreamEvent>) {
        if item["type"] != "function_call" {
            return;
        }
        let key = item_key(item);
        let entry = self.calls.entry(key.clone()).or_default();
        if let Some(cid) = item["call_id"].as_str().filter(|s| !s.is_empty()) {
            entry.call_id = cid.to_string();
        }
        if let Some(name) = item["name"].as_str().filter(|s| !s.is_empty()) {
            entry.name = name.to_string();
        }
        if let Some(args) = item["arguments"].as_str().filter(|s| !s.is_empty()) {
            entry.args = args.to_string();
        }
        if self.emitted.insert(key.clone()) {
            let call = build_call(&key, entry);
            events.push(StreamEvent::ToolCall(call));
        }
    }

    fn completed(&mut self, response: &Value, events: &mut Vec<StreamEvent>) {
        if let Some(usage) = parse_usage(&response["usage"]) {
            self.usage = Some(usage.clone());
            events.push(StreamEvent::Usage(usage));
        }
        if let Some(reason) = response["stop_reason"].as_str() {
            self.stop = StopReason::Other(reason.to_string());
        }
        if let Some(items) = response["output"].as_array() {
            for item in items {
                self.item_done(item, events);
            }
        }
    }

    pub fn finish(self, emit: &mut impl FnMut(StreamEvent)) -> Result<TurnReply, HarnessError> {
        let mut tool_calls = Vec::new();
        for (key, entry) in &self.calls {
            let call = build_call(key, entry);
            if !self.emitted.contains(key) {
                emit(StreamEvent::ToolCall(call.clone()));
            }
            tool_calls.push(call);
        }
        let stop = if !tool_calls.is_empty() {
            StopReason::ToolUse
        } else {
            self.stop
        };
        emit(StreamEvent::Done(stop.clone()));
        Ok(TurnReply {
            text: self.text,
            reasoning: self.reasoning,
            tool_calls,
            usage: self.usage.unwrap_or_default(),
            stop,
        })
    }
}

fn item_key(item: &Value) -> String {
    item["id"]
        .as_str()
        .or_else(|| item["call_id"].as_str())
        .unwrap_or("default")
        .to_string()
}

fn build_call(key: &str, entry: &PendingCall) -> ToolCall {
    let id = if entry.call_id.is_empty() {
        key.to_string()
    } else {
        entry.call_id.clone()
    };
    let trimmed = entry.args.trim();
    let arguments = if trimmed.is_empty() {
        json!({})
    } else {
        serde_json::from_str(trimmed).unwrap_or_else(|_| json!({ "raw": entry.args }))
    };
    ToolCall {
        id,
        name: entry.name.clone(),
        arguments,
        extra_content: None,
    }
}

fn parse_usage(raw: &Value) -> Option<TokenUsage> {
    if !raw.is_object() {
        return None;
    }
    let input = raw["input_tokens"].as_u64().unwrap_or(0);
    let output = raw["output_tokens"].as_u64().unwrap_or(0);
    let cached = raw["input_tokens_details"]["cached_tokens"]
        .as_u64()
        .unwrap_or(0);
    let total = raw["total_tokens"].as_u64().unwrap_or(0);
    if input == 0 && output == 0 && cached == 0 && total == 0 {
        return None;
    }
    Some(normalize_usage(input, cached, output, total))
}

fn failed_error(payload: &Value) -> HarnessError {
    let msg = payload["response"]["error"]["message"]
        .as_str()
        .or_else(|| payload["error"]["message"].as_str())
        .or_else(|| payload["message"].as_str())
        .unwrap_or("responses stream failed");
    HarnessError::Transient {
        status: None,
        message: msg.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ProviderConfig, WireApi};

    #[test]
    fn session_affinity_sets_header_and_cache_key() {
        let provider = ProviderConfig {
            base_url: "https://example.test/v1".into(),
            wire_api: WireApi::Responses,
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
        let body: Value =
            serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(body["prompt_cache_key"], "session-1");
    }
}
