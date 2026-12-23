use super::*;

const AGY: &str = r#"
assert args[:3]==["acp","--stdio","--gemini-dir"] and args[4]=="--log-file" and args[6]=="--include-default-customizations=false" and args[7]=="--dangerously-skip-permissions" and len(args)==8
assert pathlib.Path(args[3]).name==os.environ["WORKSHOP_AGENT_ID"]
assert os.environ.get("AGY_CLI_AUTO_COMPACT_OVERRIDE")
hook=json.load(open(pathlib.Path(args[3])/"config"/"hooks.json"))["hooks"]["PreToolUse"][0]
assert hook["matcher"]=="invoke_subagent|define_subagent|manage_subagents|swarm|run_workflow|send_message|ask_question|request_user_input|schedule|update_steps"
assert hook["hooks"]==[dict(type="command",command="workshop hook deny-delegation")]
assert init["protocolVersion"]==1 and init["clientCapabilities"]=={}
p=receive("session/new")
assert p["mcpServers"]==[] and p["cwd"]==os.getcwd()
assert "workshop board read" in p["_meta"]["antigravity"]["systemPrompt"]["append"]
ok(dict(sessionId="sid"))
assert receive("session/set_model")==dict(sessionId="sid",modelId="test")
ok()
def prompt(text):
    assert receive("session/prompt")==dict(sessionId="sid",prompt=[dict(type="text",text=text)])
    return previous
def update(kind,**values):
    notify("session/update",sessionId="sid",update=dict(sessionUpdate=kind,**values))
def request(tool):
    options=[dict(kind="allow_always",optionId="always"),dict(kind="allow_once",optionId="once")]
    emit(id=tool,method="session/request_permission",params=dict(sessionId="sid",toolCall=dict(title="tool",rawInput=dict(toolName=tool)),options=options))
def answer(tool):
    msg=receive()
    assert msg["id"]==tool
    return msg["result"]["outcome"]
"#;

#[tokio::test]
async fn stream() {
    let program = format!(
        "{AGY}{}",
        r#"
old=prompt("go")
update("agent_message_chunk",content=dict(type="text",text="first"))
prompt("more")
ok(dict(stopReason="cancelled"),old)
for name in ["invoke_subagent","swarm","ask_question","schedule","update_steps"]:
    request(name)
    assert answer(name)==dict(outcome="cancelled")
request("read")
assert answer("read")==dict(outcome="selected",optionId="once")
update("tool_call",title="reading")
update("agent_message",content=dict(type="text",text="resumed"))
update("usage_update",used=23)
assert receive("session/cancel")==dict(sessionId="sid")
ok(dict(stopReason="cancelled"))
prompt("again")
ok(dict(stopReason="end_turn",usage=dict(inputTokens=3,outputTokens=5)))
input()
"#
    );
    let (_dir, spec, s, mut events) = setup(&program, true);
    let id = spec.agent_id;
    let managed = spec.cwd.join(id.to_string());
    assert_eq!(s.spawn_agent(spec).await.unwrap().thread_ref, "sid");
    s.prompt(id, "go", false).await.unwrap();
    expect!(events,Event::Delta{delta,..} if delta=="first");
    s.prompt(id, "more", true).await.unwrap();
    for name in [
        "invoke_subagent",
        "swarm",
        "ask_question",
        "schedule",
        "update_steps",
    ] {
        expect!(events,Event::DelegationBlocked{tool,..} if tool==name);
    }
    expect!(events, Event::Tool { .. });
    expect!(events,Event::Delta{delta,..} if delta=="\n\nresumed");
    expect!(events,Event::Usage{usage,..} if usage.total==23 && usage.context_used==23);
    s.cancel(id).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Cancelled,
            ..
        }
    );
    s.prompt(id, "again", false).await.unwrap();
    expect!(events,Event::Usage{usage,..} if usage.total==8);
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    s.stop_agent(id).await.unwrap();
    assert!(s.active_agents().await.is_empty());
    assert!(managed.join("config/hooks.json").is_file());
}

#[tokio::test]
async fn concurrent_prompts_preserve_order() {
    let program = format!(
        "{AGY}{}",
        r#"
old=prompt("old")
new=prompt("new")
ok(dict(stopReason="end_turn"),old)
ok(dict(stopReason="end_turn"),new)
input()
"#
    );
    let (_dir, spec, s, mut events) = setup(&program, true);
    let id = spec.agent_id;
    s.spawn_agent(spec).await.unwrap();
    s.prompt(id, "old", false).await.unwrap();
    s.prompt(id, "new", true).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    s.stop_agent(id).await.unwrap();
}

#[tokio::test]
async fn rejected_concurrent_prompt_replays() {
    let program = format!(
        "{AGY}{}",
        r#"
old=prompt("old")
new=prompt("new")
ok(dict(stopReason="end_turn"),old)
emit(id=new,error=dict(code=-32602,message="busy"))
again=receive()
assert again["method"]=="session/prompt" and again["params"]["prompt"][0]["text"]=="new"
ok(dict(stopReason="end_turn"),again["id"])
input()
"#
    );
    let (_dir, spec, s, mut events) = setup(&program, true);
    let id = spec.agent_id;
    s.spawn_agent(spec).await.unwrap();
    s.prompt(id, "old", false).await.unwrap();
    s.prompt(id, "new", true).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    s.stop_agent(id).await.unwrap();
}

#[tokio::test]
async fn limits() {
    let program = format!(
        "{AGY}{}",
        r#"
prompt("go")
request("mcp__SwArM")
assert answer("mcp__SwArM")==dict(outcome="cancelled")
request("default_api:ask_question")
assert answer("default_api:ask_question")==dict(outcome="cancelled")
request("read")
assert answer("read")==dict(outcome="selected",optionId="once")
emit(id=previous,error=dict(code=-1,message="quota exhausted"))
prompt("again")
pathlib.Path(args[5]).write_text("RESOURCE_EXHAUSTED")
emit(id=previous,error=dict(code=-1,message="failed"))
prompt("last")
emit(id=previous,error=dict(code=-1,message="failed"))
input()
"#
    );
    let (_dir, spec, s, mut events) = setup(&program, true);
    let id = spec.agent_id;
    s.spawn_agent(spec).await.unwrap();
    s.prompt(id, "go", false).await.unwrap();
    expect!(events, Event::DelegationBlocked { .. });
    expect!(events, Event::DelegationBlocked { tool, .. } if tool == "default_api:ask_question");
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Limited,
            ..
        }
    );
    s.prompt(id, "again", false).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Limited,
            ..
        }
    );
    s.prompt(id, "last", false).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Failed,
            ..
        }
    );
    s.stop_agent(id).await.unwrap();
}

#[tokio::test]
async fn fallback() {
    let program = format!(
        "{AGY}{}",
        r#"
prompt("go")
update("agent_message_chunk",content=dict(text="working"))
assert receive("session/cancel")==dict(sessionId="sid")
print("ignored",file=sys.stderr,flush=True)
time.sleep(30)
"#
    );
    let (_dir, mut spec, s, mut events) = setup(&program, true);
    spec.cancel_grace = Duration::from_millis(200);
    let id = spec.agent_id;
    s.spawn_agent(spec).await.unwrap();
    s.prompt(id, "go", false).await.unwrap();
    expect!(events, Event::Delta { .. });
    timeout(Duration::from_secs(2), s.cancel(id))
        .await
        .unwrap()
        .unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Cancelled,
            ..
        }
    );
    loop {
        if let Event::Exited { stderr, .. } = next(&mut events).await {
            assert_eq!(stderr.trim(), "ignored");
            break;
        }
    }
    assert!(s.active_agents().await.is_empty());
}

#[tokio::test]
async fn emits_tool_output_bytes_from_tool_update() {
    let program = format!(
        "{AGY}{}",
        r#"
prompt("go")
update("tool_call",toolCallId="tc1",title="run_command")
update("tool_call_update",toolCallId="tc1",title="run_command",rawOutput="output-bytes-ok")
ok(dict(stopReason="end_turn"))
input()
"#
    );
    let (_dir, spec, s, mut events) = setup(&program, true);
    let id = spec.agent_id;
    s.spawn_agent(spec).await.unwrap();
    s.prompt(id, "go", false).await.unwrap();
    expect!(events, Event::Tool { .. });
    expect!(
        events,
        Event::ToolOutput {
            tool,
            stdout_bytes,
            ..
        } if tool == "run_command" && stdout_bytes == 15
    );
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    s.stop_agent(id).await.unwrap();
}
