use crate::guard;
use crate::worker::Worker;
use crate::{Adapter, AgentId, AgyConfig, Effort, Result, TurnState, client};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use std::{io, path::PathBuf};
use tokio::process::Command;

pub struct Managed(pub PathBuf);

impl Managed {
    pub fn launch(config: &AgyConfig, agent_id: AgentId) -> Result<(Command, Self)> {
        let dir = Self(
            guard::prepare_agy_dir(&config.base_dir, agent_id, &config.workshop_bin)?
                .canonicalize()?,
        );
        let mut command = Command::new(&config.binary);
        command
            .args(["acp", "--stdio", "--gemini-dir"])
            .arg(&dir.0)
            .arg("--log-file")
            .arg(dir.log())
            .arg("--include-default-customizations=false")
            .arg("--dangerously-skip-permissions");
        Ok((command, dir))
    }

    pub fn log(&self) -> PathBuf {
        self.0.join("agy.log")
    }
    pub fn offset(&self) -> u64 {
        fs::metadata(self.log()).map_or(0, |m| m.len())
    }
}

fn limited(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "quota exhausted",
        "quota exceeded",
        "quota_exhausted",
        "quotaexceeded",
        "exceeded your current quota",
        "quota has been exhausted",
        "quota limit",
        "resource_exhausted",
        "resource exhausted",
        "ratelimitexceeded",
        "rate limit",
        "rate_limit_exceeded",
        "usage_limit_reached",
        "usagelimitexceeded",
        "usage_limit_exceeded",
        "sessionbudgetexceeded",
        "spendlimitexceeded",
        "policycapacityunavailable",
        "http 429",
        "status 429",
        "429 too many requests",
    ]
    .iter()
    .any(|key| lower.contains(key))
}

pub fn failure(error: &Value, log: Option<(&Path, u64)>) -> TurnState {
    if error["code"] == 429 || limited(&error.to_string()) {
        return TurnState::Limited;
    }
    if let Some((path, offset)) = log
        && let Ok(mut file) = fs::File::open(path)
    {
        let mut bytes = Vec::new();
        let start = file
            .metadata()
            .map_or(offset, |m| offset.max(m.len().saturating_sub(65536)));
        if file.seek(SeekFrom::Start(start)).is_ok()
            && file.take(65536).read_to_end(&mut bytes).is_ok()
            && limited(&String::from_utf8_lossy(&bytes))
        {
            return TurnState::Limited;
        }
    }
    TurnState::Failed
}

fn resolve_model(model: &str, effort: Option<Effort>) -> String {
    let Some(effort) = effort else {
        return model.to_string();
    };
    let suffixed = ["-low", "-medium", "-high", "-xhigh"]
        .iter()
        .any(|tail| model.ends_with(tail));
    let family = model.starts_with("gemini-") && !model.starts_with("gemini-pro-orchestrator");
    if suffixed || !family {
        return model.to_string();
    }
    format!("{model}-{}", effort.slug())
}

impl Worker {
    pub async fn agy(&mut self) -> Result<String> {
        self.call(
            "initialize",
            json!({"protocolVersion":1,"clientCapabilities":{},"clientInfo":client()}),
        )
        .await?;
        let spec = &self.spec;
        let session = if let Some(id) = spec.thread_ref.clone() {
            self.call(
                "session/load",
                json!({"sessionId":id,"cwd":spec.cwd,"mcpServers":[]}),
            )
            .await?;
            id
        } else {
            let params = json!({
                "cwd":spec.cwd,
                "mcpServers":[],
                "_meta":{"antigravity":{"systemPrompt":{"append":spec.context_prompt()}}}
            });
            let result = self.call("session/new", params).await?;
            result["sessionId"]
                .as_str()
                .ok_or_else(|| io::Error::other("missing session id"))?
                .into()
        };
        let effort = match &self.spec.adapter {
            Adapter::Antigravity(config) => config.effort,
            Adapter::Codex(_) => None,
            Adapter::Pi(_) => None,
        };
        let model_id = resolve_model(&self.spec.model, effort);
        self.call(
            "session/set_model",
            json!({"sessionId":session,"modelId":model_id}),
        )
        .await?;
        Ok(session)
    }

    pub fn handoff(&mut self, text: String) -> Result<()> {
        self.offset = self.managed.as_ref().unwrap().offset();
        let id = self.rpc.request(
            "session/prompt",
            json!({"sessionId":self.session,"prompt":[{"type":"text","text":text}]}),
        )?;
        let concurrent = self.active.is_some();
        self.pending_steers.insert(id, text);
        self.agy_in_flight.push_back(id);
        if concurrent {
            self.retry_steers.insert(id);
            self.streaming = false;
        } else {
            self.active = Some(id);
            self.state(TurnState::Started);
        }
        Ok(())
    }

    pub fn failure(&self, error: &Value) -> TurnState {
        failure(
            error,
            self.managed
                .as_ref()
                .map(|dir| dir.log())
                .as_deref()
                .map(|p| (p, self.offset)),
        )
    }

    fn emit_content(&mut self, content: &Value) {
        if let Some(parts) = content.as_array() {
            for part in parts {
                self.delta(&part["text"]);
            }
        } else if content.is_string() {
            self.delta(content);
        } else {
            self.delta(&content["text"]);
        }
    }

    fn emit_tool(&mut self, update: &Value) {
        let id = update["toolCallId"]
            .as_str()
            .or_else(|| update["id"].as_str());
        self.tool_once(id, update);
        let bytes = crate::stream::value_bytes(&update["rawOutput"])
            .max(crate::stream::value_bytes(&update["output"]))
            .max(crate::stream::value_bytes(&update["content"]));
        if bytes > 0 {
            let name = update["name"]
                .as_str()
                .or_else(|| update["tool"].as_str())
                .or_else(|| update["title"].as_str())
                .unwrap_or("tool");
            self.tool_output(id, name, bytes);
        }
    }

    pub fn update(&mut self, params: &Value) {
        if params["sessionId"]
            .as_str()
            .is_some_and(|id| id != self.session)
        {
            return;
        }
        let update = &params["update"];
        match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk" | "agent_message") => self.emit_content(&update["content"]),
            Some("tool_call" | "tool_call_update") => self.emit_tool(update),
            Some("usage_update") => self.usage(update),
            _ => {}
        }
        self.usage(&update["usage"]);
        self.usage(&update["_meta"]["usage"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_suffix_normalization() {
        assert_eq!(
            resolve_model("gemini-4-neon", Some(Effort::High)),
            "gemini-4-neon-high"
        );
        assert_eq!(
            resolve_model("gemini-helium", Some(Effort::XHigh)),
            "gemini-helium-xhigh"
        );
        assert_eq!(
            resolve_model("gemini-4-neon-high", Some(Effort::Low)),
            "gemini-4-neon-high"
        );
        assert_eq!(
            resolve_model("gemini-helium", Some(Effort::High)),
            "gemini-helium-high"
        );
        assert_eq!(
            resolve_model("gemini-helium", Some(Effort::XHigh)),
            "gemini-helium-xhigh"
        );
        assert_eq!(
            resolve_model("gemini-helium-medium", Some(Effort::Low)),
            "gemini-helium-medium"
        );
        assert_eq!(
            resolve_model("gemini-pro-orchestrator-neon", Some(Effort::High)),
            "gemini-pro-orchestrator-neon"
        );
        assert_eq!(resolve_model("mock", Some(Effort::High)), "mock");
        assert_eq!(
            resolve_model("claude-sonnet", Some(Effort::High)),
            "claude-sonnet"
        );
    }
}
