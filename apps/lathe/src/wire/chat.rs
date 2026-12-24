use super::{SseFrame, WireRequest, endpoint};
use crate::types::{
    HarnessError, Message, Role, StopReason, StreamEvent, TokenUsage, ToolCall, ToolSpec,
    TurnReply, normalize_usage,
};
use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub fn parse_embedded_tool_call(raw: &str) -> Option<ToolCall> {
    let body = raw
        .trim()
        .strip_prefix("<gp_tool_call>")
        .and_then(|value| value.strip_suffix("</gp_tool_call>"))
        .unwrap_or(raw)
        .trim();
    let value = serde_json::from_str::<Value>(body).ok()?;
    let object = value.as_object()?;
    let name = object
        .get("name")
        .or_else(|| object.get("tool"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())?
        .to_string();
    let id = object
        .get("id")
        .or_else(|| object.get("call_id"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or("embedded_call")
        .to_string();
    let arguments = embedded_arguments(object);
    Some(ToolCall {
        id,
        name,
        arguments,
        extra_content: object.get("extra_content").cloned(),
    })
}

pub fn extract_embedded_tool_calls(text: &str) -> (String, Vec<ToolCall>) {
    const OPEN: &str = "<gp_tool_call>";
    const CLOSE: &str = "</gp_tool_call>";
    let mut clean = String::with_capacity(text.len());
    let mut calls = Vec::new();
    let mut cursor = 0;
    while let Some(open_offset) = text[cursor..].find(OPEN) {
        let open = cursor + open_offset;
        clean.push_str(&text[cursor..open]);
        let content_start = open + OPEN.len();
        let Some(close_offset) = text[content_start..].find(CLOSE) else {
            clean.push_str(&text[open..]);
            cursor = text.len();
            break;
        };
        let close = content_start + close_offset + CLOSE.len();
        if let Some(mut call) = parse_embedded_tool_call(&text[open..close]) {
            if call.id == "embedded_call" {
                call.id = format!("embedded_call_{}", calls.len() + 1);
            }
            calls.push(call);
        } else {
            clean.push_str(&text[open..close]);
        }
        cursor = close;
    }
    if cursor < text.len() {
        clean.push_str(&text[cursor..]);
    }
    (clean.trim().to_string(), calls)
}

fn embedded_arguments(object: &serde_json::Map<String, Value>) -> Value {
    let nested = object.get("arguments").or_else(|| object.get("args"));
    if let Some(value) = nested {
        if let Some(text) = value.as_str() {
            if let Ok(parsed) = serde_json::from_str(text) {
                return parsed;
            }
        } else if value.is_object() && !value.as_object().is_some_and(serde_json::Map::is_empty) {
            return value.clone();
        }
    }
    let excluded: BTreeSet<&str> = [
        "name",
        "tool",
        "id",
        "type",
        "call_id",
        "arguments",
        "args",
        "extra_content",
    ]
    .into_iter()
    .collect();
    Value::Object(
        object
            .iter()
            .filter(|(key, _)| !excluded.contains(key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
    )
}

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
    let mut request = client.post(url).bearer_auth(&req.provider.api_key);
    if let Some(session) = req.session_id.filter(|value| !value.is_empty()) {
        request = request
            .header("x-session-id", session)
            .header("session_id", session);
        body["prompt_cache_key"] = json!(session);
        body["user"] = json!(session);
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
    if let Some(reasoning) = msg.reasoning.as_deref().filter(|value| !value.is_empty()) {
        item["reasoning_content"] = json!(reasoning);
    }
    item
}

fn encode_call(call: &ToolCall) -> Value {
    let mut item = json!({
        "id": call.id,
        "type": "function",
        "function": {
            "name": call.name,
            "arguments": call.arguments.to_string(),
        }
    });
    if let Some(extra) = &call.extra_content {
        item["extra_content"] = extra.clone();
    }
    item
}

#[derive(Default)]
struct PendingCall {
    id: String,
    name: String,
    args: String,
    extra_content: Option<Value>,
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
            let extra = item
                .get("extra_content")
                .or_else(|| item["function"].get("extra_content"))
                .filter(|value| !value.is_null());
            if let Some(extra) = extra {
                entry.extra_content = Some(extra.clone());
            }
        }
    }

    pub fn finish(self, emit: &mut impl FnMut(StreamEvent)) -> Result<TurnReply, HarnessError> {
        let mut text = self.text;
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
                extra_content: pending.extra_content,
            };
            emit(StreamEvent::ToolCall(call.clone()));
            tool_calls.push(call);
        }
        if tool_calls.is_empty() && text.contains("<gp_tool_call>") {
            let (clean, embedded) = extract_embedded_tool_calls(&text);
            text = clean;
            for call in embedded {
                emit(StreamEvent::ToolCall(call.clone()));
                tool_calls.push(call);
            }
        }
        let stop = if !tool_calls.is_empty() {
            StopReason::ToolUse
        } else {
            self.stop
        };
        emit(StreamEvent::Done(stop.clone()));
        Ok(TurnReply {
            text,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ProviderConfig, WireApi};

    fn build_request(session_id: Option<&str>) -> reqwest::Request {
        let provider = ProviderConfig {
            base_url: "https://example.test/v1".into(),
            wire_api: WireApi::Chat,
            api_key: "key".into(),
        };
        let messages = [crate::types::Message::user("hello")];
        super::request(
            &reqwest::Client::new(),
            &WireRequest {
                provider: &provider,
                model: "model",
                system: "",
                tools: &[],
                messages: &messages,
                max_tokens: 32,
                effort: None,
                session_id,
            },
        )
        .build()
        .unwrap()
    }

    #[test]
    fn embedded_tool_call_accepts_flat_arguments_and_tool_key() {
        let call = parse_embedded_tool_call(
            r#"<gp_tool_call>{"name":"bash","command":"pwd"}</gp_tool_call>"#,
        )
        .unwrap();
        assert_eq!(call.name, "bash");
        assert_eq!(call.arguments, json!({"command":"pwd"}));

        let call =
            parse_embedded_tool_call(r#"{"tool":"read_files","files":["Cargo.toml"]}"#).unwrap();
        assert_eq!(call.name, "read_files");
        assert_eq!(call.arguments, json!({"files":["Cargo.toml"]}));
    }

    #[test]
    fn embedded_tool_call_keeps_nested_arguments() {
        let call =
            parse_embedded_tool_call(r#"{"name":"bash","arguments":{"command":"ls"}}"#).unwrap();
        assert_eq!(call.arguments, json!({"command":"ls"}));
    }

    #[test]
    fn embedded_tool_calls_are_extracted_and_cleaned() {
        let (text, calls) = extract_embedded_tool_calls(
            "before <gp_tool_call>{\"name\":\"bash\",\"command\":\"pwd\"}</gp_tool_call> after",
        );
        assert_eq!(text, "before  after");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id, "embedded_call_1");
        assert_eq!(calls[0].name, "bash");
        assert_eq!(calls[0].arguments, json!({"command":"pwd"}));
    }

    #[test]
    fn chat_stream_turns_embedded_tool_call_text_into_a_call() {
        let mut state = State::default();
        state
            .push(SseFrame {
                event: None,
                data: json!({"choices":[{"delta":{"content":"<gp_tool_call>{\"name\":\"bash\",\"command\":\"pwd\"}</gp_tool_call>"}}]})
                .to_string(),
            })
            .unwrap();
        let mut events = Vec::new();
        let reply = state.finish(&mut |event| events.push(event)).unwrap();
        assert_eq!(reply.tool_calls.len(), 1);
        assert_eq!(reply.tool_calls[0].name, "bash");
        assert_eq!(reply.tool_calls[0].arguments, json!({"command":"pwd"}));
        assert_eq!(reply.text, "");
    }

    #[test]
    fn assistant_reasoning_and_tool_metadata_are_reencoded() {
        let message = Message::assistant(
            String::new(),
            Some("think".into()),
            vec![ToolCall {
                id: "call-1".into(),
                name: "bash".into(),
                arguments: json!({"command":"pwd"}),
                extra_content: Some(json!({"thought_signature":"sig"})),
            }],
        );
        let encoded = encode_assistant(&message);
        assert_eq!(encoded["reasoning_content"], "think");
        assert_eq!(
            encoded["tool_calls"][0]["extra_content"]["thought_signature"],
            "sig"
        );
    }

    #[test]
    fn session_affinity_is_emitted_only_for_non_empty_sessions() {
        let request = build_request(Some("session-1"));
        assert_eq!(request.headers()["x-session-id"], "session-1");
        assert_eq!(request.headers()["session_id"], "session-1");
        let body: Value =
            serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(body["prompt_cache_key"], "session-1");
        assert_eq!(body["user"], "session-1");

        let request = build_request(Some(""));
        assert!(!request.headers().contains_key("x-session-id"));
        let body: Value =
            serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
        assert!(body.get("prompt_cache_key").is_none());
        assert!(body.get("user").is_none());
    }
}
