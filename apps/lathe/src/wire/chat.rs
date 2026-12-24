use super::{SseFrame, WireRequest, endpoint};
use crate::types::{
    HarnessError, Message, Role, StopReason, StreamEvent, TokenUsage, ToolCall, ToolSpec,
    TurnReply, normalize_usage,
};
use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub fn request(client: &Client, req: &WireRequest<'_>) -> RequestBuilder {
    let url = endpoint(&req.provider.base_url, "/chat/completions");
    let mut body = json!({
        "model": req.model,
        "stream": true,
        "stream_options": { "include_usage": true },
        "messages": encode_messages(req.system, req.messages),
        "max_tokens": req.max_tokens,
    });
    if !req.tools.is_empty() {
        body["tools"] = encode_tools(req.tools);
    }
    if let Some(effort) = req.effort {
        body["reasoning_effort"] = json!(effort.slug());
    }
    client
        .post(url)
        .bearer_auth(&req.provider.api_key)
        .json(&body)
}

fn encode_tools(tools: &[ToolSpec]) -> Value {
    let items: Vec<Value> = tools.iter().map(encode_tool).collect();
    Value::Array(items)
}

fn encode_tool(t: &ToolSpec) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": t.name,
            "description": t.description,
            "parameters": t.parameters,
        }
    })
}

fn encode_messages(system: &str, messages: &[Message]) -> Value {
    let mut out = Vec::new();
    if !system.is_empty() {
        out.push(json!({ "role": "system", "content": system }));
    }
    for msg in messages {
        match msg.role {
            Role::User => out.push(json!({ "role": "user", "content": msg.text })),
            Role::Assistant => out.push(encode_assistant(msg)),
            Role::Tool => push_tool_result(&mut out, msg),
        }
    }
    Value::Array(out)
}

fn push_tool_result(out: &mut Vec<Value>, msg: &Message) {
    let Some(res) = &msg.tool_result else {
        return;
    };
    out.push(json!({
        "role": "tool",
        "tool_call_id": res.call_id,
        "content": res.content,
    }));
}

fn encode_assistant(msg: &Message) -> Value {
    let mut item = json!({ "role": "assistant" });
    if !msg.text.is_empty() {
        item["content"] = json!(msg.text);
    } else if msg.tool_calls.is_empty() {
        item["content"] = json!("");
    }
    if !msg.tool_calls.is_empty() {
        let calls: Vec<Value> = msg.tool_calls.iter().map(encode_call).collect();
        item["tool_calls"] = Value::Array(calls);
    }
    item
}

fn encode_call(call: &ToolCall) -> Value {
    json!({
        "id": call.id,
        "type": "function",
        "function": {
            "name": call.name,
            "arguments": call.arguments.to_string(),
        }
    })
}

#[derive(Default)]
struct PendingCall {
    id: String,
    name: String,
    args: String,
}

#[derive(Default)]
pub struct State {
    text: String,
    reasoning: String,
    calls: BTreeMap<usize, PendingCall>,
    usage: Option<TokenUsage>,
    stop: StopReason,
    done: bool,
}

impl State {
    pub fn push(&mut self, frame: SseFrame) -> Result<Vec<StreamEvent>, HarnessError> {
        let data = frame.data.trim();
        if data == "[DONE]" {
            self.done = true;
            return Ok(Vec::new());
        }
        let payload: Value = serde_json::from_str(data)
            .map_err(|err| HarnessError::Protocol(format!("chat sse json: {err}")))?;
        if let Some(err) = payload.get("error").filter(|v| !v.is_null()) {
            let msg = err["message"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| err.to_string());
            return Err(HarnessError::Transient {
                status: None,
                message: msg,
            });
        }
        let mut events = Vec::new();
        if let Some(usage) = parse_usage(&payload["usage"]) {
            self.usage = Some(usage.clone());
            events.push(StreamEvent::Usage(usage));
        }
        let Some(choice) = payload["choices"].get(0) else {
            return Ok(events);
        };
        let delta = &choice["delta"];
        if let Some(chunk) = delta["content"].as_str().filter(|s| !s.is_empty()) {
            self.text.push_str(chunk);
            events.push(StreamEvent::TextDelta(chunk.to_string()));
        }
        if let Some(chunk) = delta["reasoning_content"]
            .as_str()
            .filter(|s| !s.is_empty())
        {
            self.reasoning.push_str(chunk);
            events.push(StreamEvent::ReasoningDelta(chunk.to_string()));
        }
        self.merge_tool_deltas(&delta["tool_calls"]);
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.stop = map_stop(reason);
        }
        Ok(events)
    }

    fn merge_tool_deltas(&mut self, raw: &Value) {
        let Some(items) = raw.as_array() else {
            return;
        };
        for item in items {
            let idx = item["index"].as_u64().unwrap_or(0) as usize;
            let entry = self.calls.entry(idx).or_default();
            if let Some(id) = item["id"].as_str().filter(|s| !s.is_empty()) {
                entry.id = id.to_string();
            }
            if let Some(name) = item["function"]["name"].as_str() {
                entry.name.push_str(name);
            }
            if let Some(args) = item["function"]["arguments"].as_str() {
                entry.args.push_str(args);
            }
        }
    }

    pub fn finish(self, emit: &mut impl FnMut(StreamEvent)) -> Result<TurnReply, HarnessError> {
        let mut tool_calls = Vec::new();
        for (idx, pending) in self.calls {
            let id = if pending.id.is_empty() {
                format!("call_{idx}")
            } else {
                pending.id
            };
            let arguments = parse_args(&pending.args);
            let call = ToolCall {
                id,
                name: pending.name,
                arguments,
            };
            emit(StreamEvent::ToolCall(call.clone()));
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

fn parse_usage(raw: &Value) -> Option<TokenUsage> {
    if !raw.is_object() {
        return None;
    }
    let prompt = raw["prompt_tokens"].as_u64().unwrap_or(0);
    let completion = raw["completion_tokens"].as_u64().unwrap_or(0);
    let cached = raw["prompt_tokens_details"]["cached_tokens"]
        .as_u64()
        .or_else(|| raw["prompt_cache_hit_tokens"].as_u64())
        .unwrap_or(0);
    let total = raw["total_tokens"].as_u64().unwrap_or(0);
    if prompt == 0 && completion == 0 && cached == 0 && total == 0 {
        return None;
    }
    Some(normalize_usage(prompt, cached, completion, total))
}

fn parse_args(raw: &str) -> Value {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return json!({});
    }
    serde_json::from_str(trimmed).unwrap_or_else(|_| json!({ "raw": raw }))
}

fn map_stop(reason: &str) -> StopReason {
    match reason {
        "stop" => StopReason::EndTurn,
        "tool_calls" => StopReason::ToolUse,
        "length" => StopReason::MaxTokens,
        other => StopReason::Other(other.to_string()),
    }
}
