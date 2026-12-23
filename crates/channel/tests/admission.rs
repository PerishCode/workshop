use time::{Duration, OffsetDateTime};
use workshop_channel::{AdmissionDecision, AdmissionEngine, min_quota_pct};
use workshop_core::{
    AdmissionCounts, BreakerConfig, ChannelId, ChannelRoute, ChatFilter, CircuitMode, CircuitState,
    FeedMode, GroupId, IngressEvent, IngressId, IngressMention, IngressStatus, QuotaBucket,
    QuotaProvider, QuotaSnapshot, RouteId, RuleAction, RuleId, StaticRule,
};

fn base_time() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_766_300_000).unwrap()
}

fn mk_event(
    channel_id: ChannelId,
    chat_id: &str,
    sender_id: &str,
    chat_type: &str,
    text: &str,
) -> IngressEvent {
    IngressEvent {
        id: IngressId::new(),
        channel_id,
        external_id: format!("om_{}", IngressId::new()),
        chat_id: chat_id.into(),
        chat_type: chat_type.into(),
        parent_id: None,
        root_id: None,
        anchor_key: format!("thread:{chat_id}/root"),
        sender_id: sender_id.into(),
        sender_name: Some("Alice".into()),
        sender_type: "user".into(),
        mentions: vec![IngressMention {
            key: "@_user_1".into(),
            name: "Bot".into(),
            open_id: Some("ou_bot".into()),
        }],
        direct_bot_reply: false,
        mentioned_bot: true,
        text: text.into(),
        raw_event_type: "im.message.receive_v1".into(),
        msg_type: None,
        raw_payload_json: None,
        risk_flags: Vec::new(),
        matched_route_ids: Vec::new(),
        posted_group_ids: Vec::new(),
        status: IngressStatus::Recorded,
        disposition_reason: None,
        ack_reaction_id: None,
        live_message_id: None,
        live_stages: Vec::new(),
        matched_rule_id: None,
        created_at: base_time(),
    }
}

fn mk_route(channel_id: ChannelId, allow_wake: bool) -> ChannelRoute {
    let now = base_time();
    ChannelRoute {
        id: RouteId::new(),
        channel_id,
        chat_filter: ChatFilter::Any,
        chat_ids: Vec::new(),
        sender_ids: Vec::new(),
        require_mention: false,
        target_group_id: GroupId::new(),
        feed_mode: FeedMode::PostAndWake,
        ack_onit: false,
        live_status: false,
        allow_wake,
        target_agent_id: None,
        burst_window_ms: None,
        context_limit: None,
        signal_patterns: Vec::new(),
        signal_cooldown_secs: None,
        enabled: true,
        created_at: now,
        updated_at: now,
    }
}

fn mk_rule(channel_id: ChannelId, priority: i32, action: RuleAction) -> StaticRule {
    let now = base_time();
    StaticRule {
        id: RuleId::new(),
        channel_id,
        priority,
        enabled: true,
        chat_type: None,
        chat_id: None,
        sender_id: None,
        prefix: None,
        keyword: None,
        action,
        cooldown_secs: 60,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn default_quarantine_blocks_wake_even_when_circuit_closed_and_suppresses_storms() {
    let cid = ChannelId::new();
    let now = base_time();
    let mut cfg = BreakerConfig::default_for(cid, now);
    cfg.mode = CircuitMode::Closed;
    cfg.quarantine_reply = Some("Inbox only: ask admin to allowlist.".into());
    cfg.reply_cooldown_secs = 120;

    let mut engine = AdmissionEngine::new();
    let denied_route = mk_route(cid, false);
    let ev1 = mk_event(cid, "oc_1", "ou_1", "group", "hello bot");
    let d1 = engine.evaluate(&ev1, &[], &[denied_route.clone()], &cfg, Some(90.0), now);
    assert_eq!(
        d1,
        AdmissionDecision::Quarantined {
            reply: Some("Inbox only: ask admin to allowlist.".into()),
            suppressed: false,
        }
    );
    assert_eq!(d1.ingress_status(), IngressStatus::Quarantined);

    let ev2 = mk_event(cid, "oc_1", "ou_2", "group", "ping again");
    let d2 = engine.evaluate(
        &ev2,
        &[],
        &[denied_route.clone()],
        &cfg,
        Some(90.0),
        now + Duration::seconds(30),
    );
    assert_eq!(
        d2,
        AdmissionDecision::Quarantined {
            reply: None,
            suppressed: true,
        }
    );

    let d3 = engine.evaluate(
        &ev2,
        &[],
        &[denied_route],
        &cfg,
        Some(90.0),
        now + Duration::seconds(121),
    );
    assert!(matches!(
        d3,
        AdmissionDecision::Quarantined {
            reply: Some(_),
            suppressed: false
        }
    ));
}

#[test]
fn deterministic_rule_priority_help_0token_drop_and_pass() {
    let cid = ChannelId::new();
    let now = base_time();
    let cfg = BreakerConfig::default_for(cid, now);
    let allowed = [mk_route(cid, true)];

    let mut low_prio = mk_rule(
        cid,
        20,
        RuleAction::StaticReply {
            text: Some("fallback".into()),
            card_json: None,
        },
    );
    low_prio.keyword = Some("help".into());

    let mut high_prio = mk_rule(
        cid,
        5,
        RuleAction::StaticReply {
            text: Some("Commands: /help /status".into()),
            card_json: None,
        },
    );
    high_prio.prefix = Some("/help".into());
    high_prio.cooldown_secs = 60;

    let mut drop_rule = mk_rule(cid, 10, RuleAction::DropSilent);
    drop_rule.keyword = Some("spam".into());

    let mut pass_rule = mk_rule(cid, 1, RuleAction::PassToBreaker);
    pass_rule.prefix = Some("/urgent".into());

    let rules = vec![
        low_prio,
        high_prio.clone(),
        drop_rule.clone(),
        pass_rule.clone(),
    ];
    let mut engine = AdmissionEngine::new();

    let ev_help = mk_event(cid, "oc_1", "ou_1", "group", "@_user_1 /HELP me");
    let d_help = engine.evaluate(&ev_help, &rules, &allowed, &cfg, Some(80.0), now);
    assert_eq!(d_help.ingress_status(), IngressStatus::Handled0Token);
    assert_eq!(d_help.matched_rule_id(), Some(high_prio.id));
    assert_eq!(
        d_help.static_payload().unwrap().text.as_deref(),
        Some("Commands: /help /status")
    );

    let d_help_cd = engine.evaluate(
        &ev_help,
        &rules,
        &allowed,
        &cfg,
        Some(80.0),
        now + Duration::seconds(10),
    );
    assert!(matches!(
        d_help_cd,
        AdmissionDecision::StaticReply {
            payload: None,
            suppressed: true,
            ..
        }
    ));

    let ev_spam = mk_event(cid, "oc_1", "ou_1", "group", "buy SPAM now");
    let d_spam = engine.evaluate(&ev_spam, &rules, &allowed, &cfg, Some(80.0), now);
    assert_eq!(
        d_spam,
        AdmissionDecision::DropSilent {
            rule_id: drop_rule.id
        }
    );
    assert!(d_spam.static_payload().is_none());

    let ev_urgent = mk_event(cid, "oc_1", "ou_1", "group", "/urgent prod down");
    let d_urgent = engine.evaluate(&ev_urgent, &rules, &allowed, &cfg, Some(80.0), now);
    assert_eq!(
        d_urgent,
        AdmissionDecision::AllowWake {
            matched_rule_id: Some(pass_rule.id),
            silent_candidate: false
        }
    );
}

#[test]
fn four_tier_sliding_window_trips_cooldown_and_recovers() {
    let cid_a = ChannelId::new();
    let cid_b = ChannelId::new();
    let now = base_time();
    let mut cfg = BreakerConfig::default_for(cid_a, now);
    cfg.per_sender_limit = 2;
    cfg.per_sender_window_secs = 60;
    cfg.per_chat_limit = 3;
    cfg.per_chat_window_secs = 60;
    cfg.per_channel_limit = 4;
    cfg.per_channel_window_secs = 60;
    cfg.global_limit = 5;
    cfg.global_window_secs = 60;
    cfg.cooldown_secs = 30;
    cfg.degrade_reply = Some("Rate limited, please retry shortly.".into());
    cfg.reply_cooldown_secs = 60;

    let route_a = [mk_route(cid_a, true)];
    let mut engine = AdmissionEngine::new();

    for i in 0..2 {
        let ev = mk_event(cid_a, "oc_1", "ou_1", "group", "work");
        let d = engine.evaluate(
            &ev,
            &[],
            &route_a,
            &cfg,
            Some(90.0),
            now + Duration::seconds(i),
        );
        assert!(matches!(d, AdmissionDecision::AllowWake { .. }));
    }

    let ev_trip = mk_event(cid_a, "oc_1", "ou_1", "group", "burst 3");
    let d_trip = engine.evaluate(
        &ev_trip,
        &[],
        &route_a,
        &cfg,
        Some(90.0),
        now + Duration::seconds(5),
    );
    assert!(matches!(
        d_trip,
        AdmissionDecision::CircuitBlocked {
            ref reason,
            reply: Some(_),
            suppressed: false,
            cooldown_until: Some(_),
        } if reason.contains("per_sender")
    ));

    let status = engine.status(
        &cfg,
        AdmissionCounts {
            handled_0token: 1,
            blocked: 1,
            wakes: 2,
        },
        Some(90.0),
        now + Duration::seconds(10),
    );
    assert_eq!(status.state, CircuitState::Open);
    assert!(status.cooldown_until.is_some());

    let ev_during_cd = mk_event(cid_a, "oc_1", "ou_2", "group", "another user");
    let d_cd = engine.evaluate(
        &ev_during_cd,
        &[],
        &route_a,
        &cfg,
        Some(90.0),
        now + Duration::seconds(15),
    );
    assert!(matches!(
        d_cd,
        AdmissionDecision::CircuitBlocked {
            reply: None,
            suppressed: true,
            ..
        }
    ));

    let after_cd = now + Duration::seconds(36);
    let d_ok = engine.evaluate(&ev_during_cd, &[], &route_a, &cfg, Some(90.0), after_cd);
    assert!(matches!(d_ok, AdmissionDecision::AllowWake { .. }));

    let ev_chat_trip = mk_event(cid_a, "oc_1", "ou_3", "group", "4th in chat");
    let d_chat = engine.evaluate(
        &ev_chat_trip,
        &[],
        &route_a,
        &cfg,
        Some(90.0),
        after_cd + Duration::seconds(1),
    );
    assert!(matches!(
        d_chat,
        AdmissionDecision::CircuitBlocked { ref reason, .. } if reason.contains("per_chat")
    ));

    engine.reset_channel(cid_a);
    let ev_ch2 = mk_event(cid_a, "oc_2", "ou_4", "group", "other chat");
    assert!(matches!(
        engine.evaluate(
            &ev_ch2,
            &[],
            &route_a,
            &cfg,
            Some(90.0),
            after_cd + Duration::seconds(2)
        ),
        AdmissionDecision::AllowWake { .. }
    ));

    let ev_ch_trip = mk_event(cid_a, "oc_3", "ou_5", "group", "5th on channel");
    let d_chan = engine.evaluate(
        &ev_ch_trip,
        &[],
        &route_a,
        &cfg,
        Some(90.0),
        after_cd + Duration::seconds(3),
    );
    assert!(matches!(
        d_chan,
        AdmissionDecision::CircuitBlocked { ref reason, .. } if reason.contains("per_channel")
    ));

    let mut cfg_b = BreakerConfig::default_for(cid_b, now);
    cfg_b.per_sender_limit = 10;
    cfg_b.per_chat_limit = 10;
    cfg_b.per_channel_limit = 10;
    cfg_b.global_limit = 5;
    cfg_b.global_window_secs = 60;
    let route_b = [mk_route(cid_b, true)];
    let ev_b1 = mk_event(cid_b, "oc_b", "ou_b1", "group", "5th global");
    assert!(matches!(
        engine.evaluate(
            &ev_b1,
            &[],
            &route_b,
            &cfg_b,
            Some(90.0),
            after_cd + Duration::seconds(4)
        ),
        AdmissionDecision::AllowWake { .. }
    ));
    let ev_b2 = mk_event(cid_b, "oc_b", "ou_b2", "group", "6th global trips");
    let d_global = engine.evaluate(
        &ev_b2,
        &[],
        &route_b,
        &cfg_b,
        Some(90.0),
        after_cd + Duration::seconds(5),
    );
    assert!(matches!(
        d_global,
        AdmissionDecision::CircuitBlocked { ref reason, .. } if reason.contains("global")
    ));
}

fn provider_bucket(id: &str, status: &str, remaining_pct: f64) -> QuotaProvider {
    QuotaProvider {
        id: id.into(),
        label: id.into(),
        status: status.into(),
        buckets: vec![QuotaBucket {
            remaining_pct,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn quota_floor_shedding_and_manual_mode_switches() {
    let cid = ChannelId::new();
    let now = base_time();
    let mut cfg = BreakerConfig::default_for(cid, now);
    cfg.quota_floor_pct = 25.0;
    cfg.degrade_reply = Some("Quota low, static mode active.".into());

    let snapshot = QuotaSnapshot {
        providers: vec![
            provider_bucket("codex", "ok", 18.5),
            provider_bucket("broken", "error", 0.0),
        ],
        refreshed_at: None,
        refreshing: false,
    };
    let min_pct = min_quota_pct(&snapshot);
    assert_eq!(min_pct, Some(18.5));

    let route = [mk_route(cid, true)];
    let mut engine = AdmissionEngine::new();
    let ev = mk_event(cid, "oc_1", "ou_1", "group", "run build");

    let d_shed = engine.evaluate(&ev, &[], &route, &cfg, min_pct, now);
    assert!(matches!(
        d_shed,
        AdmissionDecision::QuotaShed {
            quota_min_pct,
            reply: Some(_),
            suppressed: false,
            ..
        } if (quota_min_pct - 18.5).abs() < 0.01
    ));
    let st_shed = engine.status(&cfg, AdmissionCounts::default(), min_pct, now);
    assert_eq!(st_shed.state, CircuitState::QuotaShed);

    cfg.mode = CircuitMode::Closed;
    let d_closed = engine.evaluate(&ev, &[], &route, &cfg, min_pct, now);
    assert!(matches!(d_closed, AdmissionDecision::AllowWake { .. }));

    cfg.mode = CircuitMode::Open;
    let d_open = engine.evaluate(&ev, &[], &route, &cfg, Some(99.0), now);
    assert!(matches!(
        d_open,
        AdmissionDecision::CircuitBlocked { ref reason, .. } if reason == "manual circuit open"
    ));
    let st_open = engine.status(&cfg, AdmissionCounts::default(), Some(99.0), now);
    assert_eq!(st_open.state, CircuitState::Open);
}
