use super::*;

#[tokio::test]
async fn p67_identity_org_reserved_names_and_compat() {
    let env = setup_env();
    let cfg = json!({"harness": "codex", "model": "gpt-5.4"});
    let mut gbody = cfg.clone();
    gbody["title"] = json!("IdentityOps");
    let gid = text(&env.post("groups", gbody, 201).await, "/group/id");
    let mut wbody = cfg.clone();
    wbody["name"] = json!("Scout");
    let worker = env.post(&format!("groups/{gid}/agents"), wbody, 201).await;
    let (wid, wtok) = (text(&worker, "/agent/id"), text(&worker, "/lease_token"));
    let names = [
        "hanyuanxi",
        "hanyuanxi#human",
        "Operator",
        "human",
        "system",
        "ALL",
    ];
    for bad in names {
        let mut body = cfg.clone();
        body["name"] = json!(bad);
        env.post(&format!("groups/{gid}/agents"), body, 400).await;
        let url = format!("{}/groups/{gid}/agents/{wid}", env.api);
        assert_eq!(
            env.send_raw(env.client.patch(url).json(&json!({"name": bad})))
                .await
                .0,
            400
        );
    }
    let op_id = env
        .send(env.client.get(format!("{}/identity", env.api)), 200)
        .await;
    assert_eq!(op_id["kind"], "human");
    assert_eq!(op_id["tag"], "hanyuanxi#human");
    assert_eq!(op_id["display"], "hanyuanxi");
    let aid = env
        .send(authed(&env, Method::GET, "identity", &wtok), 200)
        .await;
    assert_eq!(aid["kind"], "agent");
    assert_eq!(aid["tag"], "Scout#agent");
    assert_eq!(aid["role"], "worker");
    assert_eq!(aid["group_title"], "IdentityOps");
    let org = env.send(authed(&env, Method::GET, "org", &wtok), 200).await;
    assert_eq!(org["principal"]["tag"], "hanyuanxi#human");
    assert!(!org.to_string().contains("token_hash") && !org.to_string().contains(&wtok));
    let groups = org["groups"].as_array().unwrap();
    assert!(
        groups
            .iter()
            .any(|g| g["id"] == gid && g["agents"].as_array().unwrap().len() == 2)
    );
    let post = env
        .post(
            &format!("groups/{gid}/posts"),
            json!({"author_label": "Operator", "body": "ok"}),
            201,
        )
        .await;
    assert_eq!(post["post"]["author_label"], "hanyuanxi");
    let req = authed(&env, Method::POST, "interactions", &wtok).json(&json!({
        "title": "Approve", "target": "operator", "route": "direct",
        "schema": {"type": "object", "properties": {"ok": {"type": "boolean"}}}
    }));
    assert_eq!(
        env.send(req, 201).await["interaction"]["target"],
        "hanyuanxi#human"
    );
    let url = format!("{}/interactions?target=operator", env.api);
    assert_eq!(
        env.send(env.client.get(url), 200).await["interactions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
