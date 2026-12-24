use crate::engine::Cancel;
use crate::session::store::{Entry, SessionStore};
use crate::session::{compact, prompt};
use crate::tools::registry::Registry;
use crate::types::{
    Config, EndState, HarnessError, HarnessEvent, Message, StreamEvent, TokenUsage, ToolCall,
};
use crate::wire::{self, WireRequest, retry};
use reqwest::Client;
use tokio::sync::mpsc;

const MAX_ROUNDS: usize = 128;

pub enum TurnCmd {
    Prompt(String),
    Compact(String),
}

pub struct Handle {
    pub thread_ref: String,
    cmds: mpsc::UnboundedSender<TurnCmd>,
    steers: mpsc::UnboundedSender<String>,
    cancel: Cancel,
    task: tokio::task::JoinHandle<()>,
}

impl Handle {
    pub fn prompt(&self, text: impl Into<String>) -> Result<(), HarnessError> {
        self.cancel.reset();
        self.cmds
            .send(TurnCmd::Prompt(text.into()))
            .map_err(|_| HarnessError::Cancelled)
    }

    pub fn compact(&self, instructions: impl Into<String>) -> Result<(), HarnessError> {
        self.cancel.reset();
        self.cmds
            .send(TurnCmd::Compact(instructions.into()))
            .map_err(|_| HarnessError::Cancelled)
    }

    pub fn steer(&self, text: impl Into<String>) -> Result<(), HarnessError> {
        self.steers
            .send(text.into())
            .map_err(|_| HarnessError::Cancelled)
    }

    pub fn cancel(&self) {
        self.cancel.trigger();
    }

    pub async fn stop(self) {
        self.cancel.trigger();
        drop(self.cmds);
        drop(self.steers);
        let _ = self.task.await;
    }

    pub fn abort(&self) {
        self.cancel.trigger();
        self.task.abort();
    }
}

pub struct Engine {
    config: Config,
    client: Client,
    store: SessionStore,
    history: Vec<Entry>,
    registry: Registry,
    reported_context: u64,
}

impl Engine {
    pub fn open(config: Config) -> Result<Self, HarnessError> {
        let (store, history) = SessionStore::open(
            &config.sessions_dir(),
            &config.model,
            config.thread_ref.as_deref(),
            config.fork_from_thread.as_deref(),
        )?;
        let client = wire::build_client(config.stall_timeout)?;
        let registry = Registry::from_config(&config);
        Ok(Self {
            config,
            client,
            store,
            history,
            registry,
            reported_context: 0,
        })
    }

    pub fn thread_ref(&self) -> String {
        self.store.thread_ref()
    }

    pub fn session_id(&self) -> String {
        self.store.session_id()
    }

    pub fn context_limit(&self) -> u64 {
        self.config.context_limit
    }

    pub fn spawn(
        config: Config,
        events: mpsc::UnboundedSender<HarnessEvent>,
    ) -> Result<Handle, HarnessError> {
        let engine = Self::open(config)?;
        let thread_ref = engine.thread_ref();
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (steer_tx, steer_rx) = mpsc::unbounded_channel();
        let cancel = Cancel::new();
        let worker_cancel = cancel.clone();
        let task = tokio::spawn(async move {
            engine.serve(cmd_rx, steer_rx, worker_cancel, events).await;
        });
        Ok(Handle {
            thread_ref,
            cmds: cmd_tx,
            steers: steer_tx,
            cancel,
            task,
        })
    }

    pub async fn serve(
        mut self,
        mut cmds: mpsc::UnboundedReceiver<TurnCmd>,
        mut steers: mpsc::UnboundedReceiver<String>,
        cancel: Cancel,
        events: mpsc::UnboundedSender<HarnessEvent>,
    ) {
        while let Some(cmd) = cmds.recv().await {
            cancel.reset();
            let outcome = self.run_cmd(cmd, &mut steers, &cancel, &events).await;
            let (state, error) = match outcome {
                Ok(()) => (EndState::Completed, None),
                Err(err) => (err.end_state(), Some(err.to_string())),
            };
            let _ = events.send(HarnessEvent::TurnEnded { state, error });
        }
    }

    async fn run_cmd(
        &mut self,
        cmd: TurnCmd,
        steers: &mut mpsc::UnboundedReceiver<String>,
        cancel: &Cancel,
        events: &mpsc::UnboundedSender<HarnessEvent>,
    ) -> Result<(), HarnessError> {
        match cmd {
            TurnCmd::Prompt(text) => self.run_turn(text, steers, cancel, events).await,
            TurnCmd::Compact(instructions) => {
                let _ = events.send(HarnessEvent::TurnStarted);
                self.run_compact(&instructions, true, cancel, events).await
            }
        }
    }

    pub async fn run_turn(
        &mut self,
        prompt_text: String,
        steers: &mut mpsc::UnboundedReceiver<String>,
        cancel: &Cancel,
        events: &mpsc::UnboundedSender<HarnessEvent>,
    ) -> Result<(), HarnessError> {
        let _ = events.send(HarnessEvent::TurnStarted);
        if let Some(instructions) = compact::parse_compact_command(&prompt_text) {
            return self.run_compact(&instructions, true, cancel, events).await;
        }
        self.push_message(Message::user(prompt_text))?;
        let mut cumulative = TokenUsage::default();
        for _ in 0..MAX_ROUNDS {
            self.drain_steers(steers)?;
            if cancel.is_cancelled() {
                return Err(HarnessError::Cancelled);
            }
            self.maybe_auto_compact(cancel, events).await?;
            let reply = self.call_model(cancel, events).await?;
            self.merge_usage(&mut cumulative, &reply.usage, events);
            let reasoning = (!reply.reasoning.is_empty()).then_some(reply.reasoning);
            let msg = Message::assistant(reply.text, reasoning, reply.tool_calls.clone());
            self.push_message(msg)?;
            if reply.tool_calls.is_empty() {
                return Ok(());
            }
            self.run_tools(&reply.tool_calls, cancel, events).await?;
        }
        Err(HarnessError::Protocol("max tool rounds exceeded".into()))
    }

    async fn run_compact(
        &mut self,
        instructions: &str,
        manual: bool,
        cancel: &Cancel,
        events: &mpsc::UnboundedSender<HarnessEvent>,
    ) -> Result<(), HarnessError> {
        let _ = events.send(HarnessEvent::CompactStarted { manual });
        let session_id = self.session_id();
        let outcome = compact::compact_with_model(
            &self.client,
            &self.config,
            &self.history,
            instructions,
            manual,
            &session_id,
            cancel,
        )
        .await;
        let (checkpoint, next_entries) = match outcome {
            Ok(Some(pair)) => pair,
            Ok(None) => {
                self.emit_empty_compact(events, None);
                return Ok(());
            }
            Err(err) => {
                self.emit_empty_compact(events, Some(err.to_string()));
                return Err(err);
            }
        };
        self.store.append_compaction(&checkpoint)?;
        self.history = next_entries;
        self.reported_context = checkpoint.post_tokens;
        let _ = events.send(HarnessEvent::CompactFinished {
            id: checkpoint.id,
            pre_tokens: checkpoint.pre_tokens,
            post_tokens: checkpoint.post_tokens,
            summary: checkpoint.summary,
            kept_from_entry_id: checkpoint.kept_from_entry_id,
            error: None,
        });
        let _ = events.send(HarnessEvent::Usage(TokenUsage {
            input: checkpoint.post_tokens,
            output: 0,
            cached: 0,
            total: checkpoint.post_tokens,
            context_used: checkpoint.post_tokens,
            context_limit: self.config.context_limit,
        }));
        Ok(())
    }

    fn emit_empty_compact(
        &self,
        events: &mpsc::UnboundedSender<HarnessEvent>,
        error: Option<String>,
    ) {
        let _ = events.send(HarnessEvent::CompactFinished {
            id: String::new(),
            pre_tokens: self.reported_context,
            post_tokens: self.reported_context,
            summary: String::new(),
            kept_from_entry_id: None,
            error,
        });
    }

    async fn maybe_auto_compact(
        &mut self,
        cancel: &Cancel,
        events: &mpsc::UnboundedSender<HarnessEvent>,
    ) -> Result<(), HarnessError> {
        let specs = self.registry.specs();
        let messages = self.messages();
        let est = prompt::estimate_total(&specs, &self.config.system_prompt, &messages);
        let threshold = self.config.effective_compact_threshold();
        if !compact::should_compact(est, self.reported_context, threshold) {
            return Ok(());
        }
        self.run_compact("", false, cancel, events).await
    }

    fn drain_steers(
        &mut self,
        steers: &mut mpsc::UnboundedReceiver<String>,
    ) -> Result<(), HarnessError> {
        while let Ok(text) = steers.try_recv() {
            if !text.trim().is_empty() {
                self.push_message(Message::user(text))?;
            }
        }
        Ok(())
    }

    fn push_message(&mut self, msg: Message) -> Result<(), HarnessError> {
        let entry = self.store.append_message(&msg)?;
        self.history.push(entry);
        Ok(())
    }

    fn messages(&self) -> Vec<Message> {
        self.history.iter().map(|e| e.message.clone()).collect()
    }

    async fn call_model(
        &self,
        cancel: &Cancel,
        events: &mpsc::UnboundedSender<HarnessEvent>,
    ) -> Result<crate::types::TurnReply, HarnessError> {
        let msgs = self.messages();
        let layout = prompt::build(self.registry.specs(), &self.config.system_prompt, &msgs);
        let session_id = self.session_id();
        let req = WireRequest {
            provider: &self.config.provider,
            model: &self.config.model,
            system: layout.system,
            tools: &layout.tools,
            messages: layout.history,
            max_tokens: self.config.max_output_tokens,
            effort: self.config.effort,
            session_id: Some(&session_id),
        };
        retry::stream_with_retry(
            &self.client,
            &req,
            self.config.max_retries,
            self.config.stall_timeout,
            cancel,
            |ev| forward_stream(ev, events),
            |attempt, error| {
                let _ = events.send(HarnessEvent::Retry { attempt, error });
            },
        )
        .await
    }

    async fn run_tools(
        &mut self,
        calls: &[ToolCall],
        cancel: &Cancel,
        events: &mpsc::UnboundedSender<HarnessEvent>,
    ) -> Result<(), HarnessError> {
        for call in calls {
            if cancel.is_cancelled() {
                return Err(HarnessError::Cancelled);
            }
            let _ = events.send(HarnessEvent::ToolStarted {
                id: call.id.clone(),
                name: call.name.clone(),
                arguments: call.arguments.clone(),
            });
            let result = self
                .registry
                .execute(&call.id, &call.name, &call.arguments, cancel)
                .await;
            let error = result.is_error.then(|| clip(&result.content, 240));
            let bytes = result.content.len() as u64;
            let _ = events.send(HarnessEvent::ToolFinished {
                id: result.call_id.clone(),
                name: result.name.clone(),
                bytes,
                is_error: result.is_error,
                error,
            });
            self.push_message(Message::tool(result))?;
        }
        Ok(())
    }

    fn merge_usage(
        &mut self,
        cumulative: &mut TokenUsage,
        step: &TokenUsage,
        events: &mpsc::UnboundedSender<HarnessEvent>,
    ) {
        if step.total == 0 && step.input == 0 && step.output == 0 && step.cached == 0 {
            return;
        }
        let step_ctx = if step.context_used > 0 {
            step.context_used
        } else {
            step.input.saturating_add(step.output)
        };
        self.reported_context = step_ctx;
        cumulative.input = cumulative.input.saturating_add(step.input);
        cumulative.cached = cumulative
            .cached
            .saturating_add(step.cached)
            .min(cumulative.input);
        cumulative.output = cumulative.output.saturating_add(step.output);
        cumulative.total = cumulative
            .total
            .saturating_add(step.total)
            .max(cumulative.input.saturating_add(cumulative.output));
        cumulative.context_used = self.reported_context;
        cumulative.context_limit = self.config.context_limit;
        let delta = TokenUsage {
            input: step.input,
            output: step.output,
            cached: step.cached.min(step.input),
            total: step.total.max(step.input.saturating_add(step.output)),
            context_used: self.reported_context,
            context_limit: self.config.context_limit,
        };
        let _ = events.send(HarnessEvent::Usage(delta));
    }
}

fn forward_stream(ev: StreamEvent, events: &mpsc::UnboundedSender<HarnessEvent>) {
    match ev {
        StreamEvent::TextDelta(text) => {
            let _ = events.send(HarnessEvent::Delta(text));
        }
        StreamEvent::ReasoningDelta(text) => {
            let _ = events.send(HarnessEvent::Reasoning(text));
        }
        StreamEvent::Heartbeat => {
            let _ = events.send(HarnessEvent::Heartbeat);
        }
        StreamEvent::ToolCall(_) | StreamEvent::Usage(_) | StreamEvent::Done(_) => {}
    }
}

fn clip(raw: &str, max: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= max {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max).collect();
    format!("{prefix}…")
}

#[cfg(test)]
#[path = "test.rs"]
mod tests;
