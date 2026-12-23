use super::*;
use workshop_store::Store;

fn bearer(
    client: &Client,
    api: &str,
    method: reqwest::Method,
    path: &str,
    token: &str,
) -> RequestBuilder {
    client
        .request(method, format!("{api}/{path}"))
        .bearer_auth(token)
}

async fn make_group_with_workers(
    env: &Env,
    title: &str,
    workers: usize,
) -> (String, String, Vec<(String, String)>) {
    let created = env
        .post(
            "groups",
            json!({"title": title, "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let gid = created["group"]["id"].as_str().unwrap().to_string();
    let leader_id = created["group"]["leader_agent_id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut seats = Vec::with_capacity(workers);
    for idx in 0..workers {
        let w = env
            .post(
                &format!("groups/{gid}/agents"),
                json!({"name": format!("W{idx}"), "harness": "codex", "model": "gpt-5"}),
                201,
            )
            .await;
        seats.push((
            w["agent"]["id"].as_str().unwrap().to_string(),
            w["lease_token"].as_str().unwrap().to_string(),
        ));
    }
    (gid, leader_id, seats)
}

async fn assign_task(env: &Env, gid: &str, aid: &str, title: &str) -> String {
    let res = env
        .post(
            &format!("groups/{gid}/tasks"),
            json!({
                "kind": "implement",
                "assignee_agent_id": aid,
                "title": title,
                "summary": "run",
                "wake": true,
            }),
            201,
        )
        .await;
    res["task"]["id"].as_str().unwrap().to_string()
}

async fn submit_task(env: &Env, gid: &str, tid: &str, token: &str, verdict: &str) {
    env.send(
        bearer(
            &env.client,
            &env.api,
            reqwest::Method::POST,
            &format!("groups/{gid}/tasks/{tid}/transition"),
            token,
        )
        .json(&json!({"action": "submit", "verdict": verdict, "wake": true})),
        200,
    )
    .await;
}

async fn agent_turns(env: &Env, gid: &str, aid: &str) -> Vec<Value> {
    let detail = env
        .send(
            env.client
                .get(format!("{}/groups/{gid}?turns_limit=50", env.api)),
            200,
        )
        .await;
    detail["turns"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["agent_id"].as_str() == Some(aid))
        .cloned()
        .collect()
}

async fn wait_turns(
    env: &Env,
    gid: &str,
    aid: &str,
    min_len: usize,
    max_wait: Duration,
) -> Vec<Value> {
    let start = std::time::Instant::now();
    loop {
        let turns = agent_turns(env, gid, aid).await;
        if turns.len() >= min_len {
            return turns;
        }
        assert!(
            start.elapsed() < max_wait,
            "timed out waiting for {min_len} turns on {aid}; got {}",
            turns.len()
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

fn store_trigger_task_id(state_dir: &std::path::Path, turn_id: &str) -> Option<String> {
    let db = Store::open(state_dir.join("workshop.db")).unwrap();
    db.list_turns(None)
        .unwrap()
        .into_iter()
        .find(|t| t.id.to_string() == turn_id)
        .and_then(|t| t.trigger_task_id.map(|id| id.to_string()))
}

#[tokio::test]
async fn wave_fanin_last_leaf_flushes_immediately_and_persists_trigger_task_id() {
    let env = setup_env_with(&[
        ("WORKSHOP_WAKE_COALESCE_MS", "0"),
        ("WORKSHOP_WAVE_FANIN_MS", "1500"),
        ("WORKSHOP_WAVE_FANIN_CAP_MS", "3000"),
    ]);
    let (gid, leader_id, workers) = make_group_with_workers(&env, "Wave", 3).await;
    let t1 = assign_task(&env, &gid, &workers[0].0, "Slice 1").await;
    let t2 = assign_task(&env, &gid, &workers[1].0, "Slice 2").await;
    let t3 = assign_task(&env, &gid, &workers[2].0, "Slice 3").await;

    let w0_turns = wait_turns(&env, &gid, &workers[0].0, 1, Duration::from_secs(3)).await;
    let w0_tid = w0_turns[0]["id"].as_str().unwrap();
    assert_eq!(w0_turns[0]["trigger_task_id"].as_str(), Some(t1.as_str()));
    assert_eq!(
        store_trigger_task_id(&env.state, w0_tid).as_deref(),
        Some(t1.as_str())
    );

    submit_task(&env, &gid, &t1, &workers[0].1, "done slice 1").await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert!(agent_turns(&env, &gid, &leader_id).await.is_empty());

    submit_task(&env, &gid, &t2, &workers[1].1, "done slice 2").await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert!(agent_turns(&env, &gid, &leader_id).await.is_empty());

    let flushed_at = std::time::Instant::now();
    submit_task(&env, &gid, &t3, &workers[2].1, "done slice 3").await;
    let leader_turns = wait_turns(&env, &gid, &leader_id, 1, Duration::from_millis(900)).await;
    assert!(flushed_at.elapsed() < Duration::from_millis(900));
    assert_eq!(leader_turns.len(), 1);
    let prompt = leader_turns[0]["prompt"].as_str().unwrap();
    assert!(prompt.contains("Slice 1") && prompt.contains("Slice 2") && prompt.contains("Slice 3"));
    let turn_id = leader_turns[0]["id"].as_str().unwrap();
    assert_eq!(
        leader_turns[0]["trigger_task_id"].as_str(),
        Some(t1.as_str())
    );
    assert_eq!(
        store_trigger_task_id(&env.state, turn_id).as_deref(),
        Some(t1.as_str())
    );
}

#[tokio::test]
async fn wave_fanin_sliding_window_respects_hard_cap() {
    let env = setup_env_with(&[
        ("WORKSHOP_WAKE_COALESCE_MS", "0"),
        ("WORKSHOP_WAVE_FANIN_MS", "300"),
        ("WORKSHOP_WAVE_FANIN_CAP_MS", "500"),
    ]);
    let (gid, leader_id, workers) = make_group_with_workers(&env, "CapWave", 3).await;
    let t1 = assign_task(&env, &gid, &workers[0].0, "Cap 1").await;
    let t2 = assign_task(&env, &gid, &workers[1].0, "Cap 2").await;
    let _t3 = assign_task(&env, &gid, &workers[2].0, "Cap 3").await;

    let started = std::time::Instant::now();
    submit_task(&env, &gid, &t1, &workers[0].1, "done cap 1").await;
    tokio::time::sleep(Duration::from_millis(160)).await;
    assert!(agent_turns(&env, &gid, &leader_id).await.is_empty());

    submit_task(&env, &gid, &t2, &workers[1].1, "done cap 2").await;
    tokio::time::sleep(Duration::from_millis(180)).await;
    assert!(agent_turns(&env, &gid, &leader_id).await.is_empty());

    let leader_turns = wait_turns(&env, &gid, &leader_id, 1, Duration::from_secs(2)).await;
    assert!(started.elapsed() >= Duration::from_millis(450));
    assert_eq!(leader_turns.len(), 1);
    let prompt = leader_turns[0]["prompt"].as_str().unwrap();
    assert!(prompt.contains("Cap 1") && prompt.contains("Cap 2"));
}

#[tokio::test]
async fn wave_fanin_exemptions_bypass_immediately() {
    let env = setup_env_with(&[
        ("WORKSHOP_WAKE_COALESCE_MS", "0"),
        ("WORKSHOP_WAVE_FANIN_MS", "500"),
        ("WORKSHOP_WAVE_FANIN_CAP_MS", "1000"),
    ]);
    let (gid, leader_id, workers) = make_group_with_workers(&env, "ExemptWave", 3).await;
    let t1 = assign_task(&env, &gid, &workers[0].0, "Normal 1").await;
    let t2 = assign_task(&env, &gid, &workers[1].0, "Blocked 2").await;
    let _t3 = assign_task(&env, &gid, &workers[2].0, "Open 3").await;

    submit_task(&env, &gid, &t1, &workers[0].1, "done normal 1").await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(agent_turns(&env, &gid, &leader_id).await.is_empty());

    let started = std::time::Instant::now();
    submit_task(
        &env,
        &gid,
        &t2,
        &workers[1].1,
        "blocked: waiting on external credential",
    )
    .await;
    let turns = wait_turns(&env, &gid, &leader_id, 1, Duration::from_millis(900)).await;
    assert!(started.elapsed() < Duration::from_millis(900));
    assert_eq!(turns.len(), 1);
    let prompt = turns[0]["prompt"].as_str().unwrap();
    assert!(prompt.contains("Normal 1") && prompt.contains("Blocked 2"));

    let (fgid, fleader, fworkers) = make_group_with_workers(&env, "FailedWave", 3).await;
    let f1 = assign_task(&env, &fgid, &fworkers[0].0, "Normal F1").await;
    let f2 = assign_task(&env, &fgid, &fworkers[1].0, "Failed F2").await;
    let _f3 = assign_task(&env, &fgid, &fworkers[2].0, "Open F3").await;
    submit_task(&env, &fgid, &f1, &fworkers[0].1, "done normal f1").await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(agent_turns(&env, &fgid, &fleader).await.is_empty());
    let failed_at = std::time::Instant::now();
    submit_task(&env, &fgid, &f2, &fworkers[1].1, "[failed] suite exited 1").await;
    let fturns = wait_turns(&env, &fgid, &fleader, 1, Duration::from_millis(900)).await;
    assert!(failed_at.elapsed() < Duration::from_millis(900));
    let fprompt = fturns[0]["prompt"].as_str().unwrap();
    assert!(fprompt.contains("Normal F1") && fprompt.contains("Failed F2"));

    let (cgid, cleader, cworkers) = make_group_with_workers(&env, "ChatWave", 2).await;
    let c1 = assign_task(&env, &cgid, &cworkers[0].0, "Normal C1").await;
    let _c2 = assign_task(&env, &cgid, &cworkers[1].0, "Open C2").await;
    submit_task(&env, &cgid, &c1, &cworkers[0].1, "done normal c1").await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(agent_turns(&env, &cgid, &cleader).await.is_empty());

    let chat_at = std::time::Instant::now();
    env.post(
        &format!("groups/{cgid}/posts"),
        json!({"author_agent_id": cworkers[0].0, "body": "status check", "mentions": ["Leader"], "wake": true}),
        201,
    )
    .await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(agent_turns(&env, &cgid, &cleader).await.is_empty());
    let cturns = wait_turns(&env, &cgid, &cleader, 1, Duration::from_millis(900)).await;
    assert!(chat_at.elapsed() >= Duration::from_millis(500));
    let cprompt = cturns[0]["prompt"].as_str().unwrap();
    assert!(cprompt.contains("Normal C1") && cprompt.contains("status check"));
    assert_eq!(cturns[0]["trigger_task_id"].as_str(), Some(c1.as_str()));
}

#[tokio::test]
async fn interaction_pending_uses_bounded_coalesce() {
    let env = setup_env_with(&[("WORKSHOP_WAKE_COALESCE_MS", "300")]);
    let (gid, leader_id, workers) = make_group_with_workers(&env, "InteractionWave", 1).await;
    let response = env
        .send(
            bearer(
                &env.client,
                &env.api,
                reqwest::Method::POST,
                "interactions",
                &workers[0].1,
            )
            .json(&json!({
                "source_group_id": gid,
                "title": "Routine input",
                "target": "leader",
                "schema": {"type": "object", "properties": {"ok": {"type": "boolean"}}}
            })),
            201,
        )
        .await;
    assert_eq!(response["interaction"]["status"], "pending");
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert!(agent_turns(&env, &gid, &leader_id).await.is_empty());
    let turns = wait_turns(&env, &gid, &leader_id, 1, Duration::from_secs(2)).await;
    assert!(
        turns[0]["prompt"]
            .as_str()
            .unwrap()
            .contains("Routine input")
    );
}

#[tokio::test]
async fn group_wake_set_emits_pi_light_watcher_hint_and_migrates_idempotently() {
    let env = setup_env();
    let (gid, leader_id, workers) = make_group_with_workers(&env, "WakeHints", 3).await;
    {
        let db = Store::open(env.state.join("workshop.db")).unwrap();
        for (aid, tag) in [
            (&workers[0].0, "secretary:deputy"),
            (&workers[1].0, "secretary:envoy"),
        ] {
            let mut agent = db.get_agent(aid.parse().unwrap()).unwrap().unwrap();
            agent.tags.push(tag.into());
            db.update_agent(&agent).unwrap();
        }
    }

    for target in [&leader_id, &workers[0].0, &workers[1].0] {
        let res = env
            .post(
                &format!("groups/{gid}/wakes"),
                json!({"delay_secs": 60, "note": "poll build", "agent_id": target}),
                201,
            )
            .await;
        let hint = res["hint"].as_str().unwrap();
        assert!(hint.contains("1x pi-light"));
        assert!(hint.contains("workshop scout"));
        assert!(hint.contains("--template pi-light"));
        assert!(hint.contains("system:leader"));
        assert!(hint.contains("secretary:deputy"));
        assert!(hint.contains("secretary:envoy"));
    }

    let worker_res = env
        .post(
            &format!("groups/{gid}/wakes"),
            json!({"delay_secs": 60, "note": "worker check", "agent_id": workers[2].0}),
            201,
        )
        .await;
    assert!(worker_res.get("hint").is_none());

    let long_res = env
        .post(
            &format!("groups/{gid}/wakes"),
            json!({"delay_secs": 7200, "note": "later reminder", "agent_id": leader_id}),
            201,
        )
        .await;
    assert!(long_res.get("hint").is_none());
}
