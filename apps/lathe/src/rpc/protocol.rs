use crate::engine::{Cancel, Engine, TurnCmd};
use crate::types::{Config, EndState, HarnessError, HarnessEvent};
use serde_json::{Value, json};
use std::io::Write;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;

pub async fn serve_stdio(config: Config) -> Result<(), HarnessError> {
    let model_id = config.model.clone();
    let context_limit = config.context_limit;
    let engine = Engine::open(config)?;
    let session_file = engine.thread_ref();
    let session_id = engine.session_id();
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (steer_tx, steer_rx) = mpsc::unbounded_channel();
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
    let cancel = Cancel::new();
    let worker_cancel = cancel.clone();
    let worker = tokio::spawn(async move {
        engine.serve(cmd_rx, steer_rx, worker_cancel, ev_tx).await;
    });
    let writer = tokio::spawn(async move {
        let mut last_error: Option<String> = None;
        let mut streaming = false;
        let mut saw_compact = false;
        while let Some(event) = ev_rx.recv().await {
            handle_event(event, &mut last_error, &mut streaming, &mut saw_compact);
        }
    });
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let state = State {
        session_file,
        session_id,
        model_id,
        context_limit,
    };
    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(frame) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if !handle_command(&frame, &state, &cmd_tx, &steer_tx, &cancel) {
            break;
        }
    }
    drop(cmd_tx);
    drop(steer_tx);
    cancel.trigger();
    let _ = worker.await;
    let _ = writer.await;
    Ok(())
}

struct State {
    session_file: String,
    session_id: String,
    model_id: String,
    context_limit: u64,
}

fn handle_command(
    frame: &Value,
    state: &State,
    cmds: &mpsc::UnboundedSender<TurnCmd>,
    steers: &mpsc::UnboundedSender<String>,
    cancel: &Cancel,
) -> bool {
    let id = frame["id"].as_str().unwrap_or_default();
    let cmd = frame["type"].as_str().unwrap_or_default();
    match cmd {
        "get_state" => {
            let model = json!({
                "id": state.model_id,
                "contextWindow": state.context_limit,
            });
            let data = json!({
                "sessionFile": state.session_file,
                "sessionId": state.session_id,
                "model": model,
            });
            emit(&json!({
                "id": id,
                "type": "response",
                "command": "get_state",
                "success": true,
                "data": data,
            }));
        }
        "prompt" => {
            let message = frame["message"].as_str().unwrap_or_default().to_string();
            cancel.reset();
            let ok = cmds.send(TurnCmd::Prompt(message)).is_ok();
            emit(&json!({
                "id": id,
                "type": "response",
                "command": "prompt",
                "success": ok,
                "data": { "disposition": "started" },
            }));
        }
        "steer" => {
            let message = frame["message"].as_str().unwrap_or_default().to_string();
            let ok = steers.send(message).is_ok();
            emit(&json!({
                "id": id,
                "type": "response",
                "command": "steer",
                "success": ok,
            }));
        }
        "clear_queue" => {
            emit(&json!({
                "id": id,
                "type": "response",
                "command": "clear_queue",
                "success": true,
            }));
        }
        "abort" => {
            cancel.trigger();
            emit(&json!({
                "id": id,
                "type": "response",
                "command": "abort",
                "success": true,
            }));
        }
        "compact" => {
            let instructions = frame["instructions"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            cancel.reset();
            let ok = cmds.send(TurnCmd::Compact(instructions)).is_ok();
            emit(&json!({
                "id": id,
                "type": "response",
                "command": "compact",
                "success": ok,
                "data": { "disposition": "started" },
            }));
        }
        "shutdown" => {
            emit(&json!({
                "id": id,
                "type": "response",
                "command": "shutdown",
                "success": true,
            }));
            return false;
        }
        other => {
            emit(&json!({
                "id": id,
                "type": "response",
                "command": other,
                "success": false,
                "error": format!("unknown command: {other}"),
            }));
        }
    }
    true
}

fn handle_event(
    event: HarnessEvent,
    last_error: &mut Option<String>,
    streaming: &mut bool,
    saw_compact: &mut bool,
) {
    match event {
        HarnessEvent::TurnStarted => {
            *last_error = None;
            *streaming = false;
            *saw_compact = false;
            emit(&json!({ "type": "agent_start" }));
        }
        HarnessEvent::Delta(delta) => {
            *streaming = true;
            emit(&json!({
                "type": "message_update",
                "assistantMessageEvent": { "type": "text_delta", "delta": delta },
            }));
        }
        HarnessEvent::Reasoning(delta) => {
            emit(&json!({
                "type": "message_update",
                "assistantMessageEvent": { "type": "thinking_delta", "delta": delta },
            }));
        }
        HarnessEvent::ToolStarted {
            id,
            name,
            arguments,
        } => {
            finish_stream(streaming);
            emit(&json!({
                "type": "tool_execution_start",
                "toolCallId": id,
                "toolName": name,
                "args": arguments,
            }));
        }
        HarnessEvent::ToolFinished {
            id,
            name,
            bytes,
            is_error,
            error,
        } => {
            let text = error.clone().unwrap_or_default();
            let result = json!({
                "bytes": bytes,
                "content": [{ "type": "text", "text": text }],
            });
            emit(&json!({
                "type": "tool_execution_end",
                "toolCallId": id,
                "toolName": name,
                "isError": is_error,
                "error": error,
                "result": result,
            }));
        }
        HarnessEvent::Retry { attempt, error } => {
            emit(&json!({
                "type": "auto_retry_start",
                "attempt": attempt,
                "errorMessage": error,
            }));
        }
        HarnessEvent::CompactStarted { manual } => {
            *saw_compact = true;
            emit(&json!({ "type": "compact_start", "manual": manual }));
        }
        HarnessEvent::CompactFinished {
            id,
            pre_tokens,
            post_tokens,
            summary,
            kept_from_entry_id,
            error,
        } => {
            emit(&json!({
                "type": "compact_end",
                "id": id,
                "preTokens": pre_tokens,
                "postTokens": post_tokens,
                "summary": summary,
                "keptFromEntryId": kept_from_entry_id,
                "error": error,
            }));
        }
        HarnessEvent::Usage(usage) => emit_usage(usage, saw_compact),
        HarnessEvent::Heartbeat => {}
        HarnessEvent::TurnEnded { state, error } => {
            *saw_compact = false;
            finish_stream(streaming);
            emit_turn_end(state, error, last_error);
        }
    }
}

fn emit_turn_end(state: EndState, error: Option<String>, last_error: &mut Option<String>) {
    if let Some(msg) = error {
        *last_error = Some(msg.clone());
        emit(&json!({
            "type": "turn_end",
            "message": {
                "role": "assistant",
                "stopReason": "error",
                "errorMessage": msg,
            },
        }));
    }
    emit(&json!({
        "type": "agent_settled",
        "aborted": state == EndState::Cancelled,
    }));
}

fn emit_usage(usage: crate::types::TokenUsage, saw_compact: &mut bool) {
    let (raw_in, cached, out, total) = if *saw_compact && usage.output == 0 {
        *saw_compact = false;
        (0, 0, 0, 0)
    } else {
        (
            usage.input.saturating_sub(usage.cached),
            usage.cached,
            usage.output,
            usage.total,
        )
    };
    let stats = json!({
        "input": raw_in,
        "cacheRead": cached,
        "output": out,
        "totalTokens": total,
        "used": usage.context_used,
        "contextWindow": usage.context_limit,
    });
    emit(&json!({
        "type": "turn_end",
        "message": {
            "role": "assistant",
            "usage": stats,
        },
    }));
}

fn finish_stream(streaming: &mut bool) {
    if *streaming {
        *streaming = false;
        emit(&json!({
            "type": "message_update",
            "assistantMessageEvent": { "type": "text_end" },
        }));
    }
}

fn emit(value: &Value) {
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    if serde_json::to_writer(&mut lock, value).is_ok() {
        let _ = lock.write_all(b"\n");
        let _ = lock.flush();
    }
}
