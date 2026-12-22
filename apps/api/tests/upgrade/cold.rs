use crate::helpers::*;

#[tokio::test]
async fn drain() {
    let env = setup_env(true);
    let initial = send(env.client.get(format!("{}/health", env.api)), 200).await;
    assert_eq!(initial["status"], "ready");
    assert_eq!(initial["upgrade_available"], false);
    assert_eq!(initial["upgrade_state"], "idle");
    assert!(initial["runtime_host_pid"].as_u64().is_some());
    assert_eq!(
        initial["runtime_protocol_version"],
        workshop_runtime::PROTOCOL_VERSION
    );
    assert_eq!(initial["hot_upgrade_ready"], true);
    let old_boot = initial["boot_id"].as_str().unwrap().to_string();
    let old_pid = initial["pid"].as_u64().unwrap();
    let old_host_pid = initial["runtime_host_pid"].as_u64().unwrap();
    assert_eq!(
        send(env.client.get(format!("{}/daemon", env.api)), 200).await,
        initial
    );
    let stream = env
        .client
        .get(format!("{}/stream", env.api))
        .send()
        .await
        .unwrap();
    let mut feed = Feed(stream.error_for_status().unwrap(), vec![]);
    fs::write(env.root.join("web/index.html"), "v2-updated").unwrap();
    let web_flip = tokio::time::timeout(Duration::from_secs(5), feed.next("daemon_changed"))
        .await
        .unwrap();
    assert_eq!(web_flip["web_changed"], true);
    assert_eq!(web_flip["upgrade_available"], false);
    copy_exe(&env.exe, 15);
    let bin_flip = tokio::time::timeout(Duration::from_secs(5), feed.next("daemon_changed"))
        .await
        .unwrap();
    assert_eq!(bin_flip["binary_changed"], true);
    assert_eq!(bin_flip["upgrade_available"], true);
    assert_eq!(bin_flip["hot_upgrade_ready"], true);
    let group = send(
        env.client
            .post(format!("{}/groups", env.api))
            .json(&json!({"title":"up","harness":"codex","model":"test","cwd":env.root})),
        201,
    )
    .await;
    let gid = group["group"]["id"].as_str().unwrap();
    let leader_token = group["lease_token"].as_str().unwrap();
    let codex = send(spawn_agent_req(&env, gid, "codex", "codex"), 201).await;
    let _agy = send(spawn_agent_req(&env, gid, "agy", "antigravity"), 201).await;
    let codex_id = codex["agent"]["id"].as_str().unwrap();
    let worker_token = codex["lease_token"].as_str().unwrap();
    let up_url = format!("{}/daemon/upgrade", env.api);
    send(
        env.client
            .post(&up_url)
            .bearer_auth(worker_token)
            .json(&json!({"force":false,"restart_host":true})),
        403,
    )
    .await;
    send(
        env.client
            .post(format!("{}/groups/{gid}/agents/{codex_id}/prompt", env.api))
            .json(&json!({"text":"hold"})),
        200,
    )
    .await;
    wait_file(&env.root.join("codex_busy")).await;
    let draining = send(
        env.client
            .post(&up_url)
            .bearer_auth(leader_token)
            .json(&json!({"force":false,"timeout_secs":1,"restart_host":true,"rolling":false})),
        202,
    )
    .await;
    assert_eq!(draining["accepted"], true);
    assert_eq!(draining["daemon"]["upgrade_state"], "draining");
    assert_eq!(draining["daemon"]["busy_agents"], 1);
    assert_eq!(draining["daemon"]["busy_names"], json!(["codex"]));
    let posts_url = format!("{}/groups/{gid}/posts", env.api);
    send(
        env.client.post(&posts_url).json(
            &json!({"author_label":"Lead","body":"paused during drain","mentions":["agy"],"wake":true}),
        ),
        201,
    )
    .await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let calls = fs::read_to_string(env.root.join("calls.log")).unwrap_or_default();
    assert!(!calls.contains("paused during drain"), "{calls}");
    let timed_out = daemon_event(&mut feed, "idle").await;
    assert!(
        timed_out["upgrade_error"]
            .as_str()
            .unwrap()
            .contains("codex")
    );
    wait_call(&env.root.join("calls.log"), "agy:prompt:<workshop-board ").await;
    let upgrade = send(
        env.client
            .post(&up_url)
            .json(&json!({"force":false,"timeout_secs":10,"restart_host":true,"rolling":false})),
        202,
    )
    .await;
    assert_eq!(upgrade["daemon"]["upgrade_state"], "draining");
    send(
        env.client.post(&posts_url).json(
            &json!({"author_label":"Lead","body":"replay after upgrade","mentions":["agy"],"wake":true}),
        ),
        201,
    )
    .await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    let calls = fs::read_to_string(env.root.join("calls.log")).unwrap_or_default();
    assert!(!calls.contains("replay after upgrade"), "{calls}");
    fs::write(env.root.join("codex_release"), "1").unwrap();
    let restarted = wait_restart(&env.client, &env.api, &old_boot).await;
    assert_eq!(restarted["pid"].as_u64().unwrap(), old_pid);
    assert_ne!(
        restarted["runtime_host_pid"].as_u64().unwrap(),
        old_host_pid
    );
    assert_eq!(restarted["upgrade_state"], "idle");
    assert_eq!(restarted["upgrade_available"], false);
    assert!(restarted["upgrade_error"].is_null());
    assert!(restarted["event_seq"].as_i64().unwrap() > 0);
    let log = wait_call(&env.root.join("calls.log"), "replay after upgrade").await;
    assert!(log.contains("codex:resume:codex-thread-1"), "{log}");
    assert!(log.contains("agy:load:agy-session-1"), "{log}");
    let fresh = env
        .client
        .get(format!("{}/stream?since_seq=0", env.api))
        .send()
        .await
        .unwrap();
    let mut after = Feed(fresh.error_for_status().unwrap(), vec![]);
    let seen = tokio::time::timeout(Duration::from_secs(5), after.next("daemon_changed"))
        .await
        .unwrap();
    assert_eq!(seen["boot_id"], restarted["boot_id"]);
    assert_eq!(seen["upgrade_state"], "idle");
    let detail = send(env.client.get(format!("{}/groups/{gid}", env.api)), 200).await;
    assert_eq!(detail["leases"].as_array().unwrap().len(), 6);
    assert!(
        detail["leases"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|l| l["active"] == true)
            .all(|l| l["generation"] == 2)
    );
}

#[tokio::test]
async fn force() {
    let env = setup_env(false);
    let initial = send(env.client.get(format!("{}/health", env.api)), 200).await;
    let old_boot = initial["boot_id"].as_str().unwrap().to_string();
    let old_pid = initial["pid"].as_u64().unwrap();
    let group = send(
        env.client
            .post(format!("{}/groups", env.api))
            .json(&json!({"title":"force","harness":"codex","model":"test","cwd":env.root})),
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
    send(
        env.client.post(format!("{}/groups/{gid}/posts", env.api)).json(
            &json!({"author_label":"Lead","body":"queued before force","mentions":["codex"],"wake":true}),
        ),
        201,
    )
    .await;
    let up_url = format!("{}/daemon/upgrade", env.api);
    let draining = send(
        env.client
            .post(&up_url)
            .json(&json!({"force":false,"timeout_secs":30,"restart_host":true,"rolling":false})),
        202,
    )
    .await;
    assert_eq!(draining["daemon"]["upgrade_state"], "draining");
    fs::write(env.root.join("fail_resume"), "1").unwrap();
    let forced = send(
        env.client
            .post(&up_url)
            .json(&json!({"force":true,"restart_host":true})),
        202,
    )
    .await;
    assert_eq!(forced["daemon"]["upgrade_state"], "restarting");
    let restarted = wait_restart(&env.client, &env.api, &old_boot).await;
    assert_eq!(restarted["pid"].as_u64().unwrap(), old_pid);
    let log = wait_call(&env.root.join("calls.log"), "queued before force").await;
    assert!(log.contains("codex:resume:codex-thread-1"), "{log}");
    assert!(log.matches("codex:start").count() >= 2, "{log}");
    let posts = send(
        env.client.get(format!("{}/groups/{gid}/posts", env.api)),
        200,
    )
    .await;
    let list = posts["posts"].as_array().unwrap();
    assert!(list.iter().any(|p| p["origin"] == "system"
        && p["author_label"] == "System"
        && p["system_event"] == "resume_fallback"
        && p["body"].as_str().unwrap().contains("failed to resume")));
}
