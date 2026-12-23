#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt, time::Duration};
use tokio::{sync::broadcast::Receiver, time::timeout};
use workshop_core::{
    AgentId, Effort, GroupId, HarnessKind, LeaseId, SYSTEM_LEADER, SYSTEM_WORKER, TemplateId,
    TurnState,
};
use workshop_runtime::{RuntimeEvent as Event, *};

const COMMON: &str = r#"#!/usr/bin/env python3
import json, os, sys, pathlib, time, select
args=sys.argv[1:]
previous=0
def receive(method=None):
    global previous
    msg=json.loads(input())
    assert msg["jsonrpc"]=="2.0"
    if method:
        assert msg["method"]==method, msg
        if "id" in msg:
            assert msg["id"]>previous
            previous=msg["id"]
        return msg["params"]
    return msg
def emit(**msg):
    print(json.dumps(dict(jsonrpc="2.0",**msg)),flush=True)
def ok(result={},id=None):
    emit(id=id or previous,result=result)
def notify(method,**params):
    emit(method=method,params=params)
assert pathlib.Path("mock").exists()
for k,v in json.load(open("env")).items():
    assert os.environ["WORKSHOP_"+k]==v
init=receive("initialize")
assert init["clientInfo"]==dict(name="workshop",version="0.1.0")
ok()
"#;

fn setup(program: &str, agy: bool) -> (tempfile::TempDir, SpawnSpec, Supervisor, Receiver<Event>) {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().canonicalize().unwrap();
    let binary = cwd.join("mock");
    fs::write(&binary, format!("{COMMON}{program}")).unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    let adapter = if agy {
        Adapter::Antigravity(AgyConfig {
            binary,
            base_dir: cwd.clone(),
            ..Default::default()
        })
    } else {
        Adapter::Codex(CodexConfig {
            binary,
            effort: Some(Effort::High),
            ..Default::default()
        })
    };
    let repo_root = cwd.join("repo");
    let worktree_root = cwd.join("worktree");
    let template_id = TemplateId::new();
    let spec = SpawnSpec {
        agent_id: AgentId::new(),
        lease_id: LeaseId::new(),
        group_id: GroupId::new(),
        agent_name: "Worker".into(),
        template_id: Some(template_id),
        tags: vec![SYSTEM_WORKER.into()],
        adapter,
        model: "test".into(),
        cwd: cwd.clone(),
        repo_root: Some(repo_root.clone()),
        base_branch: Some("main".into()),
        worktree_root: Some(worktree_root.clone()),
        worktree_branch: Some("workshop/feat/one".into()),
        fork_from_thread: None,
        thread_ref: None,
        api_url: "local".into(),
        lease_token: "secret".into(),
        ca_cert: "cert".into(),
        system_prompt: None,
        root_secretary_leader: false,
        context: None,
        cancel_grace: Duration::from_secs(2),
    };
    let env = serde_json::json!({
        "API_URL":"local",
        "LEASE_TOKEN":"secret",
        "CA_CERT":"cert",
        "LEASE_ID":spec.lease_id,
        "AGENT_ID":spec.agent_id,
        "GROUP_ID":spec.group_id,
        "AGENT_NAME":"Worker",
        "TEMPLATE_ID":template_id,
        "REPO_ROOT":repo_root,
        "BASE_BRANCH":"main",
        "WORKTREE_ROOT":worktree_root,
        "WORKTREE_BRANCH":"workshop/feat/one"
    });
    fs::write(cwd.join("env"), env.to_string()).unwrap();
    let supervisor = Supervisor::new();
    let events = supervisor.subscribe();
    (dir, spec, supervisor, events)
}

async fn next(events: &mut Receiver<Event>) -> Event {
    timeout(Duration::from_secs(5), events.recv())
        .await
        .unwrap()
        .unwrap()
}

macro_rules! expect{
    ($events:ident,$pattern:pat $(if $condition:expr)?)=>{
        loop{
            match next(&mut $events).await{
                $pattern $(if $condition)?=>break,
                Event::Exited{stderr,..}=>panic!("unexpected exit: {stderr}"),
                _=>{}
            }
        }
    }
}

const CODEX: &str = r#"
assert args==[
    "app-server","--stdio",
    "-c","agents.enabled=false",
    "-c","features.multi_agent=false",
    "-c","features.multi_agent_v2=false",
    "-c","features.default_mode_request_user_input=false",
    "-c","features.tool_call_mcp_elicitation=false",
    "-c","features.auth_elicitation=false",
    "-c","features.agent_message_board=false",
    "-c","features.agent_message_board_mcp=false",
    "-c","features.wake_on_agent_messages=false",
    "-c","features.goals=false",
    "-c","features.apps=false",
    "-c","features.tool_suggest=false",
    "-c","features.sleep_tool=false",
    "-c","features.plugins=false",
    "-c","features.remote_plugin=false",
    "-c","features.plugin_sharing=false",
    "-c","features.skill_mcp_dependency_install=false",
    "-c","skills.bundled.enabled=false",
    "-c",'model_reasoning_effort="high"',
]
assert init["capabilities"] is None
assert receive("initialized")=={}
p=receive("thread/start")
assert p["cwd"]==os.getcwd() and p["model"]=="test"
assert "workshop board post" in p["developerInstructions"]
assert p["approvalPolicy"]=="never" and p["sandbox"]=="danger-full-access"
ok(dict(thread=dict(id="thread")))
def start():
    assert receive("turn/start")==dict(threadId="thread",input=[dict(type="text",text="go",text_elements=[])])
    notify("turn/started",turn=dict(id="t"))
    ok(dict(turn=dict(id="t")))
start()
notify("item/agentMessage/delta",delta="hello")
assert receive("turn/steer")==dict(threadId="thread",expectedTurnId="t",input=[dict(type="text",text="more",text_elements=[])])
ok()
emit(id=1,method="item/commandExecution/requestApproval",params=dict(toolName="SEND_MESSAGE"))
assert receive()==dict(id=1,jsonrpc="2.0",result=dict(decision="decline"))
emit(id=2,method="item/tool/requestUserInput",params=dict(questions=[]))
assert receive()==dict(id=2,jsonrpc="2.0",result=dict(answers={}))
emit(id=3,method="mcpServer/elicitation/request",params=dict(message="hi"))
assert receive()==dict(id=3,jsonrpc="2.0",result=dict(action="decline"))
emit(id="normal",method="item/commandExecution/requestApproval",params=dict(command="ls"))
assert receive()["result"]==dict(decision="accept")
notify("item/completed",item=dict(type="commandExecution"))
notify("thread/tokenUsage/updated",tokenUsage=dict(total=dict(inputTokens=5,outputTokens=4,cachedInputTokens=1,totalTokens=9)))
assert receive("turn/interrupt")==dict(threadId="thread",turnId="t")
ok()
notify("turn/completed",turn=dict(id="t",status="interrupted"))
start()
sys.stderr.write("x"*5000+"END")
"#;

#[tokio::test]
async fn codex() {
    let (_dir, spec, s, mut events) = setup(CODEX, false);
    let id = spec.agent_id;
    assert_eq!(
        s.spawn_agent(spec.clone()).await.unwrap().thread_ref,
        "thread"
    );
    let mut duplicate = spec.clone();
    duplicate.lease_id = LeaseId::new();
    assert!(s.spawn_agent(duplicate).await.is_err());
    assert_eq!(s.active_agents().await.len(), 1);
    s.prompt(id, "go", false).await.unwrap();
    expect!(events, Event::Heartbeat { .. });
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Started,
            ..
        }
    );
    expect!(events,Event::Delta{delta,..} if delta=="hello");
    assert!(s.prompt(id, "busy", false).await.is_err());
    s.prompt(id, "more", true).await.unwrap();
    expect!(events, Event::DelegationBlocked { .. });
    expect!(events, Event::DelegationBlocked { tool, .. } if tool == "item/tool/requestUserInput");
    expect!(events, Event::DelegationBlocked { tool, .. } if tool == "mcpServer/elicitation/request");
    expect!(events, Event::Tool { .. });
    expect!(events,Event::Usage{usage,..} if usage.total==9&&usage.cached==1);
    s.cancel(id).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Cancelled,
            ..
        }
    );
    s.prompt(id, "go", false).await.unwrap();
    expect!(
        events,
        Event::TurnState {
            state: TurnState::Unknown,
            ..
        }
    );
    loop {
        if let Event::Exited { stderr, .. } = next(&mut events).await {
            assert_eq!(stderr.len(), 4096);
            assert!(stderr.ends_with("END"));
            break;
        }
    }
    assert!(s.active_agents().await.is_empty());
}

#[path = "protocol/agy.rs"]
mod agy;
#[path = "protocol/codex.rs"]
mod codex;
#[path = "protocol/pi.rs"]
mod pi;

#[tokio::test]
async fn resume() {
    for agy in [true, false] {
        let program = if agy {
            r#"
assert os.environ["WORKSHOP_THREAD_REF"]=="saved"
assert receive("session/load")==dict(sessionId="saved",cwd=os.getcwd(),mcpServers=[])
ok()
assert receive("session/set_model")==dict(sessionId="saved",modelId="test")
ok()
input()
"#
        } else {
            r#"
assert os.environ["WORKSHOP_THREAD_REF"]=="saved"
receive("initialized")
assert receive("thread/resume")==dict(threadId="saved",cwd=os.getcwd(),model="test",excludeTurns=True)
ok(dict(thread=dict(id="saved")))
input()
"#
        };
        let (_dir, mut spec, s, _events) = setup(program, agy);
        spec.thread_ref = Some("saved".into());
        let id = spec.agent_id;
        assert_eq!(s.spawn_agent(spec).await.unwrap().thread_ref, "saved");
        s.stop_agent(id).await.unwrap();
    }
}

#[test]
fn delegation() {
    for tool in guard::FORBIDDEN {
        let name = format!("native__{}", tool.to_uppercase());
        assert!(guard::is_forbidden_tool(&name));
        let payload = serde_json::json!({"toolCall":{"name":name}});
        assert_eq!(
            guard::evaluate_permission("other", &payload),
            guard::Decision::Deny
        );
    }
    for method in [
        "item/tool/requestUserInput",
        "mcpServer/elicitation/request",
    ] {
        assert!(guard::is_forbidden_tool(method));
        assert_eq!(
            guard::evaluate_permission(method, &serde_json::json!({})),
            guard::Decision::Deny
        );
    }
    for safe in ["manage_task", "Read schedule.rs", "src/schedule.rs"] {
        assert!(!guard::is_forbidden_tool(safe));
        let payload = serde_json::json!({"toolCall":{"title":safe}});
        assert_eq!(
            guard::evaluate_permission("read_file", &payload),
            guard::Decision::Allow
        );
    }
}

#[tokio::test]
async fn rejection() {
    let program = r#"
receive("initialized")
receive("thread/start")
emit(id=previous,error=dict(code=-1,message="bad model"))
"#;
    let (_dir, spec, s, _events) = setup(program, false);
    for _ in 0..2 {
        let error = s.spawn_agent(spec.clone()).await.unwrap_err();
        assert!(error.to_string().contains("bad model"));
        assert!(s.active_agents().await.is_empty());
    }
}

#[test]
fn primer() {
    let group_id = GroupId::new();
    let agent_id = AgentId::new();
    let worker_tags = vec![SYSTEM_WORKER.to_string(), "backend".to_string()];
    let codex = guard::build_primer(
        HarnessKind::Codex,
        group_id,
        agent_id,
        "Worker",
        &worker_tags,
        None,
    );
    assert!(codex.starts_with(&format!(
        "[Workshop Charter · rev 1]\nWorkshop runtime: group {group_id}, agent {agent_id} (Worker; role: Worker; tags: system:worker, backend)."
    )));
    assert!(codex.contains("WORKSHOP_*"));
    assert!(codex.contains("workshop board read --unread --ack"));
    assert!(codex.contains("workshop material create"));
    assert!(codex.contains("workshop task submit"));
    assert!(codex.contains("--mention Leader --wake"));
    assert!(!codex.contains("@operator"));
    assert!(codex.contains("[Workshop Charter · rev 1]"));
    assert!(codex.contains("[Seat Context]") == false);
    assert_eq!(
        guard::build_primer(
            HarnessKind::Codex,
            group_id,
            agent_id,
            "Worker",
            &worker_tags,
            Some("")
        ),
        codex
    );
    let extended = guard::build_primer(
        HarnessKind::Codex,
        group_id,
        agent_id,
        "Worker",
        &worker_tags,
        Some("Stay focused."),
    );
    assert!(extended.ends_with("[Seat Context]\nStay focused."));
    let agy = guard::build_primer(
        HarnessKind::Antigravity,
        group_id,
        agent_id,
        "Worker",
        &worker_tags,
        None,
    );
    assert!(agy.contains(
        "Harness-native subagent, checklist, timer, and interactive-question tools are disabled"
    ));
    assert!(agy.contains("workshop board read --unread --ack"));
    assert!(!agy.contains("@operator"));
    let leader_tags = vec![SYSTEM_LEADER.to_string()];
    let leader = guard::build_primer(
        HarnessKind::Codex,
        group_id,
        agent_id,
        "Leader",
        &leader_tags,
        None,
    );
    assert!(leader.contains("workshop agent"));
    assert!(!leader.contains("@operator"));
}
