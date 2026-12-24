use lathe::session::compact;
use lathe::tools::{edit, fs, registry::Registry, search};
use lathe::{Cancel, Config, ProviderConfig, WireApi};
use serde_json::json;
use std::time::Duration;

fn make_config(
    root: &std::path::Path,
    cwd: std::path::PathBuf,
    repo_root: Option<std::path::PathBuf>,
    worktree_root: Option<std::path::PathBuf>,
    tags: Vec<String>,
    template_hint: Option<String>,
) -> Config {
    Config {
        agent_id: "agent-1".into(),
        lease_id: "lease-1".into(),
        group_id: "group-1".into(),
        agent_name: "Tools".into(),
        tags,
        template_hint,
        model: "m".into(),
        effort: None,
        provider: ProviderConfig {
            base_url: "http://127.0.0.1:1".into(),
            wire_api: WireApi::Chat,
            api_key: "k".into(),
        },
        system_prompt: "sys".into(),
        cwd,
        repo_root,
        worktree_root,
        worktree_branch: Some("feat".into()),
        base_dir: root.join("state"),
        thread_ref: None,
        fork_from_thread: None,
        api_url: "http://127.0.0.1:1".into(),
        lease_token: "tok".into(),
        ca_cert: root.join("ca.pem"),
        context_limit: 128_000,
        max_output_tokens: 1024,
        compact_threshold: 0,
        safety_ratio: 0.8,
        max_retries: 1,
        stall_timeout: Duration::from_secs(5),
        cancel_grace: Duration::from_secs(1),
        tool_timeout: Duration::from_secs(5),
        spill_bytes: 16 * 1024,
        spill_lines: 300,
    }
}

#[tokio::test]
async fn batch_read_and_search_respect_ignores() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("target")).unwrap();
    std::fs::create_dir_all(root.join("node_modules")).unwrap();
    std::fs::write(root.join("src/a.rs"), "fn alpha() {\n    let x = 42;\n}\n").unwrap();
    std::fs::write(root.join("src/b.rs"), "fn beta() {}\n").unwrap();
    std::fs::write(root.join("target/gen.rs"), "fn alpha() {}\n").unwrap();
    std::fs::write(root.join("node_modules/x.js"), "alpha\n").unwrap();

    let (batch, err) = fs::execute(
        root,
        &json!({
            "files": [
                { "path": "src/a.rs", "start_line": 2, "end_line": 2 },
                { "path": "src/b.rs" }
            ]
        }),
    )
    .await;
    assert!(!err);
    assert!(batch.contains("2:     let x = 42;"));
    assert!(batch.contains("1: fn beta() {}"));

    let (found, err) = search::execute_search(
        root,
        &json!({ "query": "fn\\s+alpha\\(\\)", "regex": true }),
    );
    assert!(!err);
    assert!(found.contains("src/a.rs:1:"));
    assert!(!found.contains("target/"));
    assert!(!found.contains("node_modules/"));

    let (listed, err) = search::execute_list(root, &json!({}));
    assert!(!err);
    assert!(listed.contains("src/a.rs"));
    assert!(!listed.contains("target/"));
}

#[test]
fn edit_file_exact_normalized_and_miss_diagnostics() {
    let sample = "fn demo() {\n    let x = 1;  \r\n    let y = 2;\r\n}\n";
    let (ok_exact, mode1) = edit::apply_edit(sample, "let y = 2;", "let y = 3;").unwrap();
    assert_eq!(mode1, "exact");
    assert!(ok_exact.contains("let y = 3;"));

    let (ok_norm, mode2) =
        edit::apply_edit(sample, "let x = 1;\nlet y = 2;", "let x = 10;\nlet y = 20;").unwrap();
    assert_eq!(mode2, "normalized");
    assert!(ok_norm.contains("    let x = 10;"));
    assert!(ok_norm.contains("    let y = 20;"));

    let miss = edit::apply_edit(sample, "let x = 999;\nlet y = 2;", "noop").unwrap_err();
    assert!(miss.contains("closest candidate"));
    assert!(miss.contains("lines"));

    let dup = "a\nb\na\nb\n";
    let ambig = edit::apply_edit(dup, "a\nb", "c").unwrap_err();
    assert!(ambig.contains("matched 2 locations"));
}

#[test]
fn overflow_output_spills_to_scratch_file() {
    let dir = tempfile::tempdir().unwrap();
    let lines: Vec<String> = (1..=450).map(|i| format!("line-{i:04}")).collect();
    let body = lines.join("\n");
    let res = compact::spill_output(dir.path(), "call-7", &body, 16 * 1024, 300).unwrap();
    assert!(res.spilled);
    let path = res.path.unwrap();
    assert!(path.ends_with("tool-call-7.txt"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), body);
    assert!(res.content.contains("line-0001"));
    assert!(res.content.contains("line-0450"));
    assert!(res.content.contains("omitted"));
}

#[tokio::test]
async fn readonly_strips_write_schemas_and_rejects_escape() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    let wt = dir.path().join("wt");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&wt).unwrap();

    for (tags, tpl, cwd, wt_opt) in [
        (vec!["scout".into()], None, wt.clone(), Some(wt.clone())),
        (vec!["read-only".into()], None, wt.clone(), Some(wt.clone())),
        (
            vec![],
            Some("pi-light".into()),
            wt.clone(),
            Some(wt.clone()),
        ),
        (
            vec![],
            Some("pi-check".into()),
            wt.clone(),
            Some(wt.clone()),
        ),
        (vec![], None, repo.clone(), None),
    ] {
        let cfg = make_config(dir.path(), cwd, Some(repo.clone()), wt_opt, tags, tpl);
        let reg = Registry::from_config(&cfg);
        assert!(reg.readonly());
        let names: Vec<String> = reg.specs().into_iter().map(|s| s.name).collect();
        assert!(!names.contains(&"edit_file".to_string()));
        assert!(!names.contains(&"write_file".to_string()));
    }

    let rw_cfg = make_config(
        dir.path(),
        wt.clone(),
        Some(repo.clone()),
        Some(wt.clone()),
        vec!["worker".into()],
        None,
    );
    let reg = Registry::from_config(&rw_cfg);
    assert!(!reg.readonly());
    let outside = repo.join("escaped.txt");
    let res = reg
        .execute(
            "c1",
            "write_file",
            &json!({ "path": outside.display().to_string(), "content": "nope" }),
            &Cancel::new(),
        )
        .await;
    assert!(res.is_error);
    assert!(res.content.contains("escapes allowed root"));
    assert!(!outside.exists());
}
