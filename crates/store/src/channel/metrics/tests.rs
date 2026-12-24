use super::*;
use time::OffsetDateTime;

#[test]
fn funnel_split_classifies_statuses() {
    let mut metrics = ChannelFunnelMetrics::default();
    for status in [
        IngressStatus::Woke,
        IngressStatus::Quarantined,
        IngressStatus::Handled0Token,
        IngressStatus::AlertFolded,
        IngressStatus::QuotaShed,
        IngressStatus::CircuitBlocked,
    ] {
        add_funnel_status(&mut metrics, status);
    }
    assert_eq!(metrics.admitted, 1);
    assert_eq!(metrics.filtered, 3);
    assert_eq!(metrics.dropped, 2);
    assert_eq!(
        metrics.filtered,
        metrics.quarantined + metrics.handled_zero_token + metrics.alert_folded
    );
    assert_eq!(
        metrics.dropped,
        metrics.quota_shed + metrics.breaker_blocked
    );
}

#[test]
fn delivery_split_preserves_totals() {
    let mut metrics = ChannelDeliveryMetrics::default();
    for status in [
        DeliveryStatus::Applied,
        DeliveryStatus::Pending,
        DeliveryStatus::FailedTerminal,
        DeliveryStatus::Unknown,
    ] {
        add_delivery_status(&mut metrics, status, DeliveryKind::Message);
    }
    for status in [DeliveryStatus::Applied, DeliveryStatus::FailedTerminal] {
        add_delivery_status(&mut metrics, status, DeliveryKind::EphemeralStatus);
    }
    assert_eq!(
        (
            metrics.applied,
            metrics.pending,
            metrics.failed,
            metrics.unknown
        ),
        (2, 1, 2, 1)
    );
    assert_eq!(
        (
            metrics.message_applied,
            metrics.message_pending,
            metrics.message_failed,
            metrics.message_unknown
        ),
        (1, 1, 1, 1)
    );
    assert_eq!(
        (metrics.ephemeral_applied, metrics.ephemeral_failed),
        (1, 1)
    );
}

#[test]
fn board_refs_require_turn_group() {
    let group = GroupId::new();
    let other = GroupId::new();
    let refs = AttributionRefs {
        board: [(group, 7)].into_iter().collect(),
        global: HashSet::new(),
    };
    let first_turn = turn("board:7", group);
    let other_turn = turn("board:7", other);
    assert!(turn_attributed(&first_turn, None, &refs));
    assert!(!turn_attributed(&other_turn, None, &refs));
}

#[test]
fn dispatch_refs_deduplicate_and_billable_usage() {
    let task = TaskId::new();
    let dispatch = DispatchId::new();
    let refs = AttributionRefs {
        board: [(GroupId::new(), 3)].into_iter().collect(),
        global: [format!("task:{task}"), format!("dispatch:{dispatch}")]
            .into_iter()
            .collect(),
    };
    let mut metrics = ChannelAttributionMetrics::default();
    let turn = turn_with_usage(format!("task:{task}"), GroupId::new(), 1_000, 800, 50);
    let mut matched = HashSet::new();
    if matched.insert(turn.id) {
        add_attribution(&mut metrics, &turn);
    }
    if matched.insert(turn.id) {
        add_attribution(&mut metrics, &turn);
    }
    assert!(turn_attributed(&turn, None, &refs));
    assert_eq!(metrics.billable_tokens, 250);
    assert_eq!(metrics.cached_tokens, 800);
    assert_eq!(metrics.turns, 1);
}

fn turn(source: &str, group_id: GroupId) -> Turn {
    turn_with_usage(source.to_string(), group_id, 1, 0, 1)
}

fn turn_with_usage(
    source: String,
    group_id: GroupId,
    input: u64,
    cached: u64,
    output: u64,
) -> Turn {
    Turn {
        id: TurnId::new(),
        group_id,
        agent_id: AgentId::new(),
        lease_id: LeaseId::new(),
        template_id: None,
        harness: HarnessKind::Codex,
        model: "test".into(),
        state: TurnState::Completed,
        origin: TurnOrigin::Board,
        source_label: None,
        source_ref: Some(source),
        trigger_task_id: None,
        prompt: String::new(),
        steers: Vec::new(),
        output: String::new(),
        tools: Vec::new(),
        tool_outputs: Vec::new(),
        tool_count: 0,
        stdout_bytes: 0,
        usage: TokenUsage {
            input,
            cached,
            output,
            total: input + output,
            ..Default::default()
        },
        started_at: OffsetDateTime::now_utc(),
        ended_at: None,
        ops_summary: None,
        error: None,
    }
}
