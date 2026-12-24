use super::*;
use crate::types::{Effort, ProviderConfig, WireApi};
use std::time::Duration;

fn config(root: &std::path::Path) -> Config {
    Config {
        agent_id: "agent".into(),
        lease_id: "lease".into(),
        group_id: "group".into(),
        agent_name: "lathe".into(),
        tags: Vec::new(),
        template_hint: None,
        model: "model".into(),
        effort: Some(Effort::Low),
        provider: ProviderConfig {
            base_url: "https://example.test".into(),
            wire_api: WireApi::Chat,
            api_key: String::new(),
        },
        system_prompt: String::new(),
        cwd: root.to_path_buf(),
        repo_root: None,
        worktree_root: None,
        worktree_branch: None,
        base_dir: root.join("state"),
        thread_ref: None,
        fork_from_thread: None,
        api_url: String::new(),
        lease_token: String::new(),
        ca_cert: root.join("missing"),
        context_limit: 128_000,
        max_output_tokens: 1024,
        compact_threshold: 0,
        safety_ratio: 0.8,
        max_retries: 0,
        stall_timeout: Duration::from_secs(1),
        cancel_grace: Duration::from_secs(1),
        tool_timeout: Duration::from_secs(1),
        spill_bytes: 1024,
        spill_lines: 10,
    }
}

#[test]
fn usage_events_are_per_step_and_context_is_latest_window() {
    let root = tempfile::tempdir().unwrap();
    let mut engine = Engine::open(config(root.path())).unwrap();
    let (events, mut received) = mpsc::unbounded_channel();
    let step = TokenUsage {
        input: 30_000,
        output: 1_000,
        cached: 5_000,
        total: 31_000,
        context_used: 31_000,
        context_limit: 0,
    };
    let mut cumulative = TokenUsage::default();
    for _ in 0..5 {
        engine.merge_usage(&mut cumulative, &step, &events);
    }
    drop(events);
    let mut emitted = Vec::new();
    while let Ok(event) = received.try_recv() {
        if let HarnessEvent::Usage(usage) = event {
            emitted.push(usage);
        }
    }
    assert_eq!(emitted.len(), 5);
    assert_eq!(
        emitted.iter().map(|usage| usage.input).sum::<u64>(),
        150_000
    );
    assert_eq!(emitted.iter().map(|usage| usage.output).sum::<u64>(), 5_000);
    assert_eq!(cumulative.input, 150_000);
    assert_eq!(emitted.last().unwrap().context_used, 31_000);
    assert_eq!(cumulative.context_used, 31_000);
    assert!(!crate::session::compact::should_compact(
        31_000,
        cumulative.context_used,
        102_400
    ));
}
