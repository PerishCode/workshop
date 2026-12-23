use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncWriteExt, BufReader},
    net::UnixStream,
    sync::{broadcast, oneshot},
    task::JoinHandle,
    time::timeout,
};
use workshop_core::{AgentId, GroupId, LeaseId, TurnState};
use workshop_runtime::{
    Adapter, AgyConfig, PROTOCOL_VERSION, RuntimeEvent, SpawnSpec, Supervisor, SupervisorMode,
    supervisor::{
        host::run_host_with_ready,
        protocol::{Frame, ReplyPayload, Request, read_frame, write_frame},
    },
};

struct TempHostDir(PathBuf);

impl TempHostDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wh-{}-{}-{}",
            &name[..1],
            std::process::id(),
            nanos % 1_000_000
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn sock(&self) -> PathBuf {
        self.0.join("runtime.sock")
    }

    fn pid(&self) -> PathBuf {
        self.0.join("runtime.pid")
    }
}

impl Drop for TempHostDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stub_spec(dir: &TempHostDir) -> SpawnSpec {
    SpawnSpec {
        agent_id: AgentId::new(),
        lease_id: LeaseId::new(),
        group_id: GroupId::new(),
        agent_name: "Leader".into(),
        template_id: None,
        tags: Vec::new(),
        adapter: Adapter::Antigravity(AgyConfig::default()),
        model: "stub-model".into(),
        cwd: dir.0.clone(),
        repo_root: None,
        base_branch: None,
        worktree_root: None,
        worktree_branch: None,
        fork_from_thread: None,
        thread_ref: None,
        api_url: "https://127.0.0.1:0".into(),
        lease_token: "token".into(),
        ca_cert: dir.0.join("ca.pem"),
        system_prompt: None,
        root_secretary_leader: false,
        context: None,
        cancel_grace: Duration::from_secs(2),
    }
}

async fn next_delta(rx: &mut broadcast::Receiver<RuntimeEvent>) -> String {
    loop {
        let ev = timeout(Duration::from_secs(3), rx.recv())
            .await
            .unwrap()
            .unwrap();
        if let RuntimeEvent::Delta { delta, .. } = ev {
            return delta;
        }
    }
}

async fn wait_completed(rx: &mut broadcast::Receiver<RuntimeEvent>) {
    loop {
        let ev = timeout(Duration::from_secs(3), rx.recv())
            .await
            .unwrap()
            .unwrap();
        if matches!(
            ev,
            RuntimeEvent::TurnState {
                state: TurnState::Completed,
                ..
            }
        ) {
            return;
        }
    }
}

async fn wait_exited(rx: &mut broadcast::Receiver<RuntimeEvent>, target: AgentId) {
    loop {
        let ev = timeout(Duration::from_secs(3), rx.recv())
            .await
            .unwrap()
            .unwrap();
        if let RuntimeEvent::Exited { agent_id, .. } = ev {
            if agent_id == target {
                return;
            }
        }
    }
}

#[tokio::test]
async fn roundtrip_detach_replay_and_shutdown() {
    let dir = TempHostDir::new("roundtrip");
    let sock = dir.sock();
    let pid = dir.pid();
    let (ready_tx, ready_rx) = oneshot::channel();
    let host_task = tokio::spawn(run_host_with_ready(
        sock.clone(),
        pid.clone(),
        SupervisorMode::Stub,
        Some(ready_tx),
    ));
    if timeout(Duration::from_secs(3), ready_rx)
        .await
        .unwrap()
        .is_err()
    {
        host_task.await.unwrap().unwrap();
        panic!("host exited before ready");
    }

    assert!(sock.exists());
    assert!(pid.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let sock_mode = std::fs::metadata(&sock).unwrap().permissions().mode() & 0o777;
        let pid_mode = std::fs::metadata(&pid).unwrap().permissions().mode() & 0o777;
        assert_eq!(sock_mode, 0o600);
        assert_eq!(pid_mode, 0o600);
    }

    let dup = run_host_with_ready(sock.clone(), pid.clone(), SupervisorMode::Stub, None).await;
    assert_eq!(dup.unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);

    let client1 = Supervisor::connect_host(&sock, 0).await.unwrap();
    let host_pid = client1.host_pid().unwrap();
    assert_eq!(client1.protocol_version(), Some(PROTOCOL_VERSION));
    let mut rx1 = client1.subscribe();

    let spec = stub_spec(&dir);
    let agent_id = spec.agent_id;
    let info = client1.spawn_agent(spec).await.unwrap();
    assert_eq!(info.agent_id, agent_id);

    client1.prompt(agent_id, "first", false).await.unwrap();
    assert_eq!(next_delta(&mut rx1).await, "stub:first");
    wait_completed(&mut rx1).await;
    let mid_seq = client1.last_seq().unwrap();
    assert!(mid_seq >= 3);
    drop(client1);

    let client2 = Supervisor::connect_host(&sock, 0).await.unwrap();
    assert_eq!(client2.host_pid(), Some(host_pid));
    assert_eq!(client2.initial_agents(), vec![info.clone()]);
    assert_eq!(client2.active_agents().await, vec![info]);
    let mut rx2 = client2.subscribe();
    assert_eq!(next_delta(&mut rx2).await, "stub:first");
    wait_completed(&mut rx2).await;

    client2.prompt(agent_id, "second", false).await.unwrap();
    assert_eq!(next_delta(&mut rx2).await, "stub:second");
    wait_completed(&mut rx2).await;
    drop(client2);

    let client3 = Supervisor::connect_host(&sock, mid_seq).await.unwrap();
    let mut rx3 = client3.subscribe();
    assert_eq!(next_delta(&mut rx3).await, "stub:second");
    wait_completed(&mut rx3).await;

    client3.shutdown_host().await.unwrap();
    wait_exited(&mut rx3, agent_id).await;
    drop(client3);

    host_task.await.unwrap().unwrap();
    assert!(!sock.exists());
    assert!(!pid.exists());
}

#[tokio::test]
async fn protocol_version_mismatch_leaves_host_intact() {
    let dir = TempHostDir::new("mismatch");
    let sock = dir.sock();
    let pid = dir.pid();
    let (ready_tx, ready_rx) = oneshot::channel();
    let host_task = tokio::spawn(run_host_with_ready(
        sock.clone(),
        pid.clone(),
        SupervisorMode::Stub,
        Some(ready_tx),
    ));
    if timeout(Duration::from_secs(3), ready_rx)
        .await
        .unwrap()
        .is_err()
    {
        host_task.await.unwrap().unwrap();
        panic!("host exited before ready");
    }

    let client = Supervisor::connect_host(&sock, 0).await.unwrap();
    let spec = stub_spec(&dir);
    let agent_id = spec.agent_id;
    let info = client.spawn_agent(spec).await.unwrap();
    let client = Arc::new(client);

    let stream = UnixStream::connect(&sock).await.unwrap();
    let (read_half, mut write_half) = stream.into_split();
    write_frame(
        &mut write_half,
        &Frame::Hello {
            protocol_version: PROTOCOL_VERSION + 99,
            since_seq: 0,
            capabilities: Vec::new(),
        },
    )
    .await
    .unwrap();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    let reply = timeout(Duration::from_secs(3), read_frame(&mut reader, &mut line))
        .await
        .unwrap()
        .unwrap();
    match reply {
        Some(Frame::Reply {
            id: 0,
            result: ReplyPayload::Error { message, .. },
        }) => assert!(message.contains("protocol_version_mismatch")),
        other => panic!("unexpected mismatch reply: {other:?}"),
    }
    let eof = timeout(Duration::from_secs(3), read_frame(&mut reader, &mut line))
        .await
        .unwrap()
        .unwrap();
    assert!(eof.is_none());

    assert_eq!(client.active_agents().await, vec![info]);
    let mut rx = client.subscribe();
    client.prompt(agent_id, "still-alive", false).await.unwrap();
    assert_eq!(next_delta(&mut rx).await, "stub:still-alive");

    client.shutdown_host().await.unwrap();
    drop(client);
    host_task.await.unwrap().unwrap();
}

async fn start_stub_host(sock: &PathBuf, pid: &PathBuf) -> JoinHandle<()> {
    let (ready_tx, ready_rx) = oneshot::channel();
    let sock = sock.clone();
    let pid = pid.clone();
    let host_task = tokio::spawn(async move {
        run_host_with_ready(sock, pid, SupervisorMode::Stub, Some(ready_tx))
            .await
            .unwrap();
    });
    if timeout(Duration::from_secs(3), ready_rx)
        .await
        .unwrap()
        .is_err()
    {
        host_task.await.unwrap();
        panic!("host exited before ready");
    }
    host_task
}

async fn wait_connection_state(client: &Supervisor, expected: bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while client.is_connected() != expected {
        assert!(tokio::time::Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[tokio::test]
async fn invalid_frame_replies_without_dropping_connection() {
    let dir = TempHostDir::new("invalid");
    let sock = dir.sock();
    let pid = dir.pid();
    let host_task = start_stub_host(&sock, &pid).await;

    let stream = UnixStream::connect(&sock).await.unwrap();
    let (read_half, mut write_half) = stream.into_split();
    write_frame(
        &mut write_half,
        &Frame::Hello {
            protocol_version: PROTOCOL_VERSION,
            since_seq: 0,
            capabilities: Vec::new(),
        },
    )
    .await
    .unwrap();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    let welcome = timeout(Duration::from_secs(3), read_frame(&mut reader, &mut line))
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(welcome, Some(Frame::Welcome { .. })));

    let invalid = b"{\"type\":\"request\",\"id\":42,\"payload\":{\"method\":\"unknown_op\"}}\n";
    write_half.write_all(invalid).await.unwrap();
    write_half.flush().await.unwrap();

    let reply = timeout(Duration::from_secs(3), read_frame(&mut reader, &mut line))
        .await
        .unwrap()
        .unwrap();
    match reply {
        Some(Frame::Reply {
            id: 42,
            result: ReplyPayload::Error { kind, .. },
        }) => assert_eq!(kind, "invalid_input"),
        other => panic!("unexpected reply: {other:?}"),
    }

    write_frame(
        &mut write_half,
        &Frame::Request {
            id: 43,
            payload: Request::ActiveAgents,
        },
    )
    .await
    .unwrap();
    let valid_reply = timeout(Duration::from_secs(3), read_frame(&mut reader, &mut line))
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        valid_reply,
        Some(Frame::Reply {
            id: 43,
            result: ReplyPayload::Agents { .. },
        })
    ));

    write_frame(
        &mut write_half,
        &Frame::Request {
            id: 44,
            payload: Request::ShutdownHost,
        },
    )
    .await
    .unwrap();
    let _ = timeout(Duration::from_secs(3), read_frame(&mut reader, &mut line))
        .await
        .unwrap()
        .unwrap();
    host_task.await.unwrap();
}

#[tokio::test]
async fn reconnects_after_host_restart() {
    let dir = TempHostDir::new("client-reconnect");
    let sock = dir.sock();
    let pid = dir.pid();
    let host1 = start_stub_host(&sock, &pid).await;

    let client = Supervisor::connect_host(&sock, 0).await.unwrap();
    assert!(client.is_connected());
    let mut rx = client.subscribe();

    let spec1 = stub_spec(&dir);
    let agent1 = spec1.agent_id;
    let info1 = client.spawn_agent(spec1).await.unwrap();
    assert_eq!(info1.agent_id, agent1);
    client
        .prompt(agent1, "before-restart", false)
        .await
        .unwrap();
    assert_eq!(next_delta(&mut rx).await, "stub:before-restart");
    wait_completed(&mut rx).await;
    let pre_seq = client.last_seq().unwrap();
    assert!(pre_seq >= 3);

    let admin = Supervisor::connect_host(&sock, 0).await.unwrap();
    admin.shutdown_host().await.unwrap();
    drop(admin);
    host1.await.unwrap();

    wait_connection_state(&client, false).await;
    assert!(!client.is_connected());
    let err = client.spawn_agent(stub_spec(&dir)).await.unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::BrokenPipe);

    let host2 = start_stub_host(&sock, &pid).await;

    wait_connection_state(&client, true).await;
    assert!(client.is_connected());
    wait_exited(&mut rx, agent1).await;
    assert_eq!(client.last_seq(), Some(0));

    let spec2 = stub_spec(&dir);
    let agent2 = spec2.agent_id;
    let info2 = client.spawn_agent(spec2).await.unwrap();
    assert_eq!(info2.agent_id, agent2);
    client.prompt(agent2, "after-restart", false).await.unwrap();
    assert_eq!(next_delta(&mut rx).await, "stub:after-restart");
    wait_completed(&mut rx).await;
    assert!(client.last_seq().unwrap() >= 3);

    client.shutdown_host().await.unwrap();
    drop(client);
    host2.await.unwrap();
}

#[tokio::test]
async fn capabilities_and_drain_reject_new_agents_then_exit() {
    let dir = TempHostDir::new("drain");
    let sock = dir.0.join("runtime-v7.sock");
    let pid = dir.0.join("runtime-v7.pid");
    let host_task = start_stub_host(&sock, &pid).await;
    let client = Supervisor::connect_host(&sock, 0).await.unwrap();
    assert!(client.capabilities().iter().any(|item| item == "drain"));
    let first = stub_spec(&dir);
    let first_id = first.agent_id;
    client.spawn_agent(first).await.unwrap();
    client.drain().await.unwrap();
    let rejected = client.spawn_agent(stub_spec(&dir)).await.unwrap_err();
    assert_eq!(rejected.kind(), std::io::ErrorKind::InvalidInput);
    client.stop_agent(first_id).await.unwrap();
    drop(client);
    timeout(Duration::from_secs(5), host_task)
        .await
        .unwrap()
        .unwrap();
    assert!(!sock.exists());
}
