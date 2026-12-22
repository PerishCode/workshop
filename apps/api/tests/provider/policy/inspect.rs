use super::*;

#[tokio::test]
async fn p54_group_labels_crud_filter_brief_and_radar() {
    let env = setup_env();
    let sec = group(&env, "SecDesk").await;
    let sec_id = text(&sec, "/group/id");
    let sec_tok = text(&sec, "/lease_token");
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;

    let (bad_code, _) = env
        .post_raw(
            "groups",
            json!({
                "title": "BadLabel",
                "harness": "codex",
                "model": "gpt-5",
                "labels": ["bad label!"],
            }),
        )
        .await;
    assert_eq!(bad_code, 400);

    let too_many: Vec<String> = (0..17).map(|i| format!("lbl-{i}")).collect();
    let (max_code, _) = env
        .post_raw(
            "groups",
            json!({
                "title": "TooMany",
                "harness": "codex",
                "model": "gpt-5",
                "labels": too_many,
            }),
        )
        .await;
    assert_eq!(max_code, 400);

    let ops = env
        .post(
            "groups",
            json!({
                "title": "ResidentOps",
                "harness": "codex",
                "model": "gpt-5",
                "labels": ["Resident", "domain:warehouse", "resident"],
            }),
            201,
        )
        .await;
    let ops_id = text(&ops, "/group/id");
    let ops_tok = text(&ops, "/lease_token");
    assert_eq!(
        ops["group"]["labels"],
        json!(["domain:warehouse", "resident"])
    );

    let other = group(&env, "Other").await;
    let other_tok = text(&other, "/lease_token");

    let worker = env
        .post(
            &format!("groups/{ops_id}/agents"),
            json!({"name": "Scout", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let worker_tok = text(&worker, "/lease_token");

    let (worker_code, _) = env
        .send_raw(
            authed(
                &env,
                Method::PATCH,
                &format!("groups/{ops_id}"),
                &worker_tok,
            )
            .json(&json!({"add_labels": ["inspect:auto"]})),
        )
        .await;
    assert_eq!(worker_code, 403);

    let (sibling_code, _) = env
        .send_raw(
            authed(&env, Method::PATCH, &format!("groups/{ops_id}"), &other_tok)
                .json(&json!({"add_labels": ["inspect:auto"]})),
        )
        .await;
    assert_eq!(sibling_code, 403);

    let by_leader = env
        .send(
            authed(&env, Method::PATCH, &format!("groups/{ops_id}"), &ops_tok).json(
                &json!({"add_labels": ["inspect:auto"], "remove_labels": ["domain:warehouse"]}),
            ),
            200,
        )
        .await;
    assert_eq!(
        by_leader["group"]["labels"],
        json!(["inspect:auto", "resident"])
    );

    let by_sec = env
        .send(
            authed(&env, Method::PATCH, &format!("groups/{ops_id}"), &sec_tok)
                .json(&json!({"labels": ["resident", "domain:ops"]})),
            200,
        )
        .await;
    assert_eq!(by_sec["group"]["labels"], json!(["domain:ops", "resident"]));

    let (bad_patch, _) = env
        .patch_raw(&format!("groups/{ops_id}"), json!({"add_labels": ["-bad"]}))
        .await;
    assert_eq!(bad_patch, 400);

    let filtered = env
        .send(
            env.client.get(format!("{}/groups?label=RESIDENT", env.api)),
            200,
        )
        .await;
    let ids: Vec<&str> = filtered["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![ops_id.as_str()]);

    let (bad_filter, _) = env
        .send_raw(env.client.get(format!("{}/groups?label=bad!lbl", env.api)))
        .await;
    assert_eq!(bad_filter, 400);

    let brief = env
        .send(
            env.client
                .get(format!("{}/groups/{ops_id}?brief=true", env.api)),
            200,
        )
        .await;
    assert_eq!(brief["group"]["labels"], json!(["domain:ops", "resident"]));

    let radar = env
        .send(authed(&env, Method::GET, "secretary/radar", &sec_tok), 200)
        .await;
    let row = radar["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == ops_id)
        .unwrap();
    assert_eq!(row["labels"], json!(["domain:ops", "resident"]));
}

#[tokio::test]
async fn p54_manual_inspect_ephemeral_pi_light_and_pulse_summary() {
    let env = setup_env();
    let sec = group(&env, "SecDesk").await;
    let sec_id = text(&sec, "/group/id");
    let sec_tok = text(&sec, "/lease_token");
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;

    env.post(
        "templates",
        json!({
            "name": "pi-light",
            "harness": "pi",
            "tier": "light",
            "model": "pi-mini",
            "effort": "low",
        }),
        201,
    )
    .await;

    let target = env
        .post(
            "groups",
            json!({
                "title": "Warehouse",
                "harness": "codex",
                "model": "gpt-5",
                "labels": ["resident"],
            }),
            201,
        )
        .await;
    let target_id = text(&target, "/group/id");
    let target_tok = text(&target, "/lease_token");

    assert_eq!(
        as_post(
            &env,
            &target_tok,
            "secretary/inspect",
            json!({"group_id": target_id})
        )
        .await,
        403
    );
    assert_eq!(
        as_post(
            &env,
            &sec_tok,
            "secretary/inspect",
            json!({"group_id": sec_id})
        )
        .await,
        400
    );

    let started = env
        .send(
            authed(&env, Method::POST, "secretary/inspect", &sec_tok)
                .json(&json!({"group_id": target_id})),
            201,
        )
        .await;
    let insp = &started["inspection"];
    assert_eq!(insp["group_id"], target_id);
    assert_eq!(insp["trigger"], "manual");
    assert_eq!(insp["status"], "running");
    let first_agent = text(&started, "/inspection/inspector_agent_id");

    let pi_spawns = wait_spawns(&env.root.join("pi_spawns.jsonl"), 1).await;
    assert!(
        pi_spawns[0]["name"]
            .as_str()
            .unwrap()
            .starts_with("inspect-")
    );

    let target_agents = env
        .send(
            env.client
                .get(format!("{}/groups/{target_id}/agents", env.api)),
            200,
        )
        .await;
    assert_eq!(target_agents["agents"].as_array().unwrap().len(), 1);

    assert_eq!(
        as_post(
            &env,
            &sec_tok,
            "secretary/inspect",
            json!({"group_id": target_id})
        )
        .await,
        409
    );

    let forced = env
        .send(
            authed(&env, Method::POST, "secretary/inspect", &sec_tok)
                .json(&json!({"group_id": target_id, "force": true})),
            201,
        )
        .await;
    assert_eq!(forced["inspection"]["status"], "running");
    assert_ne!(text(&forced, "/inspection/inspector_agent_id"), first_agent);

    let (denied_list, _) = env
        .send_raw(authed(
            &env,
            Method::GET,
            "secretary/inspections?limit=10",
            &target_tok,
        ))
        .await;
    assert_eq!(denied_list, 403);

    let listed = env
        .send(
            authed(
                &env,
                Method::GET,
                "secretary/inspections?limit=10",
                &sec_tok,
            ),
            200,
        )
        .await;
    assert_eq!(listed["inspections"].as_array().unwrap().len(), 2);

    {
        let db = Store::open(env.state.join("workshop.db")).unwrap();
        let now = OffsetDateTime::now_utc();
        let mat_id = MaterialId::new();
        db.create_inspection(&GroupInspection {
            id: GroupInspection::new_id(),
            group_id: target_id.parse().unwrap(),
            trigger: INSPECTION_TRIGGER_PERIODIC.into(),
            status: INSPECTION_STATUS_COMPLETED.into(),
            inspector_agent_id: None,
            material_id: Some(mat_id),
            summary: Some("x".repeat(300)),
            started_at: now,
            ended_at: Some(now),
        })
        .unwrap();
    }

    let pulse = env
        .send(
            authed(
                &env,
                Method::GET,
                "secretary/pulse?include_quota=false",
                &sec_tok,
            ),
            200,
        )
        .await;
    assert!(serde_json::to_vec(&pulse).unwrap().len() < 12_288);
    let recent = pulse["recent_inspections"].as_array().unwrap();
    assert_eq!(recent.len(), 2);
    assert!(
        recent
            .iter()
            .all(|r| matches!(r["status"].as_str(), Some("completed" | "running")))
    );
    let completed = recent.iter().find(|r| r["status"] == "completed").unwrap();
    assert!(completed["material_id"].is_string());
    assert!(completed["summary"].as_str().unwrap().chars().count() <= 160);
}

#[tokio::test]
async fn feedback_routes_to_platform_forge_accepts_global_and_attaches_material() {
    let env = setup_env();
    let sec = group(&env, "Sec").await;
    let sec_gid = text(&sec, "/group/id");
    let sec_leader = text(&sec, "/leader/id");
    let sec_tok = text(&sec, "/lease_token");
    env.patch("settings/secretary", json!({"group_id": sec_gid}), 200)
        .await;
    let forge = env
        .post(
            &format!("groups/{sec_gid}/agents"),
            json!({
                "name": "forge",
                "harness": "codex",
                "model": "gpt-5",
                "tags": ["domain:platform"]
            }),
            201,
        )
        .await;
    let forge_id = text(&forge, "/agent/id");

    let payload = json!({
        "anchor": {
            "scope": "element",
            "group_id": null,
            "group_title": "",
            "route": "#/dashboard",
            "selector": "header > nav > button.active",
            "component": "header › nav › Channels",
            "html": "<button class=\"active\">Channels</button>",
            "bounds": "96x28 @ (240,12)",
            "styles": "display:inline-flex; font-size:12px"
        },
        "comment": "Spacing on active nav tab feels cramped"
    });
    env.send(
        authed(&env, Method::POST, "secretary/feedback", &sec_tok).json(&payload),
        403,
    )
    .await;
    env.post(
        "secretary/feedback",
        json!({"anchor": payload["anchor"], "comment": "   "}),
        400,
    )
    .await;

    let first = env.post("secretary/feedback", payload.clone(), 201).await;
    assert_eq!(first["agent_id"], forge_id);
    assert_eq!(first["agent_name"], "forge");
    assert_eq!(first["secretary_group_id"], sec_gid);
    assert_ne!(text(&first, "/agent_id"), sec_leader);
    let title = text(&first, "/task/title");
    assert!(title.starts_with("[Feedback] Global Workbench › header › nav › Channels — "));
    assert_eq!(first["task"]["assignee_agent_id"], forge_id);
    let mat_id = text(&first, "/material_id");
    assert_eq!(first["task"]["material_ids"], json!([mat_id]));

    let alias_url = env.api.replace("/api/v1", "/api/secretary/feedback");
    let second = env
        .send(env.client.post(alias_url).json(&payload), 201)
        .await;
    assert_eq!(second["agent_id"], forge_id);

    let show = env
        .send(env.client.get(format!("{}/groups/{sec_gid}", env.api)), 200)
        .await;
    let mat = show["materials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == mat_id)
        .unwrap();
    assert_eq!(mat["kind"], "evidence");
    let body = mat["content"].as_str().unwrap();
    for needle in [
        "Spacing on active nav tab feels cramped",
        "#/dashboard",
        "header › nav › Channels",
        "header > nav > button.active",
        "96x28 @ (240,12)",
        "display:inline-flex; font-size:12px",
        "<button class=\"active\">Channels</button>",
    ] {
        assert!(body.contains(needle), "missing {needle} in evidence");
    }
    let post = show["posts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["system_event"] == "feedback" && p["material_ids"] == json!([mat_id]))
        .unwrap();
    assert_eq!(post["woke_agent_ids"], json!([forge_id]));
    let leader_turns = show["turns"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["agent_id"] == sec_leader)
        .count();
    assert_eq!(leader_turns, 0);

    let seat_url = format!("groups/{sec_gid}/agents");
    let mut ids = Vec::new();
    for name in ["atlas", "ghost"] {
        let req = json!({"name": name, "harness": "codex", "model": "gpt-5"});
        ids.push(text(&env.post(&seat_url, req, 201).await, "/agent/id"));
    }
    let (atlas_id, ghost_id) = (&ids[0], &ids[1]);
    let retire_url = format!("{seat_url}/{ghost_id}/retire");
    env.post(&retire_url, json!({}), 200).await;

    let anchor = &payload["anchor"];
    let b1 = json!({"anchor": anchor, "comment": "By id", "target_agent_id": atlas_id});
    let by_id = env.post("secretary/feedback", b1, 201).await;
    assert_eq!(by_id["agent_id"], *atlas_id);
    assert_eq!(by_id["task"]["assignee_agent_id"], *atlas_id);
    let atlas_mat = text(&by_id, "/material_id");
    let b2 = json!({"anchor": anchor, "comment": "By name", "target_agent": "ATLAS"});
    let by_name = env.post("secretary/feedback", b2, 201).await;
    assert_eq!(by_name["agent_id"], *atlas_id);
    for bad in [
        json!({"anchor": anchor, "comment": "Retired", "target_agent_id": ghost_id}),
        json!({"anchor": anchor, "comment": "Unknown", "target_agent": "nobody"}),
    ] {
        env.post("secretary/feedback", bad, 400).await;
    }
    let url = format!("{}/groups/{sec_gid}", env.api);
    let show2 = env.send(env.client.get(url), 200).await;
    let posts = show2["posts"].as_array().unwrap();
    let p = posts
        .iter()
        .find(|p| p["system_event"] == "feedback" && p["material_ids"] == json!([atlas_mat]))
        .unwrap();
    assert_eq!(p["woke_agent_ids"], json!([atlas_id]));
}

#[tokio::test]
async fn p58_preferences_dashboard_tabs() {
    let env = setup_env();
    let url = format!("{}/preferences", env.api);
    for tab in ["overview", "telemetry", "operations", "governance"] {
        let req = env.client.patch(&url).json(&json!({"dashboard_tab": tab}));
        let patched = env.send(req, 200).await;
        assert_eq!(patched["preferences"]["dashboard_tab"], tab);
        let loaded = env.send(env.client.get(&url), 200).await;
        assert_eq!(loaded["preferences"]["dashboard_tab"], tab);
    }
    for invalid in ["channels", "bogus"] {
        let bad = env
            .client
            .patch(&url)
            .json(&json!({"dashboard_tab": invalid}));
        let (bad_code, _) = env.send_raw(bad).await;
        assert_eq!(bad_code, 400);
    }
    let leg = env
        .client
        .patch(&url)
        .json(&json!({"group_dashboard_tab": "governance"}));
    let legacy = env.send(leg, 200).await;
    assert_eq!(legacy["preferences"]["group_dashboard_tab"], "governance");
}
