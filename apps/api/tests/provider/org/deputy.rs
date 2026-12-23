use super::*;
use reqwest::Method;

fn bearer(env: &Env, method: Method, path: &str, token: &str) -> RequestBuilder {
    env.client
        .request(method, format!("{}/{path}", env.api))
        .bearer_auth(token)
}

#[tokio::test]
async fn deputy_scoped_light_investigate_spawn_task_and_retire_policy() {
    let env = setup_env();
    let sec = env
        .post(
            "groups",
            json!({"title": "Office", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let sec_id = sec["group"]["id"].as_str().unwrap().to_string();
    let leader_id = sec["group"]["leader_agent_id"]
        .as_str()
        .unwrap()
        .to_string();
    env.patch("settings/secretary", json!({"group_id": sec_id}), 200)
        .await;

    let other = env
        .post(
            "groups",
            json!({"title": "Team", "harness": "codex", "model": "gpt-5"}),
            201,
        )
        .await;
    let other_id = other["group"]["id"].as_str().unwrap().to_string();

    let deputy = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({
                "name": "DepOne",
                "tags": ["secretary:deputy"],
                "harness": "codex",
                "model": "gpt-5",
                "task_kind": "implement"
            }),
            201,
        )
        .await;
    let dep_id = deputy["agent"]["id"].as_str().unwrap().to_string();
    let dep_tok = deputy["lease_token"].as_str().unwrap().to_string();

    let peer = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({
                "name": "DepTwo",
                "tags": ["secretary:deputy"],
                "harness": "codex",
                "model": "gpt-5",
                "task_kind": "implement"
            }),
            201,
        )
        .await;
    let peer_id = peer["agent"]["id"].as_str().unwrap().to_string();

    let standing = env
        .post(
            &format!("groups/{sec_id}/agents"),
            json!({
                "name": "OtherLeaf",
                "template": "codex-light",
                "task_kind": "investigate"
            }),
            201,
        )
        .await;
    let standing_id = standing["agent"]["id"].as_str().unwrap().to_string();

    let cases = [
        (
            format!("groups/{sec_id}/agents"),
            json!({
                "name": "WtLeaf",
                "template": "codex-light",
                "task_kind": "investigate",
                "worktree": true
            }),
        ),
        (
            format!("groups/{sec_id}/agents"),
            json!({
                "name": "BranchLeaf",
                "template": "codex-light",
                "task_kind": "investigate",
                "branch": "feat/nope"
            }),
        ),
        (
            format!("groups/{sec_id}/agents"),
            json!({
                "name": "ImplLeaf",
                "template": "codex-light",
                "task_kind": "implement"
            }),
        ),
        (
            format!("groups/{sec_id}/agents"),
            json!({
                "name": "StdLeaf",
                "template": "agy-standard",
                "task_kind": "investigate"
            }),
        ),
        (
            format!("groups/{sec_id}/agents"),
            json!({
                "name": "HeavyLeaf",
                "template": "codex-standard",
                "task_kind": "investigate",
                "tier_reason": "testing heavy reject for deputy"
            }),
        ),
        (
            format!("groups/{sec_id}/agents"),
            json!({
                "name": "NeonLeaf",
                "template": "agy-neon-standard",
                "task_kind": "investigate"
            }),
        ),
        (
            format!("groups/{sec_id}/agents"),
            json!({
                "name": "SpoofDep",
                "template": "codex-light",
                "task_kind": "investigate",
                "tags": ["secretary:deputy"]
            }),
        ),
        (
            format!("groups/{other_id}/agents"),
            json!({
                "name": "CrossLeaf",
                "template": "codex-light",
                "task_kind": "investigate"
            }),
        ),
    ];
    for (path, body) in cases {
        let (code, text) = env
            .send_raw(bearer(&env, Method::POST, &path, &dep_tok).json(&body))
            .await;
        assert_eq!(code, 403, "{path} {body}: {text}");
    }

    let own = env
        .send(
            bearer(
                &env,
                Method::POST,
                &format!("groups/{sec_id}/agents"),
                &dep_tok,
            )
            .json(&json!({
                "name": "ReadLeaf",
                "template": "codex-light",
                "task_kind": "investigate",
                "worktree": false,
                "tags": [format!("spawned_by:{peer_id}")]
            })),
            201,
        )
        .await;
    let own_id = own["agent"]["id"].as_str().unwrap().to_string();
    let own_tok = own["lease_token"].as_str().unwrap().to_string();
    let tags: Vec<&str> = own["agent"]["tags"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(tags.contains(&"read-only"));
    assert!(tags.contains(&format!("spawned_by:{dep_id}").as_str()));
    assert!(!tags.contains(&format!("spawned_by:{peer_id}").as_str()));

    let task = env
        .send(
            bearer(
                &env,
                Method::POST,
                &format!("groups/{sec_id}/tasks"),
                &dep_tok,
            )
            .json(&json!({
                "kind": "investigate",
                "assignee_agent_id": own_id,
                "title": "Read check",
                "summary": "inspect only",
                "wake": false
            })),
            201,
        )
        .await;
    let tid = task["task"]["id"].as_str().unwrap().to_string();
    env.send(
        bearer(
            &env,
            Method::POST,
            &format!("groups/{sec_id}/tasks/{tid}/progress"),
            &dep_tok,
        )
        .json(&json!({"status_note": "running"})),
        200,
    )
    .await;
    env.send(
        bearer(
            &env,
            Method::POST,
            &format!("groups/{sec_id}/tasks/{tid}/transition"),
            &own_tok,
        )
        .json(&json!({"action": "submit", "verdict": "done"})),
        200,
    )
    .await;
    env.send(
        bearer(
            &env,
            Method::POST,
            &format!("groups/{sec_id}/tasks/{tid}/transition"),
            &dep_tok,
        )
        .json(&json!({"action": "verify", "settle": true, "keep_agent": true})),
        200,
    )
    .await;

    for target in [&leader_id, &peer_id, &standing_id] {
        let path = format!("groups/{sec_id}/agents/{target}/retire");
        let req = bearer(&env, Method::POST, &path, &dep_tok).json(&json!({}));
        let (code, text) = env.send_raw(req).await;
        assert_eq!(code, 403, "retire {target}: {text}");
    }

    let retired = env
        .send(
            bearer(
                &env,
                Method::POST,
                &format!("groups/{sec_id}/agents/{own_id}/retire"),
                &dep_tok,
            )
            .json(&json!({})),
            200,
        )
        .await;
    assert_eq!(retired["retired"], true);
}
