use super::*;
use guard::Decision;
use worker::Worker;

fn name<'a>(method: &'a str, p: &'a Value) -> &'a str {
    if guard::is_forbidden_tool(method) {
        return method;
    }
    guard::blocked(p)
        .or_else(|| {
            [
                "/toolCall/toolName",
                "/toolCall/rawInput/toolName",
                "/toolCall/name",
                "/toolCall/title",
                "/tool/name",
                "/tool",
                "/toolName",
                "/name",
                "/item/name",
                "/command",
            ]
            .iter()
            .find_map(|key| p.pointer(key)?.as_str())
        })
        .unwrap_or(method)
}

fn selection(params: &Value, approved: bool) -> Value {
    let kinds = if approved {
        ["allow_once", "allow_always"]
    } else {
        ["reject_once", "reject_always"]
    };
    if let Some(options) = params["options"].as_array() {
        for kind in kinds {
            if let Some(option) = options
                .iter()
                .find(|v| v["kind"] == kind && v["optionId"].is_string())
            {
                return json!({"outcome":{"outcome":"selected","optionId":option["optionId"]}});
            }
        }
    }
    json!({"outcome":{"outcome":"cancelled"}})
}

fn permissions(params: &Value, approved: bool) -> Value {
    let granted = if approved && params["permissions"].is_object() {
        params["permissions"].clone()
    } else {
        json!({})
    };
    json!({"permissions":granted,"scope":"turn"})
}

fn review(approved: bool) -> Value {
    let decision = if approved {
        json!("approved")
    } else {
        json!({"denied":{"rejection":"blocked"}})
    };
    json!({"decision":decision})
}

impl Worker {
    fn answer(&self, frame: &Value, approved: bool) -> Result<()> {
        let method = frame["method"].as_str().unwrap_or_default();
        let params = &frame["params"];
        let result = match method {
            "session/request_permission" => selection(params, approved),
            "item/tool/requestUserInput" => json!({"answers": {}}),
            "mcpServer/elicitation/request" => json!({"action": "decline"}),
            "item/permissions/requestApproval" => permissions(params, approved),
            "applyPatchApproval" | "execCommandApproval" => review(approved),
            "item/tool/call" => {
                json!({"success":false,"contentItems":[{"type":"inputText","text":"Tool unavailable"}]})
            }
            "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                json!({"decision":if approved{"accept"}else{"decline"}})
            }
            m if m.ends_with("requestApproval") => {
                json!({"decision":if approved{"accept"}else{"decline"}})
            }
            _ => {
                let title = format!("unsupported server request: {method}");
                self.tool(&json!({"type":"error","name":"request","title":title}));
                return self.rpc.fail(&frame["id"], -32601, title);
            }
        };
        self.rpc.reply(&frame["id"], result)
    }

    fn stale_gate(&self, params: &Value) -> bool {
        if self.deadline.is_some() {
            return true;
        }
        if self.session.is_empty() {
            return false;
        }
        let target = params["sessionId"]
            .as_str()
            .or(params["threadId"].as_str())
            .or(params["conversationId"].as_str());
        target.is_some_and(|id| id != self.session)
    }

    pub fn gate(&mut self, frame: Value) -> Result<()> {
        let method = frame["method"].as_str().unwrap_or_default();
        let p = &frame["params"];
        let tool = name(method, p).to_string();
        if guard::evaluate_permission(&tool, p) == Decision::Deny {
            let lease_id = self.spec.lease_id;
            self.emit(RuntimeEvent::DelegationBlocked { lease_id, tool });
            return self.answer(&frame, false);
        }
        self.answer(&frame, !self.stale_gate(p))
    }
}
