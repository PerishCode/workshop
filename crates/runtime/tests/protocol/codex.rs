use super::*;

const BASE: &str = r#"
receive("initialized")
assert receive("thread/start")["approvalPolicy"]=="never"
ok(dict(thread=dict(id="thread")))
def start(text="go"):
    assert receive("turn/start")==dict(threadId="thread",input=[dict(type="text",text=text,text_elements=[])])
    notify("turn/started",turn=dict(id="t"))
    ok(dict(turn=dict(id="t")))
"#;

#[tokio::test]
async fn notices() {
    let program = format!(
        "{BASE}{}",
        r#"
start()
print("non-json stdout line",flush=True)
emit(method="warning",params=dict(threadId="thread",turnId="t",message="slow stream"))
emit(id=None,method="model/rerouted",params=dict(threadId="thread",turnId="t",fromModel="a",toModel="b",reason="highRiskCyberActivity"))
notify("error",threadId="thread",turnId="t",willRetry=True,error=dict(message="overloaded",codexErrorInfo="serverOverloaded"))
notify("error",threadId="thread",turnId="t",willRetry=True,error=dict(message="overloaded",codexErrorInfo="serverOverloaded"))
notify("item/agentMessage/delta",threadId="thread",turnId="t",delta="recovered")
notify("turn/completed",turn=dict(id="t",status="completed"))
start("limit")
notify("error",threadId="thread",turnId="t",willRetry=False,error=dict(message="quota hit",codexErrorInfo="usageLimitExceeded"))
notify("turn/completed",turn=dict(id="t",status="failed",error=dict(message="failed")))
input()
"#
    );
    let (_dir, spec, s, mut events) = setup(&program, false);
    let id = spec.agent_id;
    s.spawn_agent(spec).await.unwrap();
    s.prompt(id, "go", false).await.unwrap();
    expect!(events, Event::Tool { item, .. } if item["name"] == "warning" && item["title"] == "slow stream");
    expect!(events, Event::Tool { item, .. } if item["name"] == "reroute" && item["title"] == "a -> b");
    expect!(events, Event::Tool { item, .. } if item["name"] == "retry" && item["title"] == "[serverOverloaded] overloaded (retry 1)");
    expect!(events, Event::Tool { item, .. } if item["name"] == "retry" && item["title"] == "[serverOverloaded] overloaded (retry 2)");
    expect!(events, Event::Delta { delta, .. } if delta == "recovered");
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    s.prompt(id, "limit", false).await.unwrap();
    expect!(events, Event::Tool { item, .. } if item["name"] == "error" && item["title"] == "[usageLimitExceeded] quota hit");
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Limited,
            ..
        }
    );
    s.stop_agent(id).await.unwrap();
}

#[tokio::test]
async fn rejected_steer_restarts_as_turn() {
    let program = format!(
        "{BASE}{}",
        r#"
start()
assert receive("turn/steer")["expectedTurnId"]=="t"
emit(id=previous,error=dict(code=-32602,message="turn ended"))
notify("turn/completed",turn=dict(id="t",status="completed"))
assert receive("turn/start")["input"][0]["text"]=="steer"
notify("turn/started",turn=dict(id="t2"))
ok(dict(turn=dict(id="t2")))
notify("turn/completed",turn=dict(id="t2",status="completed"))
input()
"#
    );
    let (_dir, spec, s, mut events) = setup(&program, false);
    let id = spec.agent_id;
    s.spawn_agent(spec).await.unwrap();
    s.prompt(id, "go", false).await.unwrap();
    s.prompt(id, "steer", true).await.unwrap();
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
async fn breaker() {
    let program = format!(
        "{BASE}{}",
        r#"
start()
for _ in range(2):
    notify("error",threadId="thread",turnId="t",willRetry=True,error=dict(message="overloaded",codexErrorInfo="serverOverloaded"))
notify("item/started",threadId="thread",turnId="t",item=dict(type="commandExecution",id="c1",command="ls"))
for _ in range(2):
    notify("error",threadId="thread",turnId="t",willRetry=True,error=dict(message="overloaded",codexErrorInfo="serverOverloaded"))
notify("item/agentMessage/delta",threadId="thread",turnId="t",delta="alive")
notify("turn/completed",turn=dict(id="t",status="completed"))
start("trip")
for _ in range(3):
    notify("error",threadId="thread",turnId="t",willRetry=True,error=dict(message="overloaded",codexErrorInfo="serverOverloaded"))
time.sleep(10)
"#
    );
    let (_dir, spec, s, mut events) = setup(&program, false);
    let id = spec.agent_id;
    s.spawn_agent(spec).await.unwrap();
    s.prompt(id, "go", false).await.unwrap();
    expect!(events, Event::Delta { delta, .. } if delta == "alive");
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    s.prompt(id, "trip", false).await.unwrap();
    expect!(events, Event::Tool { item, .. } if item["name"] == "retry" && item["title"] == "[serverOverloaded] overloaded (retry 3)");
    expect!(events, Event::Tool { item, .. } if item["name"] == "error" && item["title"].as_str().unwrap().starts_with("codex retry circuit-breaker tripped after 3 consecutive retries"));
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Limited,
            ..
        }
    );
    loop {
        if let Event::Exited { .. } = next(&mut events).await {
            break;
        }
    }
    assert!(s.active_agents().await.is_empty());
}

#[tokio::test]
async fn approvals() {
    let program = format!(
        "{BASE}{}",
        r#"
start()
emit(id=10,method="item/fileChange/requestApproval",params=dict(threadId="thread",turnId="t",itemId="f1"))
assert receive()==dict(id=10,jsonrpc="2.0",result=dict(decision="accept"))
emit(id=11,method="item/permissions/requestApproval",params=dict(threadId="thread",turnId="t",itemId="p1",permissions=dict(network=dict(enabled=True))))
assert receive()==dict(id=11,jsonrpc="2.0",result=dict(permissions=dict(network=dict(enabled=True)),scope="turn"))
emit(id=12,method="applyPatchApproval",params=dict(conversationId="thread",callId="c1",fileChanges={}))
assert receive()==dict(id=12,jsonrpc="2.0",result=dict(decision="approved"))
emit(id=13,method="execCommandApproval",params=dict(conversationId="thread",callId="c2",toolName="swarm"))
assert receive()==dict(id=13,jsonrpc="2.0",result=dict(decision=dict(denied=dict(rejection="blocked"))))
emit(id=14,method="account/chatgptAuthTokens/refresh",params=dict(reason="unauthorized"))
resp=receive()
assert resp["id"]==14 and resp["error"]["code"]==-32601
notify("turn/completed",turn=dict(id="t",status="completed"))
input()
"#
    );
    let (_dir, spec, s, mut events) = setup(&program, false);
    let id = spec.agent_id;
    s.spawn_agent(spec).await.unwrap();
    s.prompt(id, "go", false).await.unwrap();
    expect!(events, Event::DelegationBlocked { tool, .. } if tool == "swarm");
    expect!(events, Event::Tool { item, .. } if item["name"] == "request");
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
async fn watchdog() {
    let program = format!(
        "{BASE}{}",
        r#"
assert receive("turn/start")==dict(threadId="thread",input=[dict(type="text",text="ok",text_elements=[])])
time.sleep(0.06)
notify("turn/started",turn=dict(id="t1"))
ok(dict(turn=dict(id="t1")))
notify("item/agentMessage/delta",threadId="thread",turnId="t1",delta="alive")
notify("turn/completed",turn=dict(id="t1",status="completed"))
start("stall")
time.sleep(10)
"#
    );
    let (_dir, spec, s, mut events) = setup(&program, false);
    let s = s.timeout(Duration::from_millis(400));
    let id = spec.agent_id;
    s.spawn_agent(spec).await.unwrap();
    tokio::time::sleep(Duration::from_millis(450)).await;
    assert_eq!(s.active_agents().await.len(), 1);
    s.prompt(id, "ok", false).await.unwrap();
    expect!(events, Event::Delta { delta, .. } if delta == "alive");
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Completed,
            ..
        }
    );
    tokio::time::sleep(Duration::from_millis(450)).await;
    assert_eq!(s.active_agents().await.len(), 1);
    let started = tokio::time::Instant::now();
    s.prompt(id, "stall", false).await.unwrap();
    expect!(events, Event::Tool { item, .. } if item["name"] == "timeout");
    assert!(started.elapsed() >= Duration::from_millis(120));
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Failed,
            ..
        }
    );
    loop {
        if let Event::Exited { .. } = next(&mut events).await {
            break;
        }
    }
    assert!(s.active_agents().await.is_empty());
}

#[tokio::test]
async fn provider() {
    let program = format!(
        "{BASE}{}",
        r#"
assert 'model_provider="workshop"' in args, args
assert 'model_providers.workshop.name="workshop"' in args, args
assert 'model_providers.workshop.base_url="https://relay.example/v1"' in args, args
assert 'model_providers.workshop.wire_api="chat"' in args, args
assert 'model_providers.workshop.env_key="WORKSHOP_CODEX_API_KEY"' in args, args
assert 'model_providers.workshop.requires_openai_auth=false' in args, args
assert all("sk-live-secret" not in a for a in args), args
assert os.environ["WORKSHOP_CODEX_API_KEY"]=="sk-live-secret"
assert os.environ["CODEX_HOME"]==str(pathlib.Path("codex-home").resolve())
assert "OPENAI_API_KEY" not in os.environ
assert "OPENAI_BASE_URL" not in os.environ
start()
notify("item/agentMessage/delta",threadId="thread",turnId="t",delta="ok")
notify("turn/completed",turn=dict(id="t",status="completed"))
input()
"#
    );
    let (dir, mut spec, s, mut events) = setup(&program, false);
    let home = dir.path().canonicalize().unwrap().join("codex-home");
    if let Adapter::Codex(ref mut cfg) = spec.adapter {
        cfg.provider = Some(CodexProvider {
            base_url: "https://relay.example/v1".into(),
            wire_api: workshop_core::WireApi::Chat,
            api_key: "sk-live-secret".into(),
            home_dir: home.clone(),
        });
    }
    let id = spec.agent_id;
    s.spawn_agent(spec).await.unwrap();
    let mode = fs::metadata(&home).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    s.prompt(id, "go", false).await.unwrap();
    expect!(events, Event::Delta { delta, .. } if delta == "ok");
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
async fn fork_uses_thread_fork_and_falls_back_to_start() {
    let fork_ok = r#"
receive("initialized")
req = receive("thread/fork")
assert req["threadId"] == "parent-thr"
ok(dict(thread=dict(id="child-thr")))
input()
"#;
    let (_dir, mut spec, s, _events) = setup(fork_ok, false);
    spec.fork_from_thread = Some("parent-thr".into());
    let id = spec.agent_id;
    assert_eq!(s.spawn_agent(spec).await.unwrap().thread_ref, "child-thr");
    s.stop_agent(id).await.unwrap();

    let fork_fallback = r#"
receive("initialized")
req = receive("thread/fork")
assert req["threadId"] == "parent-thr"
emit(id=previous, error=dict(code=-32601, message="unsupported"))
assert receive("thread/start")["approvalPolicy"] == "never"
ok(dict(thread=dict(id="fresh-thr")))
input()
"#;
    let (_dir2, mut spec2, s2, _events2) = setup(fork_fallback, false);
    spec2.fork_from_thread = Some("parent-thr".into());
    let id2 = spec2.agent_id;
    assert_eq!(s2.spawn_agent(spec2).await.unwrap().thread_ref, "fresh-thr");
    s2.stop_agent(id2).await.unwrap();
}

#[tokio::test]
async fn emits_tool_output_bytes_from_completed_item() {
    let program = format!(
        "{BASE}{}",
        r#"
start()
notify("item/started",threadId="thread",turnId="t",item=dict(type="commandExecution",id="c1",command="ls"))
notify("item/completed",threadId="thread",turnId="t",item=dict(type="commandExecution",id="c1",command="ls",aggregatedOutput="hello world!"))
notify("turn/completed",turn=dict(id="t",status="completed"))
input()
"#
    );
    let (_dir, spec, s, mut events) = setup(&program, false);
    let id = spec.agent_id;
    s.spawn_agent(spec).await.unwrap();
    s.prompt(id, "go", false).await.unwrap();
    expect!(events, Event::Tool { item, .. } if item["type"] == "commandExecution");
    expect!(
        events,
        Event::ToolOutput {
            tool,
            stdout_bytes,
            ..
        } if tool == "commandExecution" && stdout_bytes == 12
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
