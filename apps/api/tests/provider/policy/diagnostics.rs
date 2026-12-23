use super::*;
use reqwest::Method;

fn event(detail: &str) -> Value {
    json!({"at":"2026-12-22T00:00:00Z","kind":"freeze","route":"/safe?token=hidden","detail":detail})
}

#[tokio::test]
async fn diagnostics_ingest_redacts_and_limits() {
    let env = setup_env();
    let body = json!({"session_id":"client","events":[event("Bearer abc123 password=hunter2") ]});
    let result = env.post("diagnostics/client", body, 200).await;
    assert_eq!(result["accepted"], 1);
    let raw = fs::read_to_string(env.state.join("diagnostics/client-freeze.jsonl")).unwrap();
    assert!(!raw.contains("abc123"));
    assert!(!raw.contains("hunter2"));
    assert!(!raw.contains("token=hidden"));
    let result = env
        .send(
            env.client.get(format!(
                "{}/diagnostics/client?limit=1&kind=freeze",
                env.api
            )),
            200,
        )
        .await;
    assert_eq!(result["count"], 1);
    assert_eq!(result["entries"][0]["session_id"], "client");
    assert!(result["entries"][0]["received_at"].is_string());
    let events = (0..100).map(|_| event("bounded")).collect::<Vec<_>>();
    for _ in 0..21 {
        env.post(
            "diagnostics/client",
            json!({"session_id":"bulk","events":events}),
            200,
        )
        .await;
    }
    let raw = fs::read_to_string(env.state.join("diagnostics/client-freeze.jsonl")).unwrap();
    assert!(raw.lines().count() <= 2_000);
    assert!(raw.len() <= 2 * 1024 * 1024);
}

#[tokio::test]
async fn diagnostics_rejects_bad_input_and_ordinary_lease() {
    let env = setup_env();
    let (code, _) = env
        .post_raw(
            "diagnostics/client",
            json!({"session_id":"client","events":[event("x")],"extra":true}),
        )
        .await;
    assert_eq!(code, 200);
    let (code, _) = env
        .post_raw(
            "diagnostics/client",
            json!({"session_id":"client","events":[{"at":"now","kind":"unknown"}]}),
        )
        .await;
    assert_eq!(code, 400);
    let group = env
        .post(
            "groups",
            json!({"title":"Worker","harness":"codex","model":"gpt-5"}),
            201,
        )
        .await;
    let token = group["lease_token"].as_str().unwrap();
    let response = env
        .client
        .request(Method::GET, format!("{}/diagnostics/client", env.api))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 403);
}

#[tokio::test]
async fn quota_snapshots_policy_allows_operator_and_secretary() {
    let env = setup_env();
    let operator = env
        .send(
            env.client
                .get(format!("{}/quota/snapshots?limit=1", env.api)),
            200,
        )
        .await;
    assert_eq!(operator["count"].as_u64(), Some(0));
    let secretary = group(&env, "Secretary").await;
    let secretary_id = text(&secretary, "/group/id");
    let secretary_token = text(&secretary, "/lease_token");
    env.patch("settings/secretary", json!({"group_id": secretary_id}), 200)
        .await;
    assert_eq!(
        env.send(
            authed(
                &env,
                Method::GET,
                "quota/snapshots?limit=1",
                &secretary_token
            ),
            200
        )
        .await["count"]
            .as_u64(),
        Some(0)
    );
    let worker = group(&env, "Worker").await;
    let worker_token = text(&worker, "/lease_token");
    let (code, _) = env
        .send_raw(authed(
            &env,
            Method::GET,
            "quota/snapshots?limit=1",
            &worker_token,
        ))
        .await;
    assert_eq!(code, 403);
}

#[tokio::test]
async fn p85_scout_auto_settle_retires_and_wakes_leader() {
    let env = setup_env();
    let grp = group(&env, "ScoutAuto").await;
    let gid = text(&grp, "/group/id");
    let leader_id = text(&grp, "/leader/id");
    let leader_tok = text(&grp, "/lease_token");
    let mat = env
        .send(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/materials"),
                &leader_tok,
            )
            .json(&json!({"name": "findings", "kind": "report", "content": "ok"})),
            201,
        )
        .await;
    let mid = text(&mat, "/material/id");
    let scout = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "solo-scout", "harness": "pi", "model": "gpt-5", "tags": ["scout", "read-only"], "worktree": false}),
            201,
        )
        .await;
    let sid = text(&scout, "/agent/id");
    let stok = text(&scout, "/lease_token");
    let task = env
        .send(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/tasks"),
                &leader_tok,
            )
            .json(&json!({
                "kind": "investigate",
                "assignee_agent_id": sid,
                "title": "probe",
                "summary": "read-only check",
                "wake": false
            })),
            201,
        )
        .await;
    let tid = text(&task, "/task/id");
    let submitted = env
        .send(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/tasks/{tid}/transition"),
                &stok,
            )
            .json(&json!({"action": "submit", "wake": true, "verdict": "found", "material_ids": [mid]})),
            200,
        )
        .await;
    assert_eq!(submitted["auto_settled"], true);
    assert_eq!(submitted["task"]["status"], "settled");
    assert_eq!(submitted["task"]["phase"], "done");
    assert!(submitted["task"]["settled_at"].is_string());
    let detail = env
        .send(
            authed(
                &env,
                Method::GET,
                &format!("groups/{gid}?include_retired=true"),
                &leader_tok,
            ),
            200,
        )
        .await;
    let retired = detail["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == sid)
        .unwrap();
    assert!(retired["retired_at"].is_string());
    assert_eq!(
        retired["retire_reason"],
        "read-only scout auto-settled on submit"
    );
    let post = detail["posts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["system_event"] == "task_submitted")
        .unwrap();
    assert_eq!(post["woke_agent_ids"], json!([leader_id]));
    assert_eq!(post["material_ids"], json!([mid]));

    let fanout = env
        .post(
            &format!("groups/{gid}/agents"),
            json!({"name": "fan-scout", "harness": "pi", "model": "gpt-5", "tags": ["scout", "read-only", "fanout:b1"], "worktree": false}),
            201,
        )
        .await;
    let fid = text(&fanout, "/agent/id");
    let ftok = text(&fanout, "/lease_token");
    let ftask = env
        .send(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/tasks"),
                &leader_tok,
            )
            .json(&json!({
                "kind": "investigate",
                "assignee_agent_id": fid,
                "title": "fan",
                "summary": "batch",
                "wake": false
            })),
            201,
        )
        .await;
    let ftid = text(&ftask, "/task/id");
    let fsub = env
        .send(
            authed(
                &env,
                Method::POST,
                &format!("groups/{gid}/tasks/{ftid}/transition"),
                &ftok,
            )
            .json(&json!({"action": "submit", "wake": false, "verdict": "batch-done"})),
            200,
        )
        .await;
    assert_eq!(fsub["task"]["status"], "submitted");
    assert!(fsub.get("auto_settled").is_none());

    for win in ["1h", "6h"] {
        let req = env
            .client
            .get(format!("{}/dashboard?window={win}", env.api));
        let res = env.send(req, 200).await;
        assert_eq!(res["dashboard"]["window"], win);
    }
}

#[tokio::test]
async fn p85_dashboard_exposes_stalled_ephemeral_groups() {
    let env = setup_env();
    let res_grp = group(&env, "ResidentGroup").await;
    let res_id = text(&res_grp, "/group/id");
    let res_tok = text(&res_grp, "/lease_token");
    env.patch(
        &format!("groups/{res_id}"),
        json!({"add_labels": ["resident"]}),
        200,
    )
    .await;
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{res_id}/posts"),
            &res_tok,
        )
        .json(&json!({"body": "BLOCKED resident"})),
        201,
    )
    .await;
    let eph = group(&env, "EphemeralStalled").await;
    let eph_id = text(&eph, "/group/id");
    let eph_tok = text(&eph, "/lease_token");
    env.send(
        authed(
            &env,
            Method::POST,
            &format!("groups/{eph_id}/posts"),
            &eph_tok,
        )
        .json(&json!({"body": "BLOCKED waiting on review"})),
        201,
    )
    .await;
    let req = env.client.get(format!("{}/dashboard", env.api));
    let dash = env.send(req, 200).await;
    let stalled = dash["dashboard"]["stalled_groups"].as_array().unwrap();
    assert_eq!(stalled.len(), 1, "{stalled:?}");
    assert_eq!(stalled[0]["group_id"], eph_id);
    assert_eq!(stalled[0]["reason"], "unescalated_blocker");
    assert_eq!(stalled[0]["excerpt"], "BLOCKED waiting on review");
    assert!(stalled[0]["fingerprint"].is_string());
}
