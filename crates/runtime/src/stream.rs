use super::*;
use worker::Worker;

impl Worker {
    pub fn emit(&self, event: RuntimeEvent) {
        let _ = self.events.send(event);
    }

    pub fn state(&self, state: TurnState) {
        self.emit(RuntimeEvent::TurnState {
            agent_id: self.spec.agent_id,
            lease_id: self.spec.lease_id,
            state,
        })
    }

    pub fn delta(&mut self, value: &Value) {
        if let Some(text) = value.as_str() {
            if text.is_empty() {
                return;
            }
            self.rpc.activity.pulse();
            let lease_id = self.spec.lease_id;
            if !self.streaming {
                self.streaming = true;
                self.state(TurnState::Streaming);
            }
            let delta = if self.message_done {
                self.message_done = false;
                format!("\n\n{text}")
            } else {
                text.into()
            };
            self.emit(RuntimeEvent::Delta { lease_id, delta });
        }
    }

    pub fn tool(&self, item: &Value) {
        self.emit(RuntimeEvent::Tool {
            lease_id: self.spec.lease_id,
            item: item.clone(),
        })
    }

    pub fn tool_once(&mut self, id: Option<&str>, item: &Value) {
        if let Some(key) = id
            && !key.is_empty()
            && !self.seen_tools.insert(key.to_string())
        {
            return;
        }
        self.tool(item);
    }

    pub fn tool_output(&mut self, id: Option<&str>, tool: &str, bytes: u64) {
        if bytes == 0 {
            return;
        }
        if let Some(key) = id
            && !key.is_empty()
            && !self.seen_outputs.insert(key.to_string())
        {
            return;
        }
        self.emit(RuntimeEvent::ToolOutput {
            lease_id: self.spec.lease_id,
            tool: tool.to_string(),
            stdout_bytes: bytes,
        });
    }
}

pub(crate) fn value_bytes(value: &Value) -> u64 {
    if let Some(text) = value.as_str() {
        return text.len() as u64;
    }
    if let Some(items) = value.as_array() {
        return items.iter().fold(0u64, |acc, item| {
            let len = item["text"]
                .as_str()
                .or_else(|| item["content"]["text"].as_str())
                .map(|s| s.len() as u64)
                .unwrap_or_default();
            acc.saturating_add(len)
        });
    }
    let Some(map) = value.as_object() else {
        return 0;
    };
    ["aggregatedOutput", "stdout", "output"]
        .iter()
        .filter_map(|key| map.get(*key))
        .map(value_bytes)
        .find(|&len| len > 0)
        .or_else(|| map.get("content").map(value_bytes))
        .unwrap_or(0)
}

fn first_u64(value: &Value, keys: &[&str]) -> u64 {
    keys.iter()
        .find_map(|key| value[key].as_u64())
        .unwrap_or_default()
}

fn resolve_context_used(value: &Value, source: &Value) -> u64 {
    let last = &value["last"];
    if last.is_object() {
        let last_ctx = first_u64(
            last,
            &[
                "used",
                "contextUsed",
                "context_used",
                "totalTokens",
                "total_tokens",
                "inputTokens",
                "input_tokens",
            ],
        );
        if last_ctx > 0 {
            return last_ctx;
        }
    }
    first_u64(source, &["used", "contextUsed", "context_used"])
}

fn resolve_pi_context(value: &Value, step_input: u64) -> u64 {
    let explicit = first_u64(value, &["used", "contextUsed", "context_used"]);
    if explicit > 0 {
        return explicit;
    }
    if step_input > 0 {
        return step_input;
    }
    first_u64(value, &["totalTokens", "total_tokens"])
}

impl Worker {
    pub(crate) fn pi_usage(&mut self, value: &Value) {
        let count = |keys: &[&str]| first_u64(value, keys);
        let raw_input = count(&["inputTokens", "input_tokens", "input"]);
        let output = count(&["outputTokens", "output_tokens", "output"]);
        let cached = count(&[
            "cachedInputTokens",
            "cached_input_tokens",
            "cacheRead",
            "cached",
        ]);
        let raw_total = count(&["totalTokens", "total_tokens", "total"]);
        let step_input = if raw_input.saturating_add(cached) <= raw_total || cached > 0 {
            raw_input.saturating_add(cached)
        } else {
            raw_input
        };
        let step_total = raw_total.max(step_input.saturating_add(output));
        let step_ctx = resolve_pi_context(value, step_input);
        let context_limit = count(&[
            "contextWindow",
            "context_window",
            "modelContextWindow",
            "model_context_window",
        ]);
        self.pi_usage.input = self.pi_usage.input.saturating_add(step_input);
        self.pi_usage.cached = self.pi_usage.cached.saturating_add(cached);
        self.pi_usage.output = self.pi_usage.output.saturating_add(output);
        self.pi_usage.total = self.pi_usage.total.saturating_add(step_total);
        if step_ctx > 0 {
            self.pi_usage.context_used = step_ctx;
        }
        self.pi_usage.context_limit = self
            .pi_usage
            .context_limit
            .max(context_limit)
            .max(self.context_limit);
        self.usage(&json!({
            "inputTokens": self.pi_usage.input,
            "cachedInputTokens": self.pi_usage.cached,
            "outputTokens": self.pi_usage.output,
            "totalTokens": self.pi_usage.total,
            "contextUsed": self.pi_usage.context_used,
            "contextWindow": self.pi_usage.context_limit,
        }));
    }

    pub fn usage(&self, value: &Value) {
        let source = if value["total"].is_object() {
            &value["total"]
        } else {
            value
        };
        let count = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| source[key].as_u64())
                .unwrap_or_default()
        };
        let raw_input = count(&["inputTokens", "input_tokens", "promptTokenCount", "input"]);
        let output = count(&[
            "outputTokens",
            "output_tokens",
            "candidatesTokenCount",
            "output",
        ]);
        let cached = count(&[
            "cachedInputTokens",
            "cached_input_tokens",
            "cachedReadTokens",
            "cacheRead",
            "cachedContentTokenCount",
            "cached",
        ]);
        let raw_total = count(&[
            "totalTokens",
            "total_tokens",
            "totalTokenCount",
            "total",
            "used",
        ]);
        let context_used = resolve_context_used(value, source);
        let fallback_limit = count(&[
            "size",
            "contextWindow",
            "context_window",
            "modelContextWindow",
            "model_context_window",
        ]);
        let context_limit = value["modelContextWindow"]
            .as_u64()
            .or_else(|| value["model_context_window"].as_u64())
            .unwrap_or(fallback_limit);
        let input = if self.managed.is_some()
            && cached > 0
            && (raw_total == 0
                || raw_total >= raw_input.saturating_add(cached).saturating_add(output))
        {
            raw_input.saturating_add(cached)
        } else {
            raw_input
        };
        let total = raw_total.max(input.saturating_add(output));
        if total == 0 && cached == 0 && context_used == 0 {
            return;
        }
        let usage = TokenUsage {
            input,
            output,
            cached,
            total,
            context_used,
            context_limit,
        };
        self.emit(RuntimeEvent::Usage {
            lease_id: self.spec.lease_id,
            usage,
        });
    }

    fn handle_notification(&mut self, method: &str, params: &Value) -> Result<()> {
        if self.managed.is_none() {
            return self.notification(method, params);
        }
        if method == "session/update" {
            self.update(params);
        }
        Ok(())
    }

    fn recover_prompt(&mut self, text: String, retry: bool, error: &Value) -> Result<()> {
        if retry {
            self.defer_prompt(text);
        }
        if self.active.is_none() {
            self.start_deferred()?;
        } else if self.managed.is_some() && self.pending_steers.is_empty() {
            self.finish(self.failure(error));
        }
        Ok(())
    }

    fn finish_agy_response(&mut self, frame: &Value) {
        self.usage(&frame["result"]["usage"]);
        self.usage(&frame["result"]["_meta"]["usage"]);
        let Some(next) = self.agy_in_flight.front().copied() else {
            let state = match frame["result"]["stopReason"].as_str() {
                Some("cancelled" | "canceled") => TurnState::Cancelled,
                Some("error" | "failed") => self.failure(&frame["result"]),
                _ if self.deadline.is_some() => TurnState::Cancelled,
                _ => TurnState::Completed,
            };
            self.finish(state);
            return;
        };
        self.message_done = true;
        self.active = Some(next);
    }

    fn handle_response(&mut self, id: u64, frame: &Value) -> Result<()> {
        if let Some(text) = self.pending_steers.remove(&id) {
            self.agy_in_flight.retain(|value| *value != id);
            let retry = self.retry_steers.remove(&id);
            if !frame["error"].is_null() {
                self.recover_prompt(text, retry, &frame["error"])?;
                return Ok(());
            }
            if self.managed.is_some() {
                self.finish_agy_response(frame);
            }
            return Ok(());
        }
        if self.steers.remove(&id) {
            if !frame["error"].is_null() {
                return Ok(());
            }
            return Ok(());
        }
        if self.active != Some(id) {
            return Ok(());
        }
        if !frame["error"].is_null() {
            let state = self.failure(&frame["error"]);
            self.finish(state);
            return Ok(());
        }
        let result = &frame["result"];
        if self.managed.is_none() {
            return self.started(&result["turn"]);
        }
        self.usage(&result["usage"]);
        self.usage(&result["_meta"]["usage"]);
        let state = match result["stopReason"].as_str() {
            Some("cancelled" | "canceled") => TurnState::Cancelled,
            Some("error" | "failed") => self.failure(result),
            _ if self.failure(result) == TurnState::Limited => TurnState::Limited,
            _ => TurnState::Completed,
        };
        self.finish(state);
        Ok(())
    }

    pub fn frame(&mut self, frame: Value) -> Result<()> {
        if self.spec.kind() == HarnessKind::Pi {
            return self.pi_frame(&frame);
        }
        if let Some(method) = frame["method"].as_str() {
            if frame.get("id").is_some_and(|id| !id.is_null()) {
                return self.gate(frame);
            }
            return self.handle_notification(method, &frame["params"]);
        }
        if let Some(id) = frame["id"].as_u64() {
            return self.handle_response(id, &frame);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_used_prefers_last_call_over_cumulative_total() {
        let codex = json!({
            "total": { "inputTokens": 480_000, "outputTokens": 20_000, "totalTokens": 500_000, "used": 500_000 },
            "last": { "inputTokens": 58_000, "outputTokens": 1_200, "totalTokens": 59_200 },
            "modelContextWindow": 200_000,
        });
        assert_eq!(resolve_context_used(&codex, &codex["total"]), 59_200);

        let last_explicit = json!({
            "total": { "totalTokens": 600_000 },
            "last": { "used": 41_000, "totalTokens": 120_000 },
        });
        assert_eq!(
            resolve_context_used(&last_explicit, &last_explicit["total"]),
            41_000
        );

        let last_input = json!({
            "total": { "totalTokens": 400_000 },
            "last": { "inputTokens": 44_500, "outputTokens": 500 },
        });
        assert_eq!(
            resolve_context_used(&last_input, &last_input["total"]),
            44_500
        );

        let agy_update =
            json!({ "sessionUpdate": "usage_update", "used": 62_000, "size": 1_048_576 });
        assert_eq!(resolve_context_used(&agy_update, &agy_update), 62_000);

        let agy_result =
            json!({ "inputTokens": 420_000, "outputTokens": 5_000, "totalTokens": 425_000 });
        assert_eq!(resolve_context_used(&agy_result, &agy_result), 0);
    }

    #[test]
    fn pi_context_uses_last_step_and_explicit_used() {
        let step1 = json!({ "input": 120_000, "output": 1_000, "totalTokens": 121_000 });
        assert_eq!(resolve_pi_context(&step1, 120_000), 120_000);

        let step2_compacted = json!({ "input": 35_000, "output": 400, "totalTokens": 35_400 });
        assert_eq!(resolve_pi_context(&step2_compacted, 35_000), 35_000);

        let cumulative_total = json!({ "used": 48_000, "input": 90_000, "totalTokens": 480_000 });
        assert_eq!(resolve_pi_context(&cumulative_total, 90_000), 48_000);

        let only_total = json!({ "totalTokens": 27_500 });
        assert_eq!(resolve_pi_context(&only_total, 0), 27_500);
    }
}
