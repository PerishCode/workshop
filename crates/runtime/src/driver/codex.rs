use crate::driver::agy;
use crate::worker::Worker;
use crate::{CodexConfig, Result, TurnState, client};
use serde_json::{Value, json};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};
use std::{fs, path::Path};
use std::{io, path::PathBuf};
use tokio::process::Command;

const DISABLED: [&str; 18] = [
    "agents.enabled=false",
    "features.multi_agent=false",
    "features.multi_agent_v2=false",
    "features.default_mode_request_user_input=false",
    "features.tool_call_mcp_elicitation=false",
    "features.auth_elicitation=false",
    "features.agent_message_board=false",
    "features.agent_message_board_mcp=false",
    "features.wake_on_agent_messages=false",
    "features.goals=false",
    "features.apps=false",
    "features.tool_suggest=false",
    "features.sleep_tool=false",
    "features.plugins=false",
    "features.remote_plugin=false",
    "features.plugin_sharing=false",
    "features.skill_mcp_dependency_install=false",
    "skills.bundled.enabled=false",
];

fn prepare_home(home: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);
    builder.create(home)?;
    #[cfg(unix)]
    fs::set_permissions(home, fs::Permissions::from_mode(0o700))?;
    #[cfg(unix)]
    if let Some(host) = std::env::var_os("HOME").map(PathBuf::from) {
        let source = host.join(".codex/skills");
        let target = home.join("skills");
        if source.exists() && target.symlink_metadata().is_err() {
            symlink(&source, &target)?;
        }
    }
    Ok(())
}

pub fn command(config: &CodexConfig) -> Result<Command> {
    let mut command = Command::new(&config.binary);
    command.args(["app-server", "--stdio"]);
    for flag in DISABLED {
        command.args(["-c", flag]);
    }
    if let Some(effort) = config.effort {
        command
            .arg("-c")
            .arg(format!("model_reasoning_effort={}", json!(effort)));
    }
    if let Some(provider) = &config.provider {
        prepare_home(&provider.home_dir)?;
        let flags = [
            "model_provider=\"workshop\"".to_string(),
            "model_providers.workshop.name=\"workshop\"".to_string(),
            format!(
                "model_providers.workshop.base_url={}",
                serde_json::to_string(&provider.base_url).map_err(io::Error::other)?
            ),
            format!(
                "model_providers.workshop.wire_api={}",
                serde_json::to_string(provider.wire_api.slug()).map_err(io::Error::other)?
            ),
            "model_providers.workshop.env_key=\"WORKSHOP_CODEX_API_KEY\"".to_string(),
            "model_providers.workshop.requires_openai_auth=false".to_string(),
        ];
        for flag in flags {
            command.args(["-c", &flag]);
        }
    }
    Ok(command)
}

impl Worker {
    pub async fn codex(&mut self) -> Result<String> {
        self.call(
            "initialize",
            json!({"clientInfo":client(),"capabilities":null}),
        )
        .await?;
        self.rpc.notify("initialized", json!({}))?;
        let spec = self.spec.clone();
        let params = json!({
            "cwd":spec.cwd,
            "model":spec.model,
            "developerInstructions":spec.context_prompt(),
            "approvalPolicy":"never",
            "sandbox":"danger-full-access"
        });
        let result = if let Some(id) = &spec.thread_ref {
            self.call(
                "thread/resume",
                json!({"threadId":id,"cwd":spec.cwd,"model":spec.model,"excludeTurns":true}),
            )
            .await?
        } else if let Some(source) = spec.fork_from_thread.as_deref().filter(|s| !s.is_empty()) {
            self.fork_or_start(source, &spec, params).await?
        } else {
            self.call("thread/start", params).await?
        };
        result["thread"]["id"]
            .as_str()
            .map(String::from)
            .ok_or_else(|| io::Error::other("missing thread id"))
    }

    async fn fork_or_start(
        &mut self,
        source: &str,
        spec: &crate::SpawnSpec,
        params: Value,
    ) -> Result<Value> {
        let fork_params = json!({
            "threadId": source,
            "cwd": spec.cwd,
            "model": spec.model,
            "developerInstructions": spec.context_prompt(),
            "approvalPolicy": "never",
            "sandbox": "danger-full-access"
        });
        if let Ok(value) = self.call("thread/fork", fork_params).await
            && value["thread"]["id"]
                .as_str()
                .is_some_and(|id| !id.is_empty() && id != source)
        {
            return Ok(value);
        }
        self.call("thread/start", params).await
    }

    pub fn deliver(&mut self, text: String) -> Result<()> {
        let input = json!([{"type":"text","text":text,"text_elements":[]}]);
        if self.active.is_none() {
            let params = json!({"threadId":self.session,"input":input});
            self.active = Some(self.rpc.request("turn/start", params)?);
            return Ok(());
        }
        let Some(turn) = &self.turn else {
            self.queue.push(text);
            return Ok(());
        };
        let params = json!({"threadId":self.session,"expectedTurnId":turn,"input":input});
        let id = self.rpc.request("turn/steer", params)?;
        self.steers.insert(id);
        self.pending_steers.insert(id, text);
        self.retry_steers.insert(id);
        self.message_done = true;
        Ok(())
    }

    pub fn started(&mut self, turn: &Value) -> Result<()> {
        if self.turn.is_some() || self.active.is_none() {
            return Ok(());
        }
        let Some(id) = turn["id"].as_str() else {
            return Ok(());
        };
        self.turn = Some(id.into());
        self.state(TurnState::Started);
        if self.deadline.is_some() {
            return self.interrupt();
        }
        for text in std::mem::take(&mut self.queue) {
            self.deliver(text)?;
        }
        Ok(())
    }

    pub fn interrupt(&mut self) -> Result<()> {
        if let Some(id) = &self.turn {
            self.rpc.request(
                "turn/interrupt",
                json!({"threadId":self.session,"turnId":id}),
            )?;
        }
        Ok(())
    }

    fn completed(&mut self, turn: &Value) {
        let state = match turn["status"].as_str() {
            Some("interrupted" | "cancelled" | "canceled") => TurnState::Cancelled,
            Some("failed") => self.failed(&turn["error"]),
            _ => TurnState::Completed,
        };
        self.finish(state);
    }

    fn failed(&self, error: &Value) -> TurnState {
        let state = agy::failure(error, None);
        if state != TurnState::Failed {
            return state;
        }
        self.error
            .as_ref()
            .map(|cached| agy::failure(cached, None))
            .unwrap_or(state)
    }

    fn notice(&mut self, p: &Value) -> Result<()> {
        let error = &p["error"];
        self.error = Some(error.clone());
        let title = detail(error);
        if !p["willRetry"].as_bool().unwrap_or(false) {
            self.tool(&json!({"type":"error","name":"error","title":title}));
            return Ok(());
        }
        self.retries += 1;
        let text = format!("{title} (retry {})", self.retries);
        self.tool(&json!({"type":"error","name":"retry","title":text}));
        if self.retries < self.max_retries {
            return Ok(());
        }
        let state = if agy::failure(error, None) == TurnState::Limited || overloaded(&title) {
            TurnState::Limited
        } else {
            TurnState::Failed
        };
        let text = format!(
            "codex retry circuit-breaker tripped after {} consecutive retries ({title})",
            self.retries
        );
        self.tool(&json!({"type":"error","name":"error","title":text}));
        self.finish(state);
        Err(io::Error::other("codex retry circuit-breaker tripped"))
    }

    fn warning(&self, p: &Value) {
        if let Some(msg) = p["message"].as_str().filter(|s| !s.is_empty()) {
            self.tool(&json!({"type":"warning","name":"warning","title":msg}));
        }
    }

    fn rerouted(&self, p: &Value) {
        let (Some(from), Some(to)) = (p["fromModel"].as_str(), p["toModel"].as_str()) else {
            return;
        };
        let title = format!("{from} -> {to}");
        self.tool(&json!({"type":"warning","name":"reroute","title":title}));
    }

    fn item(&mut self, item: &Value, completed: bool) {
        self.retries = 0;
        if item["type"].as_str() == Some("agentMessage") {
            if completed && self.streaming {
                self.message_done = true;
            }
            return;
        }
        self.tool_once(item["id"].as_str(), item);
        if completed {
            let name = item["name"]
                .as_str()
                .or_else(|| item["tool"].as_str())
                .or_else(|| item["type"].as_str())
                .unwrap_or("tool");
            let bytes = crate::stream::value_bytes(item);
            self.tool_output(item["id"].as_str(), name, bytes);
        }
    }

    pub fn notification(&mut self, method: &str, p: &Value) -> Result<()> {
        if p["threadId"].as_str().is_some_and(|id| id != self.session) {
            return Ok(());
        }
        let turn = &p["turn"];
        if let Some(id) = turn["id"].as_str().or(p["turnId"].as_str())
            && self.turn.as_deref().is_some_and(|current| current != id)
        {
            return Ok(());
        }
        match method {
            "turn/started" => self.started(turn)?,
            "item/agentMessage/delta" => {
                self.retries = 0;
                self.delta(&p["delta"]);
            }
            "item/started" => self.item(&p["item"], false),
            "item/completed" => self.item(&p["item"], true),
            "thread/tokenUsage/updated" => self.usage(&p["tokenUsage"]),
            "error" => self.notice(p)?,
            "warning" => self.warning(p),
            "model/rerouted" => self.rerouted(p),
            "turn/completed" if self.active.is_some() => {
                self.retries = 0;
                self.completed(turn);
            }
            _ => {}
        }
        Ok(())
    }
}

fn overloaded(text: &str) -> bool {
    text.to_ascii_lowercase().contains("overloaded")
}

fn detail(error: &Value) -> String {
    let message = error["message"].as_str().unwrap_or("codex error");
    let info = &error["codexErrorInfo"];
    let code = info
        .as_str()
        .map(str::to_string)
        .or_else(|| info.as_object().and_then(|map| map.keys().next().cloned()));
    match code {
        Some(tag) if !tag.is_empty() => format!("[{tag}] {message}"),
        _ => message.to_string(),
    }
}
