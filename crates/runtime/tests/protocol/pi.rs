use super::*;
use std::{fs, os::unix::fs::PermissionsExt};

fn setup(program: &str) -> (tempfile::TempDir, SpawnSpec, Supervisor, Receiver<Event>) {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().canonicalize().unwrap();
    let binary = cwd.join("pi");
    fs::write(&binary, format!("#!/usr/bin/env python3\n{program}")).unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    let spec = SpawnSpec {
        agent_id: AgentId::new(),
        lease_id: LeaseId::new(),
        group_id: GroupId::new(),
        agent_name: "Pi".into(),
        template_id: None,
        tags: vec![SYSTEM_WORKER.into()],
        adapter: Adapter::Pi(PiConfig {
            binary,
            base_dir: cwd.join("runtime"),
            effort: Some(Effort::Low),
            provider: None,
        }),
        model: "test".into(),
        cwd: cwd.clone(),
        repo_root: None,
        base_branch: None,
        worktree_root: None,
        worktree_branch: None,
        fork_from_thread: None,
        thread_ref: None,
        api_url: "local".into(),
        lease_token: "token".into(),
        ca_cert: cwd.join("ca.pem"),
        system_prompt: None,
        root_secretary_leader: false,
        context: None,
        cancel_grace: Duration::from_secs(1),
    };
    let supervisor = Supervisor::new();
    let events = supervisor.subscribe();
    (dir, spec, supervisor, events)
}

const PI: &str = r#"
import json,sys
def emit(x):
    print(json.dumps(x),flush=True)
emit({"type":"response","command":"get_state","success":True,"data":{"sessionId":"pi-session"}})
while True:
    msg=json.loads(input())
    if msg["type"]=="prompt":
        if globals().get("turns", 0):
            continue
        turns=1
        emit({"type":"response","command":"prompt","success":True,"data":{"disposition":"started"}})
        emit({"type":"agent_start"})
        emit({"type":"message_update","assistantMessageEvent":{"type":"text_delta","delta":"hello"}})
        emit({"type":"tool_execution_start","toolCallId":"tool","toolName":"read","args":{"path":"."}})
        emit({"type":"tool_execution_end","toolCallId":"tool","isError":False})
        emit({"type":"turn_end","message":{"usage":{"input":3,"output":2,"cacheRead":1,"totalTokens":6}}})
        emit({"type":"agent_settled","aborted":False})
    elif msg["type"] in ["clear_queue","abort"]:
        emit({"type":"response","command":msg["type"],"success":True})
"#;

#[tokio::test]
async fn stream_and_cancel() {
    let (_dir, spec, supervisor, mut events) = setup(PI);
    let id = spec.agent_id;
    assert_eq!(
        supervisor.spawn_agent(spec).await.unwrap().thread_ref,
        "pi-session"
    );
    supervisor.prompt(id, "go", false).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Started,
            ..
        }
    );
    expect!(events, Event::Delta { delta, .. } if delta == "hello");
    expect!(events, Event::Usage { usage, .. } if usage.cached == 1 && usage.total == 6);
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    supervisor.prompt(id, "again", false).await.unwrap();
    supervisor.cancel(id).await.unwrap();
}

#[tokio::test]
async fn rejected_steer_restarts_as_prompt() {
    let program = r#"
import json
def emit(x): print(json.dumps(x),flush=True)
emit({"type":"response","command":"get_state","success":True,"data":{"sessionId":"pi-steer"}})
while True:
    msg=json.loads(input())
    if msg["type"]=="prompt" and msg["message"]=="go":
        emit({"type":"response","command":"prompt","success":True,"data":{"disposition":"started"}})
        emit({"type":"agent_start"})
    elif msg["type"]=="steer":
        emit({"type":"response","id":msg["id"],"command":"steer","success":False,"error":"idle"})
        emit({"type":"agent_settled","aborted":False})
    elif msg["type"]=="prompt" and msg["message"]=="steer":
        emit({"type":"response","command":"prompt","success":True,"data":{"disposition":"handled"}})
    elif msg["type"]=="clear_queue":
        emit({"type":"response","command":"clear_queue","success":True})
    elif msg["type"]=="abort":
        emit({"type":"response","command":"abort","success":True})
"#;
    let (_dir, spec, supervisor, mut events) = setup(program);
    let id = spec.agent_id;
    supervisor.spawn_agent(spec).await.unwrap();
    supervisor.prompt(id, "go", false).await.unwrap();
    supervisor.prompt(id, "steer", true).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    supervisor.stop_agent(id).await.unwrap();
}

const PI_ERROR: &str = r#"
import json
def emit(x):
    print(json.dumps(x),flush=True)
emit({"type":"response","command":"get_state","success":True,"data":{"sessionId":"pi-err"}})
while True:
    msg=json.loads(input())
    if msg["type"]=="prompt" and msg["message"]=="handled":
        emit({"type":"response","command":"prompt","success":True,"data":{"disposition":"handled"}})
    elif msg["type"]=="prompt":
        emit({"type":"response","command":"prompt","success":True,"data":{"disposition":"started"}})
        emit({"type":"agent_start"})
        emit({"type":"turn_end","message":{"role":"assistant","stopReason":"error","errorMessage":"rate limit exceeded"}})
        emit({"type":"agent_settled","aborted":False})
"#;

#[tokio::test]
async fn handled_and_error_settlement() {
    let (_dir, spec, supervisor, mut events) = setup(PI_ERROR);
    let id = spec.agent_id;
    supervisor.spawn_agent(spec).await.unwrap();
    supervisor.prompt(id, "handled", false).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    supervisor.prompt(id, "fail", false).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Limited,
            ..
        }
    );
}

const PI_EDGE: &str = r#"
import json
def emit(x):
    print(json.dumps(x),flush=True)
emit({"type":"response","command":"get_state","success":True,"data":{"sessionId":"pi-edge"}})
while True:
    msg=json.loads(input())
    if msg["type"]=="prompt" and msg["message"]=="idle-steer":
        emit({"type":"response","command":"prompt","success":True,"data":{"disposition":"started"}})
        emit({"type":"agent_start"})
        emit({"type":"tool_execution_start","toolCallId":"t1","toolName":"bash","args":{"command":"false"}})
        emit({"type":"tool_execution_end","toolCallId":"t1","toolName":"bash","isError":True,"result":{"content":[{"type":"text","text":"exit status 1"}]}})
        emit({"type":"agent_settled","aborted":False})
    elif msg["type"]=="prompt" and msg["message"]=="retry-fail":
        emit({"type":"response","command":"prompt","success":True,"data":{"disposition":"started"}})
        emit({"type":"agent_start"})
        emit({"type":"auto_retry_start","attempt":1,"maxAttempts":2,"delayMs":100,"errorMessage":"529 overloaded"})
        emit({"type":"auto_retry_end","success":False,"attempt":2,"finalError":"529 overloaded permanently"})
        emit({"type":"agent_settled","aborted":False})
"#;

#[tokio::test]
async fn idle_steer_tool_error_and_retry_end() {
    let (_dir, spec, supervisor, mut events) = setup(PI_EDGE);
    let id = spec.agent_id;
    supervisor.spawn_agent(spec).await.unwrap();
    supervisor.prompt(id, "idle-steer", true).await.unwrap();
    expect!(events, Event::Tool { item, .. } if item["name"] == "tool" && item["title"] == "exit status 1");
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    supervisor.prompt(id, "retry-fail", false).await.unwrap();
    expect!(events, Event::Tool { item, .. } if item["name"] == "retry" && item["title"] == "retry 1: 529 overloaded");
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Failed,
            ..
        }
    );
}

const PI_MULTI_USAGE: &str = r#"
import json

def emit(x):
    print(json.dumps(x), flush=True)

emit({"type":"response","command":"get_state","success":True,"data":{"sessionId":"pi-multi"}})
count = 0
while True:
    msg = json.loads(input())
    if msg["type"] != "prompt":
        continue
    count += 1
    emit({"type":"response","command":"prompt","success":True,"data":{"disposition":"started"}})
    emit({"type":"agent_start"})
    if count == 1:
        emit({"type":"turn_end","message":{"usage":{"input":3,"output":2,"cacheRead":1,"totalTokens":6}}})
        emit({"type":"turn_end","message":{"usage":{"input":4,"output":3,"cacheRead":2,"totalTokens":9}}})
    else:
        emit({"type":"turn_end","message":{"usage":{"input":5,"output":1,"cacheRead":0,"totalTokens":6}}})
    emit({"type":"agent_settled","aborted":False})
"#;

#[tokio::test]
async fn accumulates_pi_step_usage_and_resets_each_turn() {
    let (_dir, spec, supervisor, mut events) = setup(PI_MULTI_USAGE);
    let id = spec.agent_id;
    supervisor.spawn_agent(spec).await.unwrap();
    supervisor.prompt(id, "first", false).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Started,
            ..
        }
    );
    expect!(events, Event::Usage { usage, .. } if usage.input == 4 && usage.cached == 1 && usage.output == 2 && usage.total == 6 && usage.context_used > 0);
    expect!(events, Event::Usage { usage, .. } if usage.input == 10 && usage.cached == 3 && usage.output == 5 && usage.total == 15 && usage.total == usage.input + usage.output && usage.context_used > 0);
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    supervisor.prompt(id, "second", false).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Started,
            ..
        }
    );
    expect!(events, Event::Usage { usage, .. } if usage.input == 5 && usage.cached == 0 && usage.output == 1 && usage.total == 6 && usage.context_used > 0);
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
}

const PI_FORK: &str = r#"
import json, sys
session = ""
for idx, arg in enumerate(sys.argv):
    if arg == "--session" and idx + 1 < len(sys.argv):
        session = sys.argv[idx + 1]
if session:
    with open(session, "a", encoding="utf-8") as handle:
        handle.write("{\"child\":true}\n")
print(json.dumps({"type":"response","command":"get_state","success":True,"data":{"sessionFile":session}}), flush=True)
while True:
    input()
"#;

#[tokio::test]
async fn fork_copies_session_without_mutating_source_and_resume_preserves_file() {
    let (_dir, mut spec, supervisor, _events) = setup(PI_FORK);
    let source = spec.cwd.join("parent.jsonl");
    fs::write(&source, "{\"parent\":true}\n").unwrap();
    spec.fork_from_thread = Some(source.display().to_string());
    let id = spec.agent_id;
    let first = supervisor
        .spawn_agent(spec.clone())
        .await
        .unwrap()
        .thread_ref;
    assert_ne!(first, source.display().to_string());
    assert!(first.ends_with("forked.jsonl"));
    assert_eq!(fs::read_to_string(&source).unwrap(), "{\"parent\":true}\n");
    let forked_text = fs::read_to_string(&first).unwrap();
    assert!(forked_text.contains("{\"parent\":true}"));
    assert!(forked_text.contains("{\"child\":true}"));
    supervisor.stop_agent(id).await.unwrap();

    spec.thread_ref = Some(first.clone());
    let resumed = supervisor.spawn_agent(spec).await.unwrap().thread_ref;
    assert_eq!(resumed, first);
    let resumed_text = fs::read_to_string(&resumed).unwrap();
    assert_eq!(resumed_text.matches("{\"child\":true}").count(), 2);
    supervisor.stop_agent(id).await.unwrap();
}

#[tokio::test]
async fn emits_tool_output_bytes_on_tool_execution_end() {
    let program = r#"
import json
def emit(x): print(json.dumps(x),flush=True)
emit({"type":"response","command":"get_state","success":True,"data":{"sessionId":"pi-out"}})
while True:
    msg=json.loads(input())
    if msg["type"]=="prompt":
        emit({"type":"response","command":"prompt","success":True,"data":{"disposition":"started"}})
        emit({"type":"agent_start"})
        emit({"type":"tool_execution_start","toolCallId":"t1","toolName":"bash","args":{"command":"echo hi"}})
        emit({"type":"tool_execution_end","toolCallId":"t1","toolName":"bash","isError":False,"result":{"content":[{"type":"text","text":"0123456789"}]}})
        emit({"type":"agent_settled","aborted":False})
"#;
    let (_dir, spec, supervisor, mut events) = setup(program);
    let id = spec.agent_id;
    supervisor.spawn_agent(spec).await.unwrap();
    supervisor.prompt(id, "go", false).await.unwrap();
    expect!(events, Event::Tool { item, .. } if item["name"] == "bash");
    expect!(
        events,
        Event::ToolOutput {
            tool,
            stdout_bytes,
            ..
        } if tool == "bash" && stdout_bytes == 10
    );
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    supervisor.stop_agent(id).await.unwrap();
}
