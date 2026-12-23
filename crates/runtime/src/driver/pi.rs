use crate::driver::agy;
use crate::supervisor::{Action, Reply, closed};
use crate::worker::Worker;
use crate::{PiConfig, Result, SpawnSpec, TurnState, WireApi};
use serde_json::{Value, json};
use std::io;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::process::Command;

fn startup_error() -> io::Error {
    io::Error::other("pi get_state failed")
}

fn startup_timeout() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "pi startup timed out")
}

fn session_id(frame: &Value, fallback: String) -> String {
    frame["data"]["sessionFile"]
        .as_str()
        .or(frame["data"]["sessionId"].as_str())
        .map(String::from)
        .unwrap_or(fallback)
}

fn context_limit(frame: &Value, spec: &SpawnSpec) -> u64 {
    frame["data"]["model"]["contextWindow"]
        .as_u64()
        .or_else(|| config_context_limit(spec))
        .unwrap_or_default()
}

fn update(worker: &mut Worker, frame: &Value) {
    let event = &frame["assistantMessageEvent"];
    if event["type"] == "text_delta" {
        worker.delta(&event["delta"]);
    }
    if event["type"] == "text_end" && worker.streaming {
        worker.message_done = true;
    }
}

fn mode(path: &Path, value: u32) -> Result<()> {
    #[cfg(unix)]
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(value))?;
    Ok(())
}

fn prepare(config: &PiConfig, spec: &SpawnSpec) -> Result<(PathBuf, PathBuf, PathBuf)> {
    let dir = config.base_dir.join(spec.agent_id.to_string());
    fs::create_dir_all(dir.join("sessions"))?;
    mode(&dir, 0o700)?;
    mode(&dir.join("sessions"), 0o700)?;
    let skills = dir.join("skills");
    if skills.symlink_metadata().is_err() {
        if let Some(home) = std::env::home_dir() {
            let source = home.join(".local/state/workshop/skills");
            if source.exists() {
                #[cfg(unix)]
                std::os::unix::fs::symlink(source, &skills)?;
            }
        }
    }
    let primer = dir.join("primer.md");
    fs::write(&primer, spec.context_prompt())?;
    mode(&primer, 0o600)?;
    let session = dir.join("sessions");
    Ok((dir, session, primer))
}

fn api_name(api: WireApi) -> &'static str {
    match api {
        WireApi::Chat => "openai-completions",
        WireApi::Responses => "openai-responses",
        WireApi::Anthropic => "anthropic-messages",
    }
}

pub fn command(config: &PiConfig, spec: &SpawnSpec) -> Result<Command> {
    let (dir, session, primer) = prepare(config, spec)?;
    let mut command = Command::new(&config.binary);
    command.args(["--mode", "rpc", "--agent-dir"]);
    command.arg(&dir).args(["--session-dir"]).arg(&session);
    command.args([
        "--no-extensions",
        "--no-mcp",
        "--tools",
        "read,bash,edit,write,grep,find,ls",
        "--append-system-prompt",
    ]);
    command.arg(primer);
    if let Some(effort) = config.effort {
        command.args(["--thinking", effort.slug()]);
    }
    if let Some(thread) = spec
        .thread_ref
        .as_deref()
        .filter(|r| Path::new(r).is_file())
    {
        command.arg("--session").arg(thread);
    } else if let Some(source) = spec
        .fork_from_thread
        .as_deref()
        .filter(|r| Path::new(r).is_file())
    {
        let forked = session.join("forked.jsonl");
        if Path::new(source) != forked {
            fs::copy(source, &forked)?;
            mode(&forked, 0o600)?;
        }
        command.arg("--session").arg(forked);
    }
    if let Some(provider) = &config.provider {
        let models = serde_json::json!({"providers":{"workshop":{"baseUrl":provider.base_url,"api":api_name(provider.wire_api),"apiKey":"$WORKSHOP_PI_API_KEY","models":[{"id":spec.model,"reasoning":config.effort.is_some(),"contextWindow":128000,"maxTokens":16384}]}}});
        let file = dir.join("models.json");
        fs::write(&file, serde_json::to_vec_pretty(&models)?)?;
        mode(&file, 0o600)?;
        command
            .args(["--provider", "workshop", "--model"])
            .arg(&spec.model);
    } else {
        let _ = fs::remove_file(dir.join("models.json"));
        command.arg("--model").arg(&spec.model);
    }
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_api_names() {
        assert_eq!(api_name(WireApi::Chat), "openai-completions");
        assert_eq!(api_name(WireApi::Responses), "openai-responses");
        assert_eq!(api_name(WireApi::Anthropic), "anthropic-messages");
    }

    #[test]
    fn extracts_tool_error_from_pi_result_content() {
        let item = json!({"type": "text", "text": "command exited with code 1"});
        let frame = json!({
            "type": "tool_execution_end",
            "toolCallId": "call_1",
            "toolName": "bash",
            "isError": true,
            "result": {"content": [item]}
        });
        assert_eq!(tool_error(&frame), "command exited with code 1");
        assert_eq!(tool_error(&json!({"error": "explicit"})), "explicit");
        assert_eq!(tool_error(&json!({})), "tool execution failed");
    }
}

enum StartupEvent {
    Frame(Value),
    Action(Option<(Action, Reply)>),
}

fn startup_frame(worker: &mut Worker, event: StartupEvent) -> Result<Option<Value>> {
    match event {
        StartupEvent::Frame(frame) => Ok(Some(frame)),
        StartupEvent::Action(message) => {
            worker.call_action(message)?;
            Ok(None)
        }
    }
}

impl Worker {
    pub async fn pi(&mut self) -> Result<String> {
        let id = self.rpc.next_id();
        self.rpc.send(json!({"id":id,"type":"get_state"}))?;
        loop {
            let event = tokio::select! {
                frame = self.rpc.output.recv() => StartupEvent::Frame(frame.ok_or_else(closed)?),
                message = self.inbox.recv() => StartupEvent::Action(message),
                _ = self.rpc.activity.idle(Duration::from_secs(60)) => return Err(startup_timeout()),
            };
            let Some(frame) = startup_frame(self, event)? else {
                continue;
            };
            if frame["type"] == "response"
                && frame["command"] == "get_state"
                && frame["success"] == false
            {
                return Err(startup_error());
            }
            if frame["type"] == "response" && frame["command"] == "get_state" {
                self.context_limit = context_limit(&frame, &self.spec);
                return Ok(session_id(&frame, self.spec.agent_id.to_string()));
            }
        }
    }

    pub fn pi_prompt(&mut self, text: String, steer: bool) -> Result<()> {
        let typ = if steer { "steer" } else { "prompt" };
        let id = self.rpc.next_id();
        if steer {
            self.pending_pi_steers.insert(id.clone(), text.clone());
        }
        self.rpc.send(json!({"id":id,"type":typ,"message":text}))
    }

    pub fn pi_cancel(&mut self) -> Result<()> {
        let a = self.rpc.next_id();
        let b = self.rpc.next_id();
        self.rpc.send(json!({"id":a,"type":"clear_queue"}))?;
        self.rpc.send(json!({"id":b,"type":"abort"}))
    }

    pub fn pi_frame(&mut self, frame: &Value) -> Result<()> {
        match frame["type"].as_str() {
            Some("agent_start") => { self.pi_usage = Default::default(); if self.turn.is_none() { self.turn = Some("pi".into()); self.state(TurnState::Started); } }
            Some("message_update") => update(self, frame),
            Some("turn_end") => message_end(self, frame),
            Some("tool_execution_start") => self.tool_once(frame["toolCallId"].as_str(), &json!({"id":frame["toolCallId"],"type":"tool","name":frame["toolName"],"arguments":frame["args"]})),
            Some("tool_execution_end") => tool_end(self, frame),
            Some("auto_retry_start") => {
                self.retries += 1;
                let title = retry_title(self.retries, frame["errorMessage"].as_str());
                self.tool(&json!({"type":"error","name":"retry","title":title}));
            }
            Some("auto_retry_end") if frame["success"] == false => retry_failed(self, frame),
            Some("agent_settled") => self.finish(if frame["aborted"] == true || self.deadline.is_some() { TurnState::Cancelled } else if self.error.is_some() { agy::failure(self.error.as_ref().unwrap(), None) } else { TurnState::Completed }),
            Some("response") => response(self, frame)?,
            _ => {}
        }
        Ok(())
    }
}

fn tool_end(worker: &mut Worker, frame: &Value) {
    let bytes = crate::stream::value_bytes(&frame["result"]);
    if bytes > 0 {
        let name = frame["toolName"].as_str().unwrap_or("tool");
        worker.tool_output(frame["toolCallId"].as_str(), name, bytes);
    }
    if frame["isError"].as_bool() == Some(true) {
        let title = tool_error(frame);
        worker.tool(&json!({"type":"error","name":"tool","title":title}));
    }
}

fn config_context_limit(spec: &SpawnSpec) -> Option<u64> {
    match &spec.adapter {
        crate::Adapter::Pi(config) if config.provider.is_some() => Some(128_000),
        _ => None,
    }
}

fn response(worker: &mut Worker, frame: &Value) -> Result<()> {
    let command = frame["command"].as_str().unwrap_or_default();
    if command == "steer" {
        let id = frame["id"].as_str();
        let text = id.and_then(|value| worker.pending_pi_steers.remove(value));
        if frame["success"] == false {
            let title = frame["error"].as_str().unwrap_or("pi steer failed");
            worker.tool(&json!({"type":"error","name":"steer","title":title}));
            if let Some(text) = text {
                worker.defer_prompt(text);
                worker.start_deferred()?;
            }
        }
        return Ok(());
    }
    if command != "prompt" {
        return Ok(());
    }
    if frame["success"] == false {
        worker.error = Some(frame.clone());
        worker.finish(agy::failure(frame, None));
        return Ok(());
    }
    match frame["data"]["disposition"].as_str() {
        Some("handled") => worker.finish(TurnState::Completed),
        Some("started") if worker.turn.is_none() => {
            worker.turn = Some("pi".into());
            worker.state(TurnState::Started);
        }
        _ => {}
    }
    Ok(())
}

fn clip(raw: &str, max: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= max {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max).collect();
    format!("{prefix}…")
}

fn tool_error(frame: &Value) -> String {
    if let Some(msg) = frame["error"].as_str().filter(|s| !s.trim().is_empty()) {
        return clip(msg, 240);
    }
    if let Some(items) = frame["result"]["content"].as_array() {
        let joined: Vec<&str> = items
            .iter()
            .filter_map(|item| item["text"].as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if !joined.is_empty() {
            return clip(&joined.join("\n"), 240);
        }
    }
    if let Some(msg) = frame["result"].as_str().filter(|s| !s.trim().is_empty()) {
        return clip(msg, 240);
    }
    "tool execution failed".into()
}

fn retry_title(count: u32, error: Option<&str>) -> String {
    match error.map(str::trim).filter(|s| !s.is_empty()) {
        Some(msg) => format!("retry {count}: {}", clip(msg, 180)),
        None => format!("retry {count}"),
    }
}

fn retry_failed(worker: &mut Worker, frame: &Value) {
    let error = frame["finalError"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("pi retry failed");
    worker.error = Some(json!({"message":error}));
    worker.tool(&json!({"type":"error","name":"error","title":error}));
}

fn message_end(worker: &mut Worker, frame: &Value) {
    let message = if frame["message"].is_object() {
        &frame["message"]
    } else {
        frame
    };
    if !message["usage"].is_null() {
        worker.pi_usage(&message["usage"]);
    }
    if message["stopReason"] == "error" {
        let error = message["errorMessage"]
            .as_str()
            .unwrap_or("pi message failed");
        worker.error = Some(json!({"message":error}));
        worker.tool(&json!({"type":"error","name":"error","title":error}));
    } else if message["role"] == "assistant" {
        worker.error = None;
    }
}
