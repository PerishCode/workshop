use super::*;

#[tokio::test]
async fn agent_browser_mutations_require_isolation_or_explicit_hijack() {
    let env = setup_env();
    let group = env
        .post(
            "groups",
            json!({"title": "Browser Guard Group", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let group_id = group["group"]["id"].as_str().unwrap();
    let agent = env
        .post(
            &format!("groups/{group_id}/agents"),
            json!({"name": "Browser Guard Agent", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let token = agent["lease_token"].as_str().unwrap();
    for command in ["navigate", "reload", "act"] {
        let request = env
            .client
            .post(format!("{}/browser/command", env.api))
            .bearer_auth(token)
            .json(&json!({"command": command}));
        let (code, raw) = env.send_raw(request).await;
        assert_eq!(code, 403, "{command}: {raw}");
        let body: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(body["error"], "operator_browser_hijack_blocked");
        assert_eq!(
            body["message"],
            "Refused: agent processes cannot mutate the operator's shared browser (navigate/reload/act). Use an isolated Playwright instance or a managed profile via 'workshop browser profile' / '--profile <name>'. Pass --hijack-operator-browser only for explicit operator-approved debugging."
        );
    }
    for body in [
        json!({"command": "navigate", "url": "https://example.test", "hijack_operator_browser": true}),
        json!({"command": "reload", "profile": "demo"}),
    ] {
        let request = env
            .client
            .post(format!("{}/browser/command", env.api))
            .bearer_auth(token)
            .json(&body);
        let (code, raw) = env.send_raw(request).await;
        assert_ne!(code, 403, "{body}: {raw}");
        assert!(code == 502 || code == 503, "{body}: {raw}");
    }
}
