use reqwest::{Certificate, Client, RequestBuilder};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn send(req: RequestBuilder, status: u16) -> Value {
    let reply = req.send().await.unwrap();
    let code = reply.status().as_u16();
    let data = reply.text().await.unwrap();
    assert_eq!(code, status, "{data}");
    if status >= 400 {
        return Value::Null;
    }
    serde_json::from_str(&data).unwrap()
}

fn git(path: &Path, args: &[&str]) -> String {
    let mut cmd = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") {
            cmd.env_remove(key);
        }
    }
    let output = cmd
        .current_dir(path)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}

fn init_repo(dir: &Path) -> std::path::PathBuf {
    let origin = dir.join("origin");
    git(dir, &["init", "-b", "main", "origin"]);
    fs::write(origin.join("README.md"), "wave3\n").unwrap();
    git(&origin, &["add", "."]);
    git(&origin, &["commit", "-m", "initial"]);
    git(dir, &["clone", "origin", "primary"]);
    dir.join("primary")
}

#[tokio::test]
async fn project_lifecycle() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let state = root.join("state");
    let wt_root = root.join("worktrees");
    fs::create_dir_all(&state).unwrap();
    fs::create_dir_all(&wt_root).unwrap();
    let repo = init_repo(&root);

    let mut daemon = Process(
        Command::new(env!("CARGO_BIN_EXE_workshopd"))
            .env("WORKSHOP_RUNTIME_MODE", "stub")
            .env("WORKSHOP_WORKTREES_ROOT", &wt_root)
            .env_remove("WORKSHOP_WEB_DIR")
            .arg("--state-dir")
            .arg(&state)
            .args(["--bind", "127.0.0.1:0"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let origin = BufReader::new(daemon.0.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap();
    let cert = Certificate::from_pem(&fs::read(state.join("ca.pem")).unwrap()).unwrap();
    let client = Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .add_root_certificate(cert)
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let api = format!("{origin}/api/v1");

    let tpls = send(client.get(format!("{api}/templates")), 200).await;
    assert!(
        !tpls["templates"][0]["description"]
            .as_str()
            .unwrap()
            .is_empty()
    );
    assert_eq!(tpls["templates"][0]["context"], "");

    let custom = send(
        client.post(format!("{api}/templates")).json(&json!({
            "name": "wave3-worker",
            "harness": "codex",
            "model": "mock",
            "description": "Human catalog blurb",
            "context": "Follow Wave 3 contract."
        })),
        201,
    )
    .await;
    assert_eq!(custom["template"]["description"], "Human catalog blurb");
    let tid = custom["template"]["id"].as_str().unwrap();
    let patched_tpl = send(
        client
            .patch(format!("{api}/templates/{tid}"))
            .json(&json!({"description": "Updated blurb"})),
        200,
    )
    .await;
    assert_eq!(patched_tpl["template"]["description"], "Updated blurb");

    let created = send(
        client.post(format!("{api}/groups")).json(&json!({
            "title": "Wave 3",
            "goal": "Multi-repo project",
            "harness": "codex",
            "model": "mock",
            "repo_root": repo,
            "base_branch": "main"
        })),
        201,
    )
    .await;
    let gid = created["group"]["id"].as_str().unwrap();
    let leader_token = created["lease_token"].as_str().unwrap();
    assert_eq!(created["project"]["group_id"], gid);
    assert_eq!(created["project"]["repos"][0]["alias"], "primary");

    let proj_url = format!("{api}/groups/{gid}/project");
    let proj = send(client.get(&proj_url), 200).await;
    assert_eq!(proj["project"]["title"], "Wave 3");
    assert_eq!(proj["items"], json!([]));
    assert_eq!(proj["checkouts"], json!([]));

    let worker = send(
        client
            .post(format!("{api}/groups/{gid}/agents"))
            .bearer_auth(leader_token)
            .json(&json!({
                "name": "Worker1",
                "template_id": tid
            })),
        201,
    )
    .await;
    let worker_id = worker["agent"]["id"].as_str().unwrap();
    let worker_token = worker["lease_token"].as_str().unwrap();

    send(
        client
            .patch(&proj_url)
            .bearer_auth(worker_token)
            .json(&json!({"title": "Nope"})),
        403,
    )
    .await;
    let updated_proj = send(
        client
            .patch(&proj_url)
            .bearer_auth(leader_token)
            .json(&json!({
                "summary": "Backend + Frontend",
                "repos": [{"alias": "core", "repo_root": repo, "default_branch": "main"}]
            })),
        200,
    )
    .await;
    assert_eq!(updated_proj["project"]["summary"], "Backend + Frontend");
    assert_eq!(updated_proj["project"]["repos"][0]["alias"], "core");

    let items_url = format!("{api}/groups/{gid}/items");
    let item1 = send(
        client
            .post(&items_url)
            .bearer_auth(leader_token)
            .json(&json!({
                "title": "Implement project domain",
                "summary": "Schema v8 + routes",
                "lane": "ready",
                "priority": "p0",
                "wave": "wave3",
                "external_ref": "#4",
                "assignee_agent_id": worker_id
            })),
        201,
    )
    .await;
    let iid1 = item1["item"]["id"].as_str().unwrap();
    assert_eq!(item1["item"]["key"], "P-1");
    assert_eq!(item1["item"]["priority"], "p0");

    let item2 = send(
        client
            .post(&items_url)
            .json(&json!({"title": "Temporary card"})),
        201,
    )
    .await;
    let iid2 = item2["item"]["id"].as_str().unwrap();
    assert_eq!(item2["item"]["key"], "P-2");
    send(
        client
            .delete(format!("{items_url}/{iid2}"))
            .bearer_auth(leader_token),
        200,
    )
    .await;

    let item3 = send(
        client
            .post(&items_url)
            .json(&json!({"title": "Third card"})),
        201,
    )
    .await;
    assert_eq!(item3["item"]["key"], "P-3");

    let cleared = send(
        client
            .patch(format!("{items_url}/{iid1}"))
            .bearer_auth(worker_token)
            .json(&json!({"lane": "in_progress", "external_ref": null})),
        200,
    )
    .await;
    assert_eq!(cleared["item"]["lane"], "in_progress");
    assert!(cleared["item"]["external_ref"].is_null());

    let opened = send(
        client
            .post(format!("{api}/groups/{gid}/checkouts"))
            .bearer_auth(worker_token)
            .json(&json!({"item_id": iid1, "target": "impl"})),
        201,
    )
    .await;
    let cid = opened["checkout"]["id"].as_str().unwrap();
    let wt_path = opened["checkout"]["worktree_path"].as_str().unwrap();
    assert_eq!(opened["checkout"]["state"], "active");
    assert_eq!(opened["item"]["checkout_id"], cid);
    assert!(Path::new(wt_path).is_dir());

    let relay = send(
        client
            .post(format!("{api}/groups/{gid}/agents"))
            .bearer_auth(leader_token)
            .json(&json!({
                "name": "Relay",
                "template_id": tid,
                "item_id": iid1
            })),
        201,
    )
    .await;
    assert_eq!(relay["agent"]["worktree_path"], wt_path);
    assert_eq!(relay["agent"]["branch"], opened["checkout"]["branch"]);

    let mat = send(
        client
            .post(format!("{api}/groups/{gid}/materials"))
            .bearer_auth(worker_token)
            .json(&json!({"name": "proof", "kind": "evidence", "content": "ok"})),
        201,
    )
    .await;
    let mid = mat["material"]["id"].as_str().unwrap();
    let head_sha = git(Path::new(wt_path), &["rev-parse", "HEAD"]);
    let verified = send(
        client
            .post(format!("{items_url}/{iid1}/verify"))
            .bearer_auth(worker_token)
            .json(&json!({
                "command": "cargo test --workspace",
                "passed": true,
                "head_sha": head_sha,
                "material_id": mid
            })),
        200,
    )
    .await;
    assert_eq!(
        verified["item"]["verifications"].as_array().unwrap().len(),
        1
    );
    assert_eq!(verified["item"]["verifications"][0]["actor"], "Worker1");

    let proj_after_verify = send(client.get(&proj_url), 200).await;
    assert_eq!(proj_after_verify["checkouts"][0]["state"], "verified");

    send(
        client
            .post(format!("{items_url}/{iid1}/integrate"))
            .bearer_auth(leader_token)
            .json(&json!({"target_branch": "main", "merge_sha": head_sha})),
        403,
    )
    .await;
    send(
        client
            .post(format!("{items_url}/{iid1}/integrate"))
            .bearer_auth(worker_token)
            .json(&json!({"target_branch": "main", "merge_sha": head_sha})),
        403,
    )
    .await;
    let integrated = send(
        client
            .post(format!("{items_url}/{iid1}/integrate"))
            .json(&json!({"target_branch": "main", "merge_sha": head_sha})),
        200,
    )
    .await;
    assert_eq!(integrated["item"]["lane"], "done");
    assert_eq!(
        integrated["item"]["integration"]["confirmed_by"],
        "Operator"
    );
    assert_eq!(integrated["checkout"]["state"], "integrated");

    let dry = send(
        client
            .post(format!("{api}/groups/{gid}/checkouts/{cid}/finish"))
            .json(&json!({"dry_run": true})),
        200,
    )
    .await;
    assert_eq!(dry["report"]["outcome"], "Ready");
    assert_eq!(dry["checkout"]["state"], "integrated");

    let finished = send(
        client
            .post(format!("{api}/groups/{gid}/checkouts/{cid}/finish"))
            .json(&json!({"dry_run": false})),
        200,
    )
    .await;
    assert_eq!(finished["report"]["outcome"], "Removed");
    assert_eq!(finished["checkout"]["state"], "retired");
    assert!(!Path::new(wt_path).exists());
}
#[tokio::test]
async fn flat_worktree_spawn_and_retire() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let state = root.join("state");
    let home = root.join("whome");
    fs::create_dir_all(&state).unwrap();
    let repo = init_repo(&root);
    let mut daemon = Process(
        Command::new(env!("CARGO_BIN_EXE_workshopd"))
            .env("WORKSHOP_RUNTIME_MODE", "stub")
            .env("WORKSHOP_HOME", &home)
            .env_remove("WORKSHOP_WORKTREES_ROOT")
            .env_remove("WORKSHOP_WEB_DIR")
            .arg("--state-dir")
            .arg(&state)
            .args(["--bind", "127.0.0.1:0"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let origin = BufReader::new(daemon.0.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap();
    let cert = Certificate::from_pem(&fs::read(state.join("ca.pem")).unwrap()).unwrap();
    let client = Client::builder()
        .no_proxy()
        .add_root_certificate(cert)
        .build()
        .unwrap();
    let api = format!("{origin}/api/v1");
    let tpl = send(
        client.post(format!("{api}/templates")).json(&json!({
            "name": "dev", "harness": "codex", "model": "mock"
        })),
        201,
    )
    .await;
    let tid = tpl["template"]["id"].as_str().unwrap();
    let created = send(
        client
            .post(format!("{api}/groups"))
            .json(&json!({"title": "flat", "harness": "codex", "model": "mock"})),
        201,
    )
    .await;
    let gid = created["group"]["id"].as_str().unwrap();
    let leader_token = created["lease_token"].as_str().unwrap();
    send(
        client
            .patch(format!("{api}/groups/{gid}/project"))
            .json(&json!({
                "repos": [{"alias": "main", "repo_root": repo, "default_branch": "main"}]
            })),
        200,
    )
    .await;

    let spawn_wt = |name: &str, branch: &str| {
        client
            .post(format!("{api}/groups/{gid}/agents"))
            .bearer_auth(leader_token)
            .json(&json!({"name": name, "template_id": tid, "worktree": true, "branch": branch}))
    };
    let clean = send(spawn_wt("Clean", "workshop/f5/clean"), 201).await;
    let clean_path = Path::new(clean["checkout"]["worktree_path"].as_str().unwrap()).to_owned();
    let expected = home
        .join("groups")
        .join(gid)
        .join("worktrees")
        .join(workshop_workspace::branch_hash("workshop/f5/clean"));
    assert_eq!(clean_path, expected);
    assert_eq!(
        clean["agent"]["worktree_path"],
        clean_path.to_str().unwrap()
    );
    assert_eq!(clean["agent"]["branch"], "workshop/f5/clean");

    let dirty = send(spawn_wt("Dirty", "workshop/f5/dirty"), 201).await;
    let dirty_path = Path::new(dirty["checkout"]["worktree_path"].as_str().unwrap()).to_owned();
    fs::write(dirty_path.join("wip.txt"), "dirty\n").unwrap();

    let unmerged = send(spawn_wt("Unmerged", "workshop/f5/unmerged"), 201).await;
    let unmerged_path =
        Path::new(unmerged["checkout"]["worktree_path"].as_str().unwrap()).to_owned();
    git(
        &unmerged_path,
        &["commit", "--allow-empty", "-m", "unmerged"],
    );

    let retired = send(
        client
            .post(format!("{api}/groups/{gid}/retire"))
            .json(&json!({})),
        200,
    )
    .await;
    assert_eq!(retired["retired_checkouts"].as_array().unwrap().len(), 1);
    assert_eq!(retired["retained_checkouts"].as_array().unwrap().len(), 2);
    assert!(!clean_path.exists());
    assert!(dirty_path.is_dir());
    assert!(unmerged_path.is_dir());
}
