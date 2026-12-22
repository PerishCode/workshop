use super::*;

async fn channel(env: &Env, mode: &str, policy: &str) -> String {
    let value = env
        .post(
            "channels",
            json!({
                "name": format!("channel-{mode}-{policy}"),
                "mode": mode,
                "delivery_policy": policy,
                "app_id": "app-existing",
                "bot_open_id": "bot-existing",
                "admin_open_id": "admin-existing"
            }),
            201,
        )
        .await;
    text(&value, "/channel/id")
}

async fn resolve(env: &Env, cid: &str, payload: Value) {
    let item = env
        .post(&format!("channels/{cid}/onboard"), json!({}), 201)
        .await;
    let iid = text(&item, "/interaction/id");
    env.post(
        &format!("interactions/{iid}/resolve"),
        json!({"payload": payload}),
        200,
    )
    .await;
}

#[tokio::test]
async fn onboard_defaults_preserve_values_and_resume_modes() {
    let env = setup_env();
    let sec = group(&env, "Secretary").await;
    env.patch(
        "settings/secretary",
        json!({"group_id": text(&sec, "/group/id")}),
        200,
    )
    .await;
    let cid = channel(&env, "ingress_only", "disabled").await;
    let onboard = env
        .post(&format!("channels/{cid}/onboard"), json!({}), 201)
        .await;
    let properties = &onboard["interaction"]["schema"]["properties"];
    assert_eq!(properties["app_id"]["default"], "app-existing");
    assert_eq!(properties["bot_open_id"]["default"], "bot-existing");
    assert_eq!(properties["admin_open_id"]["default"], "admin-existing");

    let iid = text(&onboard, "/interaction/id");
    env.post(
        &format!("interactions/{iid}/resolve"),
        json!({"payload": {"app_id": "app-existing", "app_secret": "secret"}}),
        200,
    )
    .await;
    let current = env
        .send(env.client.get(format!("{}/channels/{cid}", env.api)), 200)
        .await;
    assert_eq!(current["channel"]["bot_open_id"], "bot-existing");
    assert_eq!(current["channel"]["admin_open_id"], "admin-existing");

    resolve(
        &env,
        &cid,
        json!({"app_id": "app-existing", "app_secret": "secret", "bot_open_id": " ", "admin_open_id": "admin-updated"}),
    )
    .await;
    let current = env
        .send(env.client.get(format!("{}/channels/{cid}", env.api)), 200)
        .await;
    assert_eq!(current["channel"]["bot_open_id"], "bot-existing");
    assert_eq!(current["channel"]["admin_open_id"], "admin-updated");

    let active = channel(&env, "ingress_and_delivery", "secretary_only").await;
    let resumed = env
        .post(&format!("channels/{active}/resume"), json!({}), 200)
        .await;
    assert_eq!(resumed["channel"]["mode"], "ingress_and_delivery");
    env.post(&format!("channels/{active}/pause"), json!({}), 200)
        .await;
    let resumed = env
        .post(&format!("channels/{active}/resume"), json!({}), 200)
        .await;
    assert_eq!(resumed["channel"]["mode"], "ingress_and_delivery");

    let disabled = channel(&env, "ingress_only", "disabled").await;
    env.post(&format!("channels/{disabled}/pause"), json!({}), 200)
        .await;
    let resumed = env
        .post(&format!("channels/{disabled}/resume"), json!({}), 200)
        .await;
    assert_eq!(resumed["channel"]["mode"], "ingress_only");
    let overridden = env
        .post(
            &format!("channels/{active}/resume"),
            json!({"mode": "ingress_only"}),
            200,
        )
        .await;
    assert_eq!(overridden["channel"]["mode"], "ingress_only");
    env.post(&format!("channels/{active}/pause"), json!({}), 200)
        .await;
    let (status, body) = env
        .post_raw(
            &format!("channels/{active}/resume"),
            json!({"mode": "paused"}),
        )
        .await;
    assert_eq!(status, 400, "{body}");
}

fn spawn_recording_ingress(
    state: &std::path::Path,
    proto: u32,
    exe: Option<(Option<String>, Option<String>)>,
    reject_upsert: Option<&'static str>,
) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
    use tokio::net::UnixListener;
    use workshop_channel::SessionAuth;
    use workshop_core::HostRole;

    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen_loop = seen.clone();
    let state_dir = state.to_path_buf();
    let (ready, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            let sock = state_dir.join(HostRole::Ingress.socket_name());
            let _ = fs::remove_file(&sock);
            let listener = UnixListener::bind(&sock).unwrap();
            let auth = SessionAuth::from_state_dir(&state_dir);
            let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
            ready.send(()).unwrap();
            run_recording(
                listener,
                auth,
                seen_loop,
                exe,
                proto,
                reject_upsert,
                stop_tx,
                stop_rx,
            )
            .await;
            let _ = fs::remove_file(&sock);
        });
    });
    wait.recv().unwrap();
    seen
}

async fn run_recording(
    listener: tokio::net::UnixListener,
    auth: workshop_channel::SessionAuth,
    seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    exe: Option<(Option<String>, Option<String>)>,
    proto: u32,
    reject_upsert: Option<&'static str>,
    stop_tx: tokio::sync::watch::Sender<bool>,
    mut stop_rx: tokio::sync::watch::Receiver<bool>,
) {
    loop {
        let accepted = tokio::select! {
            _ = stop_rx.changed() => return,
            res = listener.accept() => res,
        };
        let Ok((stream, _)) = accepted else { return };
        let (a, s, e, t) = (auth.clone(), seen.clone(), exe.clone(), stop_tx.clone());
        tokio::spawn(async move {
            serve_recording(stream, a, s, e, proto, reject_upsert, t).await;
        });
    }
}

async fn serve_recording(
    stream: tokio::net::UnixStream,
    auth: workshop_channel::SessionAuth,
    seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    exe: Option<(Option<String>, Option<String>)>,
    proto: u32,
    reject_upsert: Option<&'static str>,
    stop: tokio::sync::watch::Sender<bool>,
) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use workshop_channel::{HandshakeProof, HostRequest};
    use workshop_core::HostRole;

    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    let challenge = auth.issue_challenge(HostRole::Ingress, 1).unwrap();
    let mut cbytes = serde_json::to_vec(&challenge).unwrap();
    cbytes.push(b'\n');
    let _ = write.write_all(&cbytes).await;
    let Some(pl) = lines.next_line().await.ok().flatten() else {
        return;
    };
    let proof: HandshakeProof = serde_json::from_str(&pl).unwrap();
    if auth.verify(&challenge, &proof).is_err() {
        return;
    }
    let id = exe.unwrap_or((None, None));
    while let Some(line) = lines.next_line().await.ok().flatten() {
        let Ok(req) = serde_json::from_str::<HostRequest>(&line) else {
            continue;
        };
        let (resp, closing) = reply_recording(req, &seen, &id, proto, reject_upsert);
        let mut bytes = serde_json::to_vec(&resp).unwrap();
        bytes.push(b'\n');
        let _ = write.write_all(&bytes).await;
        if closing {
            let _ = stop.send(true);
            return;
        }
    }
}

fn reply_recording(
    req: workshop_channel::HostRequest,
    seen: &std::sync::Mutex<Vec<String>>,
    id: &(Option<String>, Option<String>),
    proto: u32,
    reject_upsert: Option<&'static str>,
) -> (workshop_channel::HostResponse, bool) {
    use workshop_channel::{HostRequest, HostResponse};
    use workshop_core::HostRole;

    let (exe_path, exe_stamp) = id.clone();
    match req {
        HostRequest::Attach { .. } => {
            seen.lock().unwrap().push("attach".into());
            let resp = HostResponse::Attached {
                role: HostRole::Ingress,
                pid: std::process::id(),
                protocol_version: proto,
                generation: 1,
                connected_channels: 0,
                last_seq: 0,
                exe_path,
                exe_stamp,
            };
            (resp, false)
        }
        HostRequest::Status => {
            let resp = HostResponse::Status {
                role: HostRole::Ingress,
                pid: std::process::id(),
                protocol_version: proto,
                generation: 1,
                connected_channels: 0,
                last_seq: 0,
                exe_path,
                exe_stamp,
            };
            (resp, false)
        }
        HostRequest::UpsertChannel(spec) => {
            seen.lock()
                .unwrap()
                .push(format!("upsert:{}", spec.enabled));
            let resp = reject_upsert.map_or(HostResponse::Ok, |msg| HostResponse::Error {
                message: msg.into(),
            });
            (resp, false)
        }
        HostRequest::RemoveChannel { .. } => {
            seen.lock().unwrap().push("remove".into());
            (HostResponse::Ok, false)
        }
        HostRequest::Shutdown => {
            seen.lock().unwrap().push("shutdown".into());
            (HostResponse::Ok, true)
        }
    }
}

fn spawn_env_with_mock(
    extra_env: &[(&str, &str)],
    proto: u32,
    exe: Option<(Option<String>, Option<String>)>,
    reject_upsert: Option<&'static str>,
) -> (Env, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (state, web, bin) = (root.join("state"), root.join("web"), root.join("bin"));
    for path in [&state, &web, &bin] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(web.join("index.html"), "<html>v1</html>").unwrap();
    for (name, body) in [("codex", SCRIPT), ("pi", pi::SCRIPT)] {
        let path = bin.join(name);
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let seen = spawn_recording_ingress(&state, proto, exe, reject_upsert);
    let port = free_port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_workshopd"));
    cmd.env("WORKSHOP_CODEX_BIN", bin.join("codex"))
        .env("WORKSHOP_PI_BIN", bin.join("pi"))
        .env("WORKSHOP_QUOTA_DISABLE", "1")
        .env_remove("WORKSHOP_WEB_DIR")
        .env_remove("WORKSHOP_AGENT_NAME")
        .env_remove("WORKSHOP_CHANNEL_HOST")
        .env("MOCK_ROOT", &root)
        .args(["--state-dir", state.to_str().unwrap()])
        .args(["--web-dir", web.to_str().unwrap()])
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    let mut reader = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut origin = String::new();
    reader.read_line(&mut origin).unwrap();
    let origin = origin.trim().to_string();
    std::thread::spawn(move || {
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            line.clear();
        }
    });
    let ca = fs::read(state.join("ca.pem")).unwrap();
    let client = Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .add_root_certificate(Certificate::from_pem(&ca).unwrap())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let env = Env {
        _dir: dir,
        root,
        state: state.clone(),
        client,
        api: format!("{origin}/api/v1"),
        _daemon: Process(child, state),
    };
    (env, seen)
}

#[tokio::test]
async fn resume_pause_sync_and_error_writeback() {
    let exe = workshop_channel::exe_identity(std::path::Path::new(env!("CARGO_BIN_EXE_workshopd")));
    let (env, seen) = spawn_env_with_mock(
        &[],
        workshop_channel::CHANNEL_PROTOCOL_VERSION,
        Some(exe),
        None,
    );
    let sec = group(&env, "Secretary").await;
    env.patch(
        "settings/secretary",
        json!({"group_id": text(&sec, "/group/id")}),
        200,
    )
    .await;

    let nocreds = channel(&env, "ingress_only", "disabled").await;
    let resumed_nc = env
        .post(&format!("channels/{nocreds}/resume"), json!({}), 200)
        .await;
    assert_eq!(resumed_nc["channel"]["status"], "disconnected");
    assert_eq!(
        resumed_nc["channel"]["last_error"],
        "channel credentials required"
    );

    let cid = channel(&env, "ingress_only", "disabled").await;
    resolve(
        &env,
        &cid,
        json!({"app_id": "app-existing", "app_secret": "secret"}),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    seen.lock().unwrap().clear();

    env.post(&format!("channels/{cid}/pause"), json!({}), 200)
        .await;
    assert!(seen.lock().unwrap().iter().any(|s| s == "remove"));
    seen.lock().unwrap().clear();

    let resumed = env
        .post(&format!("channels/{cid}/resume"), json!({}), 200)
        .await;
    assert_eq!(resumed["channel"]["status"], "connecting");
    assert!(resumed["channel"]["last_error"].is_null());
    assert!(seen.lock().unwrap().iter().any(|s| s == "upsert:true"));
}

#[tokio::test]
async fn resume_writes_last_error_when_host_rejects_upsert() {
    let exe = workshop_channel::exe_identity(std::path::Path::new(env!("CARGO_BIN_EXE_workshopd")));
    let (env, _) = spawn_env_with_mock(
        &[],
        workshop_channel::CHANNEL_PROTOCOL_VERSION,
        Some(exe),
        Some("bad handle"),
    );
    let sec = group(&env, "Secretary").await;
    env.patch(
        "settings/secretary",
        json!({"group_id": text(&sec, "/group/id")}),
        200,
    )
    .await;
    let cid = channel(&env, "ingress_only", "disabled").await;
    resolve(
        &env,
        &cid,
        json!({"app_id": "app-existing", "app_secret": "secret"}),
    )
    .await;
    let resumed = env
        .post(&format!("channels/{cid}/resume"), json!({}), 200)
        .await;
    assert_eq!(resumed["channel"]["status"], "degraded");
    assert!(
        resumed["channel"]["last_error"]
            .as_str()
            .is_some_and(|e| e.contains("bad handle")),
        "{resumed}"
    );
}

#[tokio::test]
async fn stale_v2_host_is_recycled_on_boot() {
    let (env, seen) = spawn_env_with_mock(&[], 2, None, None);
    let health = env
        .send(env.client.get(format!("{}/health", env.api)), 200)
        .await;
    assert!(seen.lock().unwrap().iter().any(|s| s == "shutdown"));
    assert_eq!(
        health["channel_protocol_version"],
        workshop_channel::CHANNEL_PROTOCOL_VERSION
    );
    assert!(health["channel_host_pid"].is_number());
    let log = fs::read_to_string(env.state.join("channel-ingress-host.log")).unwrap_or_default();
    assert!(log.contains("started pid="), "log was: {log:?}");
}
