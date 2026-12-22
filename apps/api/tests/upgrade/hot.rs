use crate::helpers::*;

#[tokio::test]
async fn hot_upgrade() {
    let env = setup_env(false);
    let initial = send(env.client.get(format!("{}/health", env.api)), 200).await;
    assert_eq!(initial["hot_upgrade_ready"], true);
    assert_eq!(
        initial["runtime_protocol_version"],
        workshop_runtime::PROTOCOL_VERSION
    );
    let old_boot = initial["boot_id"].as_str().unwrap().to_string();
    let old_pid = initial["pid"].as_u64().unwrap();
    let old_host_pid = initial["runtime_host_pid"].as_u64().unwrap();

    let group = send(
        env.client
            .post(format!("{}/groups", env.api))
            .json(&json!({"title":"hot","harness":"codex","model":"test","cwd":env.root})),
        201,
    )
    .await;
    let gid = group["group"]["id"].as_str().unwrap();
    let codex = send(spawn_agent_req(&env, gid, "codex", "codex"), 201).await;
    let codex_id = codex["agent"]["id"].as_str().unwrap();
    send(
        env.client
            .post(format!("{}/groups/{gid}/agents/{codex_id}/prompt", env.api))
            .json(&json!({"text":"hold"})),
        200,
    )
    .await;
    wait_file(&env.root.join("codex_busy")).await;

    copy_exe(&env.exe, 15);
    let up_url = format!("{}/daemon/upgrade", env.api);
    let upgraded = send(env.client.post(&up_url).json(&json!({"force":false})), 202).await;
    assert_eq!(upgraded["daemon"]["upgrade_state"], "restarting");

    let restarted = wait_restart(&env.client, &env.api, &old_boot).await;
    assert_eq!(restarted["pid"].as_u64().unwrap(), old_pid);
    assert_eq!(
        restarted["runtime_host_pid"].as_u64().unwrap(),
        old_host_pid
    );
    assert_eq!(
        restarted["runtime_protocol_version"],
        workshop_runtime::PROTOCOL_VERSION
    );
    assert_eq!(restarted["hot_upgrade_ready"], true);
    assert_eq!(restarted["active_agents"], 2);

    let detail = send(env.client.get(format!("{}/groups/{gid}", env.api)), 200).await;
    let leases = detail["leases"].as_array().unwrap();
    assert_eq!(leases.len(), 2);
    let codex_leases: Vec<_> = leases
        .iter()
        .filter(|l| l["agent_id"] == codex_id)
        .collect();
    assert_eq!(codex_leases.len(), 1);
    assert_eq!(codex_leases[0]["active"], true);
    assert_eq!(codex_leases[0]["generation"], 1);

    fs::write(env.root.join("codex_release"), "1").unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(status) = poll_boot(&env.client, &env.api).await
                && status["busy_agents"] == 0
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();

    send(
        env.client
            .post(format!("{}/groups/{gid}/agents/{codex_id}/prompt", env.api))
            .json(&json!({"text":"after_hot"})),
        200,
    )
    .await;
    let log = wait_call(&env.root.join("calls.log"), "codex:prompt:after_hot").await;
    assert_eq!(log.matches("codex:start").count(), 2, "{log}");
    assert!(!log.contains("codex:resume"), "{log}");

    let turns = send(
        env.client.get(format!(
            "{}/groups/{gid}/turns?agent_id={codex_id}",
            env.api
        )),
        200,
    )
    .await;
    let items = turns["turns"].as_array().unwrap();
    assert!(
        items
            .iter()
            .any(|t| t["prompt"] == "hold" && t["state"] == "completed"),
        "{items:?}"
    );
}

#[tokio::test]
async fn protocol_mismatch_falls_back_to_drain() {
    let env = setup_env(false);
    let group = send(
        env.client
            .post(format!("{}/groups", env.api))
            .json(&json!({"title":"mismatch","harness":"codex","model":"test","cwd":env.root})),
        201,
    )
    .await;
    let gid = group["group"]["id"].as_str().unwrap();
    let codex = send(spawn_agent_req(&env, gid, "codex", "codex"), 201).await;
    let codex_id = codex["agent"]["id"].as_str().unwrap();
    send(
        env.client
            .post(format!("{}/groups/{gid}/agents/{codex_id}/prompt", env.api))
            .json(&json!({"text":"hold"})),
        200,
    )
    .await;
    wait_file(&env.root.join("codex_busy")).await;

    let stream = env
        .client
        .get(format!("{}/stream", env.api))
        .send()
        .await
        .unwrap();
    let mut feed = Feed(stream.error_for_status().unwrap(), vec![]);

    let tmp = env.exe.with_extension("mismatch");
    fs::write(&tmp, "#!/bin/sh\nif [ \"$1\" = \"--print-protocol-version\" ]; then echo 999; exit 0; fi\nexit 1\n").unwrap();
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o700)).unwrap();
    fs::rename(&tmp, &env.exe).unwrap();

    let status = send(env.client.get(format!("{}/health", env.api)), 200).await;
    assert_eq!(status["binary_changed"], true);
    assert_eq!(status["hot_upgrade_ready"], false);

    let up_url = format!("{}/daemon/upgrade", env.api);
    let draining = send(
        env.client
            .post(&up_url)
            .json(&json!({"force":false,"timeout_secs":1})),
        202,
    )
    .await;
    assert_eq!(draining["daemon"]["upgrade_state"], "draining");

    let timed_out = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let data = daemon_event(&mut feed, "idle").await;
            if !data["upgrade_error"].is_null() {
                return data;
            }
        }
    })
    .await
    .unwrap();
    assert!(
        timed_out["upgrade_error"]
            .as_str()
            .unwrap()
            .contains("codex")
    );
}
