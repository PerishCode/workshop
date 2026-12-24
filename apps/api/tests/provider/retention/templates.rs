use super::*;

#[tokio::test]
async fn builtin_codex_sol_standard_and_pi_check_templates_and_gates() {
    let env = setup_env();
    let list = env
        .send(env.client.get(format!("{}/templates", env.api)), 200)
        .await;
    let items = list["templates"].as_array().unwrap();
    let sol = items
        .iter()
        .find(|t| t["name"] == "codex-sol-standard")
        .expect("missing codex-sol-standard");
    assert_eq!(sol["harness"], "codex");
    assert_eq!(sol["model"], "gpt-6.2-sol");
    assert_eq!(sol["effort"], "high");
    assert_eq!(sol["tier"], "standard");
    assert_eq!(sol["builtin"], true);

    let check = items
        .iter()
        .find(|t| t["name"] == "pi-check")
        .expect("missing pi-check");
    assert_eq!(check["harness"], "pi");
    assert_eq!(check["model"], "deepseek-flash");
    assert_eq!(check["effort"], "medium");
    assert_eq!(check["tier"], "micro");
    assert_eq!(check["builtin"], true);

    let grp = env
        .post(
            "groups",
            json!({"title": "Templates", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let gid = grp["group"]["id"].as_str().unwrap();

    for kind in ["implement", "repair", "verify"] {
        let spawned = env
            .post(
                &format!("groups/{gid}/agents"),
                json!({"name": format!("Sol{kind}"), "template": "codex-sol-standard", "task_kind": kind}),
                201,
            )
            .await;
        assert_eq!(spawned["agent"]["model"], "gpt-6.2-sol");
        assert_eq!(spawned["agent"]["effort"], "high");
        assert_eq!(spawned["agent"]["tier"], "standard");
    }

    let (sol_inv, _) = env
        .post_raw(
            &format!("groups/{gid}/agents"),
            json!({"name": "SolInv", "template": "codex-sol-standard", "task_kind": "investigate"}),
        )
        .await;
    assert_eq!(sol_inv, 400);

    let (heavy_denied, _) = env
        .post_raw(
            &format!("groups/{gid}/agents"),
            json!({"name": "HeavyNoReason", "template": "codex-standard", "task_kind": "implement"}),
        )
        .await;
    assert_eq!(heavy_denied, 400);

    for kind in ["investigate", "verify"] {
        let spawned = env
            .post(
                &format!("groups/{gid}/agents"),
                json!({"name": format!("Check{kind}"), "template": "pi-check", "task_kind": kind, "worktree": false}),
                201,
            )
            .await;
        assert_eq!(spawned["agent"]["model"], "deepseek-flash");
        assert_eq!(spawned["agent"]["effort"], "medium");
        assert_eq!(spawned["agent"]["tier"], "micro");
    }

    for kind in ["implement", "repair"] {
        let (code, _) = env
            .post_raw(
                &format!("groups/{gid}/agents"),
                json!({"name": format!("CheckBad{kind}"), "template": "pi-check", "task_kind": kind}),
            )
            .await;
        assert_eq!(code, 400);
    }

    let (wt_code, _) = env
        .post_raw(
            &format!("groups/{gid}/agents"),
            json!({"name": "CheckWt", "template": "pi-check", "task_kind": "verify", "worktree": true}),
        )
        .await;
    assert_eq!(wt_code, 400);

    let (light_ver, _) = env
        .post_raw(
            &format!("groups/{gid}/agents"),
            json!({"name": "LightVer", "template": "pi-light", "task_kind": "verify"}),
        )
        .await;
    assert_eq!(light_ver, 400);
}
