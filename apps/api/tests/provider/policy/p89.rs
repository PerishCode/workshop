use super::*;

#[tokio::test]
async fn p89_spawn_contract_matrix() {
    let env = setup_env();
    let group = group(&env, "P89").await;
    let gid = text(&group, "/group/id");
    let missing = env
        .post_raw(&format!("groups/{gid}/agents"), json!({"name": "Missing"}))
        .await;
    assert_eq!(missing.0, 400);
    assert!(missing.1.contains("micro: pi-light"));
    assert!(missing.1.contains("live 7d remaining: Codex"));
    assert!(missing.1.contains("next light:"));
    for kind in ["implement", "repair", "verify"] {
        let response = env
            .post_raw(
                &format!("groups/{gid}/agents"),
                json!({"name": format!("Bad{kind}"), "template": "pi-light", "task_kind": kind}),
            )
            .await;
        assert_eq!(response.0, 400);
    }
    let allowed = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "Poll", "template": "pi-light", "task_kind": "investigate"}),
            201,
        )
        .await;
    assert_eq!(allowed["agent"]["tier"], "micro");
    for (name, template) in [("CodexInv", "codex-light"), ("AgyInv", "agy-light")] {
        env.post(
            &format!("groups/{gid}/agents"),
            json!({"name": name, "template": template, "task_kind": "investigate"}),
            201,
        )
        .await;
    }
    let denied = env
        .post_raw(
            &format!("groups/{gid}/agents"),
            json!({"name": "StdInv", "template": "agy-standard", "task_kind": "investigate"}),
        )
        .await;
    assert_eq!(denied.0, 400);
    env.post(
        &format!("groups/{gid}/agents"),
        json!({"name": "StdInvOk", "template": "agy-standard", "task_kind": "investigate", "tier_reason": "multi module analysis"}),
        201,
    )
    .await;
    let heavy = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "HeavyOk", "template": "codex-standard", "task_kind": "implement", "tier_reason": "heavy backend surgery"}),
            201,
        )
        .await;
    assert!(
        heavy["routing_hint"]
            .as_str()
            .is_some_and(|s| s.contains("recommend"))
    );
}
