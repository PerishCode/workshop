use super::*;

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

fn read_last_pi_primer(root: &std::path::Path) -> String {
    let raw = fs::read_to_string(root.join("pi_spawns.jsonl")).unwrap();
    let rec: Value = serde_json::from_str(raw.lines().last().unwrap()).unwrap();
    let args = rec["args"].as_array().unwrap();
    let path = args
        .windows(2)
        .find(|w| w[0].as_str() == Some("--append-system-prompt"))
        .and_then(|w| w[1].as_str())
        .unwrap();
    fs::read_to_string(path).unwrap()
}

#[tokio::test]
async fn signals_permissions_provenance_primer_and_retire() {
    let env = setup_env();
    let initial = env
        .send(
            env.client.get(format!("{}/settings/feedback", env.api)),
            200,
        )
        .await;
    assert!(initial["feedback"]["group_id"].is_null());

    let work = env
        .post(
            "groups",
            json!({"title": "Work Group", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let work_gid = work["group"]["id"].as_str().unwrap().to_string();
    let worker = env
        .post(
            &format!("groups/{work_gid}/agents"),
            json!({"name": "Reporter", "harness": "pi", "model": "deepseek-chat"}),
            201,
        )
        .await;
    let worker_id = worker["agent"]["id"].as_str().unwrap().to_string();
    let worker_lease = worker["lease"]["id"].as_str().unwrap().to_string();
    let worker_tok = worker["lease_token"].as_str().unwrap().to_string();

    let prompt_before = read_last_pi_primer(&env.root);
    assert!(!prompt_before.contains("workshop report"));

    let feedback = env
        .post(
            "groups",
            json!({"title": "Feedback Sink", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let sink_gid = feedback["group"]["id"].as_str().unwrap().to_string();
    let sink_tok = feedback["lease_token"].as_str().unwrap().to_string();

    let (worker_cfg_code, _) = env
        .send_raw(
            bearer(
                &env.client,
                &env.api,
                reqwest::Method::PATCH,
                "settings/feedback",
                &worker_tok,
            )
            .json(&json!({"group_id": sink_gid})),
        )
        .await;
    assert_eq!(worker_cfg_code, 403);

    let configured = env
        .patch("settings/feedback", json!({"group_id": sink_gid}), 200)
        .await;
    assert_eq!(configured["feedback"]["group_id"], sink_gid);

    env.post(
        &format!("groups/{work_gid}/agents"),
        json!({"name": "ReporterAfter", "harness": "pi", "model": "deepseek-chat"}),
        201,
    )
    .await;
    let prompt_after = read_last_pi_primer(&env.root);
    assert!(prompt_after.contains("workshop report --kind context|tool|gap|friction"));

    env.post(
        &format!("groups/{sink_gid}/agents"),
        json!({"name": "Triager", "harness": "pi", "model": "deepseek-chat"}),
        201,
    )
    .await;
    let prompt_sink = read_last_pi_primer(&env.root);
    assert!(!prompt_sink.contains("workshop report"));

    let created = env
        .send(
            bearer(
                &env.client,
                &env.api,
                reqwest::Method::POST,
                "signals",
                &worker_tok,
            )
            .json(&json!({
                "kind": "tool",
                "title": "sqlctl slow on cold start",
                "detail": "took 18s",
                "target": "sqlctl",
            })),
            201,
        )
        .await;
    let sig = &created["signal"];
    let sig_id = sig["id"].as_str().unwrap().to_string();
    assert_eq!(sig["kind"], "tool");
    assert_eq!(sig["status"], "open");
    assert_eq!(sig["source_group_id"], work_gid);
    assert_eq!(sig["source_agent_id"], worker_id);
    assert_eq!(sig["source_lease_id"], worker_lease);
    assert_eq!(sig["source_harness"], "pi");
    assert_eq!(sig["source_model"], "deepseek-chat");

    let (worker_list_code, _) = env
        .send_raw(bearer(
            &env.client,
            &env.api,
            reqwest::Method::GET,
            "signals",
            &worker_tok,
        ))
        .await;
    assert_eq!(worker_list_code, 403);

    let (worker_patch_code, _) = env
        .send_raw(
            bearer(
                &env.client,
                &env.api,
                reqwest::Method::PATCH,
                &format!("signals/{sig_id}"),
                &worker_tok,
            )
            .json(&json!({"status": "dismissed"})),
        )
        .await;
    assert_eq!(worker_patch_code, 403);

    let listed = env
        .send(
            bearer(
                &env.client,
                &env.api,
                reqwest::Method::GET,
                "signals?status=open&kind=tool",
                &sink_tok,
            ),
            200,
        )
        .await;
    assert_eq!(listed["signals"].as_array().unwrap().len(), 1);
    assert_eq!(listed["signals"][0]["id"], sig_id);

    let triaged = env
        .send(
            bearer(
                &env.client,
                &env.api,
                reqwest::Method::PATCH,
                &format!("signals/{sig_id}"),
                &sink_tok,
            )
            .json(&json!({
                "status": "triaged",
                "resolution": "filed plane issue",
                "external_ref": "PLAT-42",
            })),
            200,
        )
        .await;
    assert_eq!(triaged["signal"]["status"], "triaged");
    assert_eq!(triaged["signal"]["external_ref"], "PLAT-42");

    let open_after = env
        .send(
            bearer(
                &env.client,
                &env.api,
                reqwest::Method::GET,
                "signals?status=open",
                &sink_tok,
            ),
            200,
        )
        .await;
    assert!(open_after["signals"].as_array().unwrap().is_empty());

    env.post(&format!("groups/{sink_gid}/retire"), json!({}), 200)
        .await;
    let after_retire = env
        .send(
            env.client.get(format!("{}/settings/feedback", env.api)),
            200,
        )
        .await;
    assert!(after_retire["feedback"]["group_id"].is_null());
}

#[tokio::test]
async fn secretary_dispatch_materials_and_plain_body_deliver() {
    let env = setup_env();
    let secretary = env
        .post(
            "groups",
            json!({"title":"Desk","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let secretary_id = secretary["group"]["id"].as_str().unwrap();
    let secretary_token = secretary["lease_token"].as_str().unwrap();
    env.patch("settings/secretary", json!({"group_id": secretary_id}), 200)
        .await;
    let target = env
        .post(
            "groups",
            json!({"title":"Target","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let target_id = target["group"]["id"].as_str().unwrap();
    let material = env
        .send(
            env.client
                .post(format!("{}/groups/{secretary_id}/materials", env.api))
                .bearer_auth(secretary_token)
                .json(&json!({"name":"brief","kind":"report","content":"source"})),
            201,
        )
        .await;
    assert!(material["material"]["author_agent_id"].is_string());
    let material_id = material["material"]["id"].as_str().unwrap();
    for body in [
        json!({"target_group_id":target_id,"summary":"ids","body":"body","material_ids":[material_id],"trigger":"immediate"}),
        json!({"target_group_id":target_id,"summary":"embedded","body":format!("see {material_id}"),"trigger":"immediate"}),
        json!({"target_group_id":target_id,"summary":"plain","body":"plain","trigger":"immediate"}),
    ] {
        env.send(
            env.client
                .post(format!("{}/secretary/dispatches", env.api))
                .bearer_auth(secretary_token)
                .json(&body),
            201,
        )
        .await;
    }
    let target_materials = env
        .send(
            env.client
                .get(format!("{}/groups/{target_id}/materials", env.api)),
            200,
        )
        .await;
    let materials = target_materials["materials"].as_array().unwrap();
    assert_eq!(materials.len(), 2);
    assert!(
        materials
            .iter()
            .all(|item| item["author_agent_id"].is_null())
    );
}
