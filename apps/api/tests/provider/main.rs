mod channel;
mod harness;
mod intake;
mod interact;
mod org;
mod policy;
mod readlimit;
mod retention;
mod runtime;

pub(crate) use harness::*;
pub(crate) use runtime::pi;

#[tokio::test]
async fn provider_crud_secrets_redaction_and_delete_guard() {
    let env = setup_env();
    let stream = env
        .client
        .get(format!("{}/stream?since_seq=0", env.api))
        .send()
        .await
        .unwrap();
    let mut feed = Feed(stream, Vec::new());
    let (bad_name, _) = env
        .post_raw(
            "providers",
            json!({"name": " ", "base_url": "https://relay.example/v1", "api_key": "sk-secret-1234"}),
        )
        .await;
    assert_eq!(bad_name, 400);
    let (bad_url, _) = env
        .post_raw(
            "providers",
            json!({"name": "bad-url", "base_url": "ftp://relay.example/v1", "api_key": "sk-secret-1234"}),
        )
        .await;
    assert_eq!(bad_url, 400);
    let (bad_harness, _) = env
        .post_raw(
            "providers",
            json!({"name": "bad-h", "harness": "antigravity", "base_url": "https://relay.example/v1", "api_key": "sk-secret-1234"}),
        )
        .await;
    assert_eq!(bad_harness, 400);
    let created = env
        .post(
            "providers",
            json!({"name": "relay-one", "base_url": "https://relay.example/v1", "api_key": "sk-secret-1234"}),
            201,
        )
        .await;
    let p = &created["provider"];
    let pid = p["id"].as_str().unwrap().to_string();
    assert_eq!(p["wire_api"], "responses");
    assert_eq!(p["has_api_key"], true);
    assert_eq!(p["api_key_hint"], "sk-…1234");
    assert!(p.get("api_key").is_none());
    let secrets_dir = env.state.join("secrets");
    let secrets_file = secrets_dir.join("providers.json");
    assert_eq!(
        fs::metadata(&secrets_dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(&secrets_file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let stored: Value = serde_json::from_str(&fs::read_to_string(&secrets_file).unwrap()).unwrap();
    assert_eq!(stored[&pid], "sk-secret-1234");

    let (dup_code, _) = env
        .post_raw(
            "providers",
            json!({"name": "relay-one", "base_url": "https://other.example/v1", "api_key": "sk-other-9999"}),
        )
        .await;
    assert_eq!(dup_code, 409);

    let listed = env
        .send(env.client.get(format!("{}/providers", env.api)), 200)
        .await;
    assert!(!listed.to_string().contains("sk-secret-1234"));

    let updated = env
        .patch(
            &format!("providers/{pid}"),
            json!({"wire_api": "chat", "api_key": "sk-rotated-5678"}),
            200,
        )
        .await;
    assert_eq!(updated["provider"]["wire_api"], "chat");
    assert_eq!(updated["provider"]["api_key_hint"], "sk-…5678");
    assert!(updated["provider"].get("api_key").is_none());

    let (bad_tpl_harness, _) = env
        .post_raw(
            "templates",
            json!({"name": "agy-p", "harness": "antigravity", "model": "gemini-3", "provider_id": pid}),
        )
        .await;
    assert_eq!(bad_tpl_harness, 400);

    let tpl = env
        .post(
            "templates",
            json!({"name": "codex-relay", "harness": "codex", "model": "gpt-5", "provider_id": pid}),
            201,
        )
        .await;
    let tid = tpl["template"]["id"].as_str().unwrap().to_string();
    assert_eq!(tpl["template"]["provider_id"], pid);

    let (del_guard_code, del_guard_body) = env
        .send_raw(env.client.delete(format!("{}/providers/{pid}", env.api)))
        .await;
    assert_eq!(del_guard_code, 409);
    assert!(del_guard_body.contains("codex-relay"), "{del_guard_body}");

    let kept = env
        .patch(&format!("templates/{tid}"), json!({"effort": "high"}), 200)
        .await;
    assert_eq!(kept["template"]["provider_id"], pid);

    let (bad_retarget, _) = env
        .patch_raw(
            &format!("templates/{tid}"),
            json!({"harness": "antigravity"}),
        )
        .await;
    assert_eq!(bad_retarget, 400);

    let cleared = env
        .patch(
            &format!("templates/{tid}"),
            json!({"provider_id": Value::Null}),
            200,
        )
        .await;
    assert_eq!(cleared["template"]["provider_id"], Value::Null);

    let rebound = env
        .patch(
            &format!("templates/{tid}"),
            json!({"provider_id": pid}),
            200,
        )
        .await;
    assert_eq!(rebound["template"]["provider_id"], pid);

    let cleared_flag = env
        .patch(
            &format!("templates/{tid}"),
            json!({"clear_provider": true}),
            200,
        )
        .await;
    assert_eq!(cleared_flag["template"]["provider_id"], Value::Null);

    env.send(
        env.client.delete(format!("{}/providers/{pid}", env.api)),
        200,
    )
    .await;
    let stored_after: Value =
        serde_json::from_str(&fs::read_to_string(&secrets_file).unwrap()).unwrap();
    assert!(stored_after.get(&pid).is_none());

    let ev_created = feed.next("provider_changed").await;
    assert!(!ev_created.contains("sk-secret-1234"));
    let ev_updated = feed.next("provider_changed").await;
    assert!(!ev_updated.contains("sk-rotated-5678"));
    let ev_deleted = feed.next("provider_deleted").await;
    assert!(ev_deleted.contains(&pid));
}

#[tokio::test]
async fn agent_provider_inheritance_isolation_rebind_and_missing_secret() {
    let env = setup_env();
    let p = env
        .post(
            "providers",
            json!({
                "name": "relay-live",
                "base_url": "https://relay.live/v1",
                "wire_api": "chat",
                "api_key": "sk-custom-live-9999"
            }),
            201,
        )
        .await;
    let pid = p["provider"]["id"].as_str().unwrap().to_string();

    let tpl = env
        .post(
            "templates",
            json!({"name": "codex-live", "harness": "codex", "model": "gpt-5", "provider_id": pid}),
            201,
        )
        .await;
    let tid = tpl["template"]["id"].as_str().unwrap().to_string();

    let group = env
        .post(
            "groups",
            json!({"title": "Provider test", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let gid = group["group"]["id"].as_str().unwrap().to_string();

    let spawns_path = env.root.join("spawns.jsonl");
    let spawns = wait_spawns(&spawns_path, 1).await;
    assert_eq!(spawns[0]["name"], "Leader");
    assert_eq!(spawns[0]["openai_key"], "ambient-oai-key");
    assert_eq!(spawns[0]["provider_key"], Value::Null);

    let worker = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "RelayWorker", "template_id": tid, "task_kind": "implement"}),
            201,
        )
        .await;
    let aid = worker["agent"]["id"].as_str().unwrap().to_string();
    assert_eq!(worker["agent"]["provider_id"], pid);

    let spawns = wait_spawns(&spawns_path, 2).await;
    let rec = &spawns[1];
    assert_eq!(rec["name"], "RelayWorker");
    assert_eq!(rec["provider_key"], "sk-custom-live-9999");
    assert_eq!(rec["openai_key"], Value::Null);
    assert_eq!(rec["openai_base"], Value::Null);
    let expected_home = env.state.join("runtime/codex").join(&pid);
    assert_eq!(
        rec["codex_home"].as_str().unwrap(),
        expected_home.to_str().unwrap()
    );
    let args = rec["args"].as_array().unwrap();
    assert!(
        args.iter()
            .any(|v| v.as_str() == Some("model_provider=\"workshop\""))
    );
    assert!(
        args.iter()
            .all(|v| !v.as_str().unwrap_or("").contains("sk-custom-live-9999"))
    );

    let rebind = format!("groups/{gid}/agents/{aid}/rebind");
    let cleared = env
        .post(&rebind, json!({"clear_provider": true}), 200)
        .await;
    assert_eq!(cleared["agent"]["provider_id"], Value::Null);
    let spawns = wait_spawns(&spawns_path, 3).await;
    let rec3 = &spawns[2];
    assert_eq!(rec3["provider_key"], Value::Null);
    assert_eq!(rec3["openai_key"], "ambient-oai-key");
    let args3 = rec3["args"].as_array().unwrap();
    assert!(
        args3
            .iter()
            .all(|v| v.as_str() != Some("model_provider=\"workshop\""))
    );
    fs::remove_file(env.state.join("secrets/providers.json")).unwrap();
    let broken = json!({"name": "BrokenWorker", "template_id": tid, "task_kind": "implement"});
    let (missing_code, missing_body) = env.post_raw(&format!("groups/{gid}/agents"), broken).await;
    assert_eq!(missing_code, 400, "{missing_body}");
    assert!(
        missing_body.contains("provider credentials missing"),
        "{missing_body}"
    );
}
