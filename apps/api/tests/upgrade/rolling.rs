use crate::helpers::*;

async fn wait_health(client: &Client, api: &str, pred: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Some(status) = poll_boot(client, api).await
                && pred(&status)
            {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap()
}

fn host_pid_alive(pid: u64) -> bool {
    let arg = pid.to_string();
    let Ok(out) = Command::new("ps")
        .args(["-p", &arg, "-o", "args="])
        .output()
    else {
        return false;
    };
    out.status.success() && String::from_utf8_lossy(&out.stdout).contains("--runtime-host")
}

async fn wait_pid_exited(pid: u64) {
    tokio::time::timeout(Duration::from_secs(6), async {
        while host_pid_alive(pid) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn rolling_dual_gen_lazy_migration() {
    let env = setup_env(true);
    let initial = send(env.client.get(format!("{}/health", env.api)), 200).await;
    assert!(initial["draining_host_pid"].is_null());
    assert_eq!(initial["draining_agents"], 0);
    let old_boot = initial["boot_id"].as_str().unwrap().to_string();
    let old_pid = initial["pid"].as_u64().unwrap();
    let old_host_pid = initial["runtime_host_pid"].as_u64().unwrap();
    let v1 = initial["web_version"].as_str().unwrap().to_string();

    let group = send(
        env.client
            .post(format!("{}/groups", env.api))
            .json(&json!({"title":"roll","harness":"codex","model":"test","cwd":env.root})),
        201,
    )
    .await;
    let gid = group["group"]["id"].as_str().unwrap();
    let agent_a = send(spawn_agent_req(&env, gid, "busy-a", "codex"), 201).await;
    let agent_b = send(spawn_agent_req(&env, gid, "idle-b", "antigravity"), 201).await;
    let a_id = agent_a["agent"]["id"].as_str().unwrap();
    let b_id = agent_b["agent"]["id"].as_str().unwrap();

    send(
        env.client
            .post(format!("{}/groups/{gid}/agents/{a_id}/prompt", env.api))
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
    fs::write(env.root.join("web/index.html"), "<html>v2-live</html>").unwrap();
    let web_ev = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let data = feed.next("daemon_changed").await;
            if data["web_changed"] == true {
                return data;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(web_ev["binary_changed"], false);
    assert_eq!(web_ev["boot_id"], old_boot);
    assert_eq!(web_ev["runtime_host_pid"].as_u64(), Some(old_host_pid));
    assert_eq!(web_ev["busy_agents"], 1);
    assert_ne!(web_ev["web_version"].as_str().unwrap(), v1);
    let html = env
        .client
        .get(&env.origin)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(html, "<html>v2-live</html>");

    copy_exe(&env.exe, 15);
    let bin_ev = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let data = feed.next("daemon_changed").await;
            if data["binary_changed"] == true {
                return data;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(bin_ev["hot_upgrade_ready"], true);
    let up = send(
        env.client
            .post(format!("{}/daemon/upgrade", env.api))
            .json(&json!({"force":false,"restart_host":true})),
        202,
    )
    .await;
    assert_eq!(up["accepted"], true);
    assert_eq!(up["daemon"]["upgrade_state"], "restarting");

    let restarted = wait_restart(&env.client, &env.api, &old_boot).await;
    assert_eq!(restarted["pid"].as_u64(), Some(old_pid));
    let new_host_pid = restarted["runtime_host_pid"].as_u64().unwrap();
    assert_ne!(new_host_pid, old_host_pid);

    let mid = wait_health(&env.client, &env.api, |st| {
        st["draining_host_pid"].as_u64() == Some(old_host_pid) && st["draining_agents"] == 1
    })
    .await;
    assert_eq!(mid["runtime_host_pid"].as_u64(), Some(new_host_pid));
    assert_eq!(mid["busy_agents"], 1);

    let log_mid = wait_call(&env.root.join("calls.log"), "agy:load:agy-session-1").await;
    assert_eq!(log_mid.matches("codex:resume:codex-thread-1").count(), 1);

    send(
        env.client
            .post(format!("{}/groups/{gid}/agents/{b_id}/prompt", env.api))
            .json(&json!({"text":"run-on-active"})),
        200,
    )
    .await;
    wait_call(&env.root.join("calls.log"), "agy:prompt:run-on-active").await;

    let agent_c = send(spawn_agent_req(&env, gid, "fresh-c", "antigravity"), 201).await;
    let c_id = agent_c["agent"]["id"].as_str().unwrap();
    send(
        env.client
            .post(format!("{}/groups/{gid}/agents/{c_id}/prompt", env.api))
            .json(&json!({"text":"fresh-on-active"})),
        200,
    )
    .await;
    wait_call(&env.root.join("calls.log"), "agy:prompt:fresh-on-active").await;

    send(
        env.client
            .post(format!("{}/groups/{gid}/posts", env.api))
            .json(&json!({
                "author_label":"Lead",
                "body":"after-lazy-migration",
                "mentions":["busy-a"],
                "wake":true
            })),
        201,
    )
    .await;

    let still_draining = send(env.client.get(format!("{}/health", env.api)), 200).await;
    assert_eq!(
        still_draining["draining_host_pid"].as_u64(),
        Some(old_host_pid)
    );
    assert_eq!(still_draining["draining_agents"], 1);

    fs::write(env.root.join("codex_release"), "1").unwrap();
    let final_log = wait_call(&env.root.join("calls.log"), "after-lazy-migration").await;
    assert!(
        final_log.matches("codex:resume:codex-thread-1").count() >= 2,
        "{final_log}"
    );

    let converged = wait_health(&env.client, &env.api, |st| {
        st["draining_host_pid"].is_null() && st["draining_agents"] == 0
    })
    .await;
    assert_eq!(converged["runtime_host_pid"].as_u64(), Some(new_host_pid));
    wait_pid_exited(old_host_pid).await;

    let detail = send(env.client.get(format!("{}/groups/{gid}", env.api)), 200).await;
    let turns = detail["turns"].as_array().unwrap();
    let hold_turn = turns
        .iter()
        .find(|t| t["agent_id"] == a_id && t["prompt"] == "hold")
        .unwrap();
    assert_eq!(hold_turn["state"], "completed");
    assert!(hold_turn["output"].as_str().unwrap().contains("codex:hold"));
}
