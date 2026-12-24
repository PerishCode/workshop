use super::*;

#[test]
fn harness_model_validation() {
    assert!(
        HarnessKind::Antigravity
            .validate_model("gemini-4-neon")
            .is_ok()
    );
    assert!(
        HarnessKind::Antigravity
            .validate_model("gemini-helium-medium")
            .is_ok()
    );
    assert!(
        HarnessKind::Antigravity
            .validate_model("gemini-pro-orchestrator-neon")
            .is_ok()
    );
    assert!(
        HarnessKind::Antigravity
            .validate_model(" claude-sonnet ")
            .is_err()
    );
    assert!(
        HarnessKind::Antigravity
            .validate_model("gemini-4-hydrogen-high")
            .is_err()
    );
    assert!(HarnessKind::Antigravity.validate_model("gemini-").is_err());
    assert!(
        HarnessKind::Antigravity
            .validate_model("gemini-4-neon-")
            .is_err()
    );
    assert!(HarnessKind::Codex.validate_model(" ").is_err());
    assert!(HarnessKind::Pi.validate_model("deepseek-chat").is_ok());
    assert_eq!(
        serde_json::from_value::<HarnessKind>(serde_json::json!("lathe")).unwrap(),
        HarnessKind::Pi
    );
}

#[test]
fn turn_steer_roundtrip_and_legacy_defaults() {
    let tid = TurnId::new();
    let gid = GroupId::new();
    let aid = AgentId::new();
    let lid = LeaseId::new();
    let legacy = serde_json::json!({
        "id": tid,
        "group_id": gid,
        "agent_id": aid,
        "lease_id": lid,
        "template_id": null,
        "harness": "codex",
        "model": "mock",
        "state": "completed",
        "prompt": "Initial prompt",
        "output": "Done",
        "tools": [],
        "usage": TokenUsage::default(),
        "started_at": "2026-12-19T00:00:00Z",
        "ended_at": "2026-12-19T00:01:00Z",
        "error": null
    });
    let mut turn: Turn = serde_json::from_value(legacy).unwrap();
    assert!(turn.steers.is_empty());
    assert_eq!(turn.origin, TurnOrigin::Human);
    assert!(turn.trigger_task_id.is_none());
    assert_eq!(turn.stdout_bytes, 0);
    assert!(turn.tool_outputs.is_empty());

    let trigger_id = TaskId::new();
    let encoded_none = serde_json::to_value(&turn).unwrap();
    assert!(encoded_none.get("trigger_task_id").is_none());
    turn.trigger_task_id = Some(trigger_id);

    turn.stdout_bytes = 4096;
    turn.tool_outputs.push(ToolOutput {
        tool: "commandExecution".into(),
        stdout_bytes: 4096,
    });

    let sent = time::OffsetDateTime::now_utc();
    turn.steers.push(TurnSteer {
        id: "s1".into(),
        origin: TurnOrigin::Human,
        source_label: Some("Operator".into()),
        source_ref: None,
        text: "Keep scope minimal".into(),
        sent_at: sent,
        tool_index: 2,
        output_offset: Some(7),
    });
    let encoded = serde_json::to_value(&turn).unwrap();
    let decoded: Turn = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded.steers.len(), 1);
    assert_eq!(decoded.steers[0].id, "s1");
    assert_eq!(decoded.steers[0].text, "Keep scope minimal");
    assert_eq!(decoded.steers[0].tool_index, 2);
    assert_eq!(decoded.steers[0].output_offset, Some(7));
    assert_eq!(decoded.prompt, "Initial prompt");
    assert_eq!(decoded.trigger_task_id, Some(trigger_id));
    assert_eq!(decoded.stdout_bytes, 4096);
    assert_eq!(decoded.tool_outputs.len(), 1);
    assert_eq!(decoded.tool_outputs[0].tool, "commandExecution");
    assert_eq!(decoded.tool_outputs[0].stdout_bytes, 4096);
}

#[test]
fn infers_missing_turn_harness_from_model() {
    let cases = [
        ("gpt-6.3-astra", HarnessKind::Codex),
        ("codex-mini", HarnessKind::Codex),
        ("gemini-4-neon-high", HarnessKind::Antigravity),
        ("claude-sonnet-5-5-medium", HarnessKind::Antigravity),
        ("deepseek-flash", HarnessKind::Pi),
        ("openrouter/model", HarnessKind::Pi),
    ];
    for (model, expected) in cases {
        assert_eq!(HarnessKind::infer(model), expected);
        let raw = serde_json::json!({
            "id": TurnId::new(),
            "group_id": GroupId::new(),
            "agent_id": AgentId::new(),
            "lease_id": LeaseId::new(),
            "template_id": null,
            "model": model,
            "state": "completed",
            "usage": TokenUsage::default(),
            "started_at": "2026-12-19T00:00:00Z",
            "ended_at": "2026-12-19T00:01:00Z",
            "error": null
        });
        let turn: Turn = serde_json::from_value(raw).unwrap();
        assert_eq!(turn.harness, expected);
    }
}
