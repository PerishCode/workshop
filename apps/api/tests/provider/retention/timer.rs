use super::*;

async fn spawn_group(env: &Env, title: &str) -> (String, String, String) {
    let created = env
        .post(
            "groups",
            json!({"title": title, "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let gid = created["group"]["id"].as_str().unwrap().to_string();
    let aid = created["leader"]["id"].as_str().unwrap().to_string();
    let token = created["lease_token"].as_str().unwrap().to_string();
    (gid, aid, token)
}

async fn spawn_agent(env: &Env, gid: &str, name: &str, tags: Vec<&str>) -> (String, String) {
    let created = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({
                "name": name,
                "harness": "codex",
                "model": "gpt-5",
                "tags": tags,
                "task_kind": "implement"
            }),
            201,
        )
        .await;
    let aid = created["agent"]["id"].as_str().unwrap().to_string();
    let token = created["lease_token"].as_str().unwrap().to_string();
    (aid, token)
}

async fn post_as(env: &Env, token: &str, path: &str, body: Value) -> (u16, Value) {
    let (code, text) = env
        .send_raw(
            env.client
                .post(format!("{}/{path}", env.api))
                .bearer_auth(token)
                .json(&body),
        )
        .await;
    (code, serde_json::from_str(&text).unwrap())
}

async fn get_as(env: &Env, token: &str, path: &str) -> (u16, String) {
    env.send_raw(
        env.client
            .get(format!("{}/{path}", env.api))
            .bearer_auth(token),
    )
    .await
}

async fn delete_as(env: &Env, token: &str, path: &str) -> (u16, String) {
    env.send_raw(
        env.client
            .delete(format!("{}/{path}", env.api))
            .bearer_auth(token),
    )
    .await
}

#[tokio::test]
async fn timers_enforce_rbac_guardrails_and_lifecycle_cleanup() {
    let env = setup_env_with(&[("WORKSHOP_TIMER_QUOTA_FLOOR_PCT", "0")]);
    let (sec_gid, sec_lead, sec_tok) = spawn_group(&env, "Secretary").await;
    env.patch("settings/secretary", json!({"group_id": sec_gid}), 200)
        .await;
    let (deputy_id, deputy_tok) =
        spawn_agent(&env, &sec_gid, "Deputy", vec!["secretary:deputy"]).await;
    let (g1_id, g1_lead, g1_tok) = spawn_group(&env, "Alpha").await;
    let (g1_worker, g1_worker_tok) = spawn_agent(&env, &g1_id, "Worker", vec![]).await;
    let (g2_id, g2_lead, g2_tok) = spawn_group(&env, "Beta").await;

    let (leaf_code, leaf_body) = post_as(
        &env,
        &g1_worker_tok,
        "timers",
        json!({"delay_secs": 120, "prompt": "nope"}),
    )
    .await;
    assert_eq!(leaf_code, 403);
    assert_eq!(leaf_body["code"], "timer_leaf_forbidden");

    let (cross_code, _) = post_as(
        &env,
        &g1_tok,
        "timers",
        json!({"group_id": g2_id, "delay_secs": 120, "prompt": "cross"}),
    )
    .await;
    assert_eq!(cross_code, 403);

    let (short_one, _) = post_as(
        &env,
        &g1_tok,
        "timers",
        json!({"delay_secs": 30, "prompt": "too fast"}),
    )
    .await;
    assert_eq!(short_one, 400);

    let (short_rec, _) = post_as(
        &env,
        &g1_tok,
        "timers",
        json!({"interval_secs": 300, "max_runs": 2, "prompt": "too fast"}),
    )
    .await;
    assert_eq!(short_rec, 400);

    let (missing_max, _) = post_as(
        &env,
        &g1_tok,
        "timers",
        json!({"interval_secs": 600, "prompt": "no max"}),
    )
    .await;
    assert_eq!(missing_max, 400);

    let (over_max, _) = post_as(
        &env,
        &g1_tok,
        "timers",
        json!({"interval_secs": 600, "max_runs": 25, "prompt": "too many"}),
    )
    .await;
    assert_eq!(over_max, 400);

    let (sec_own_code, sec_own) = post_as(
        &env,
        &sec_tok,
        "timers",
        json!({"delay_secs": 120, "prompt": "sec self"}),
    )
    .await;
    assert_eq!(sec_own_code, 201);
    assert_eq!(sec_own["timer"]["target_agent_id"], sec_lead);

    let (dep_own_code, dep_own) = post_as(
        &env,
        &deputy_tok,
        "timers",
        json!({"delay_secs": 120, "prompt": "dep self"}),
    )
    .await;
    assert_eq!(dep_own_code, 201);
    assert_eq!(dep_own["timer"]["target_agent_id"], deputy_id);

    let (dep_cross_code, dep_cross) = post_as(
        &env,
        &deputy_tok,
        "timers",
        json!({"group_id": g2_id, "delay_secs": 120, "prompt": "dep cross"}),
    )
    .await;
    assert_eq!(dep_cross_code, 201);
    assert_eq!(dep_cross["timer"]["target_agent_id"], g2_lead);

    let mut g1_timers = Vec::new();
    for idx in 0..3 {
        let (code, body) = post_as(
            &env,
            &g1_tok,
            "timers",
            json!({
                "delay_secs": 120 + idx,
                "prompt": format!("check {idx}"),
                "active_hours": "09:00-22:00+08:00"
            }),
        )
        .await;
        assert_eq!(code, 201);
        assert_eq!(body["timer"]["target_agent_id"], g1_lead);
        g1_timers.push(body["timer"]["id"].as_str().unwrap().to_string());
    }

    let (cap_code, cap_body) = post_as(
        &env,
        &g1_tok,
        "timers",
        json!({"delay_secs": 180, "prompt": "overflow"}),
    )
    .await;
    assert_eq!(cap_code, 409);
    assert_eq!(cap_body["code"], "timer_concurrency_limit");
    assert_eq!(cap_body["active_count"], 3);
    assert_eq!(cap_body["limit"], 3);

    let (list_all_forbidden, _) = get_as(&env, &g1_tok, "timers?all=true").await;
    assert_eq!(list_all_forbidden, 403);
    let (list_cross_forbidden, _) =
        get_as(&env, &g1_tok, &format!("timers?group_id={g2_id}")).await;
    assert_eq!(list_cross_forbidden, 403);
    let (list_sec_ok, list_sec_text) = get_as(&env, &sec_tok, "timers?all=true").await;
    assert_eq!(list_sec_ok, 200);
    let sec_list: Value = serde_json::from_str(&list_sec_text).unwrap();
    assert_eq!(sec_list["timers"].as_array().unwrap().len(), 6);

    let (cancel_cross_code, _) =
        delete_as(&env, &g2_tok, &format!("timers/{}", g1_timers[0])).await;
    assert_eq!(cancel_cross_code, 403);
    let (cancel_ok, cancel_text) =
        delete_as(&env, &g1_tok, &format!("timers/{}", g1_timers[0])).await;
    assert_eq!(cancel_ok, 200);
    let cancelled: Value = serde_json::from_str(&cancel_text).unwrap();
    assert_eq!(cancelled["timer"]["status"], "cancelled");

    let worker_timer = env
        .post(
            "timers",
            json!({
                "group_id": g1_id,
                "target_agent_id": g1_worker,
                "delay_secs": 120,
                "prompt": "worker timer"
            }),
            201,
        )
        .await;
    let worker_timer_id = worker_timer["timer"]["id"].as_str().unwrap();
    env.post(
        &format!("groups/{g1_id}/agents/{g1_worker}/retire"),
        json!({}),
        200,
    )
    .await;
    let g1_all = env
        .send(
            env.client.get(format!(
                "{}/timers?group_id={g1_id}&include_inactive=true",
                env.api
            )),
            200,
        )
        .await;
    let expired_worker = g1_all["timers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == worker_timer_id)
        .unwrap();
    assert_eq!(expired_worker["status"], "expired");

    env.post(&format!("groups/{g2_id}/retire"), json!({}), 200)
        .await;
    let g2_all = env
        .send(
            env.client.get(format!(
                "{}/timers?group_id={g2_id}&include_inactive=true",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(g2_all["timers"][0]["status"], "expired");
    assert_eq!(g2_all["timers"][0]["id"], dep_cross["timer"]["id"]);
}

#[tokio::test]
async fn scheduler_fires_due_timer_and_posts_structured_wake() {
    let env = setup_env_with(&[
        ("WORKSHOP_TIMER_MIN_ONESHOT_SECS", "1"),
        ("WORKSHOP_TIMER_QUOTA_FLOOR_PCT", "0"),
    ]);
    let (gid, lead_id, tok) = spawn_group(&env, "Fired").await;
    let (code, created) = post_as(
        &env,
        &tok,
        "timers",
        json!({"delay_secs": 1, "prompt": "run health check"}),
    )
    .await;
    assert_eq!(code, 201);
    let tid = created["timer"]["id"].as_str().unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(12);
    loop {
        let posts = env
            .send(
                env.client.get(format!("{}/groups/{gid}/posts", env.api)),
                200,
            )
            .await;
        if let Some(post) = posts["posts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["system_event"] == "timer_fired")
        {
            assert_eq!(post["origin"], "system");
            assert_eq!(post["woke_agent_ids"], json!([lead_id]));
            let body = post["body"].as_str().unwrap();
            assert!(body.contains(&format!("timer_id=\"{tid}\"")));
            assert!(body.contains("run=\"1/1\""));
            assert!(body.contains("run health check"));
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "timer did not fire");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let timers = env
        .send(
            env.client.get(format!(
                "{}/timers?group_id={gid}&include_inactive=true",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(timers["timers"][0]["status"], "completed");
    assert_eq!(timers["timers"][0]["run_count"], 1);
}

#[tokio::test]
async fn secretary_radar_includes_active_timers_and_preserves_alarms() {
    let env = setup_env_with(&[
        ("WORKSHOP_TIMER_MIN_ONESHOT_SECS", "1"),
        ("WORKSHOP_TIMER_QUOTA_FLOOR_PCT", "0"),
    ]);
    let (sec_id, _, sec_tok) = spawn_group(&env, "Secretary").await;
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;
    let (g1_id, _, g1_tok) = spawn_group(&env, "Alpha").await;
    let (g2_id, _, g2_tok) = spawn_group(&env, "Beta").await;

    let (wake_code, wake) = post_as(
        &env,
        &sec_tok,
        &format!("groups/{sec_id}/wakes"),
        json!({"delay_secs": 300, "note": "legacy alarm"}),
    )
    .await;
    assert_eq!(wake_code, 201);
    let wake_id = wake["alarm"]["id"].as_str().unwrap();

    let (sec_code, sec_timer) = post_as(
        &env,
        &sec_tok,
        "timers",
        json!({"delay_secs": 600, "prompt": "sec check"}),
    )
    .await;
    assert_eq!(sec_code, 201);
    let sec_tid = sec_timer["timer"]["id"].as_str().unwrap();

    let (g1_late_code, g1_late) = post_as(
        &env,
        &g1_tok,
        "timers",
        json!({"delay_secs": 900, "prompt": "g1 late"}),
    )
    .await;
    assert_eq!(g1_late_code, 201);
    let g1_late_id = g1_late["timer"]["id"].as_str().unwrap();

    let (g1_early_code, g1_early) = post_as(
        &env,
        &g1_tok,
        "timers",
        json!({"delay_secs": 300, "prompt": "g1 early"}),
    )
    .await;
    assert_eq!(g1_early_code, 201);
    let g1_early_id = g1_early["timer"]["id"].as_str().unwrap();
    let g1_early_at = g1_early["timer"]["next_fire_at"].as_str().unwrap();

    let (g1_cancel_code, g1_cancel) = post_as(
        &env,
        &g1_tok,
        "timers",
        json!({"delay_secs": 180, "prompt": "g1 cancel"}),
    )
    .await;
    assert_eq!(g1_cancel_code, 201);
    let g1_cancel_id = g1_cancel["timer"]["id"].as_str().unwrap();
    let (del_code, _) = delete_as(&env, &g1_tok, &format!("timers/{g1_cancel_id}")).await;
    assert_eq!(del_code, 200);

    let (g2_done_code, g2_done) = post_as(
        &env,
        &g2_tok,
        "timers",
        json!({"delay_secs": 1, "prompt": "g2 done"}),
    )
    .await;
    assert_eq!(g2_done_code, 201);
    let g2_done_id = g2_done["timer"]["id"].as_str().unwrap();
    let g2_url = format!("{}/timers?group_id={g2_id}&include_inactive=true", env.api);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(12);
    loop {
        let g2_timers = env.send(env.client.get(&g2_url), 200).await;
        if g2_timers["timers"][0]["status"] == "completed" {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timer did not finish"
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    let (radar_code, radar_text) = get_as(&env, &sec_tok, "secretary/radar").await;
    assert_eq!(radar_code, 200);
    let radar: Value = serde_json::from_str(&radar_text).unwrap();

    let alarms = radar["alarms"].as_array().unwrap();
    assert_eq!(alarms.len(), 1);
    assert_eq!(alarms[0]["id"], wake_id);

    let timers = radar["timers"].as_array().unwrap();
    let ids = timers
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, vec![g1_early_id, sec_tid, g1_late_id]);
    assert!(timers.iter().all(|t| t["status"] == "active"));
    assert!(!ids.contains(&g1_cancel_id));
    assert!(!ids.contains(&g2_done_id));
    assert!(
        !alarms
            .iter()
            .any(|a| ids.contains(&a["id"].as_str().unwrap()))
    );

    let groups = radar["groups"].as_array().unwrap();
    assert!(!groups.iter().any(|g| g["id"] == sec_id));
    let g1_row = groups.iter().find(|g| g["id"] == g1_id).unwrap();
    assert_eq!(g1_row["active_timers"], 2);
    assert_eq!(g1_row["next_timer_at"], g1_early_at);
    let g2_row = groups.iter().find(|g| g["id"] == g2_id).unwrap();
    assert_eq!(g2_row["active_timers"], 0);
    assert!(g2_row["next_timer_at"].is_null());
}
