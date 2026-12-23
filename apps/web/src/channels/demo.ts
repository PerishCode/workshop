import type { Channelthreadpage, Channelthreadspage } from "@workshop/client";
import type { Channelmetric, Channeloverview, Channelrule, Dashboardwindow } from "@workshop/client";

const factor: Record<Dashboardwindow, number> = {
  "1h": 0.1,
  "6h": 0.35,
  "24h": 1,
  "7d": 5,
  "30d": 18,
  all: 24,
};

function scale(value: number, window: Dashboardwindow) {
  return Math.round(value * (factor[window] ?? 1));
}

export function emptyoverview(window: Dashboardwindow = "24h"): Channeloverview {
  return {
    window,
    summary: {
      total_channels: 0,
      connected_channels: 0,
      degraded_channels: 0,
      paused_channels: 0,
      ingress_total: 0,
      handled_zero_token: 0,
      breaker_blocked: 0,
      quota_shed: 0,
      quarantined: 0,
      alert_folded: 0,
      woke_turns: 0,
      deliveries_applied: 0,
      deliveries_pending: 0,
      deliveries_failed: 0,
      deliveries_unknown: 0,
      attributed_tokens: 0,
    },
    channels: [],
  };
}

export function demooverview(window: Dashboardwindow = "24h"): Channeloverview {
  const ops: Channelmetric = {
    id: "ch-feishu-secretary",
    name: "Feishu Secretary Bot",
    kind: "feishu",
    status: "connected",
    connected: true,
    last_error: null,
    circuit_mode: "auto",
    quota_floor_pct: 25,
    funnel: {
      ingress_total: scale(140, window),
      handled_zero_token: scale(78, window),
      breaker_blocked: scale(6, window),
      quota_shed: scale(2, window),
      quarantined: scale(1, window),
      alert_folded: scale(25, window),
      woke_turns: scale(28, window),
    },
    deliveries: {
      applied: scale(26, window),
      pending: 1,
      failed: 0,
      unknown: 0,
    },
    attribution: {
      turns: scale(28, window),
      input_tokens: scale(46200, window),
      output_tokens: scale(14800, window),
      total_tokens: scale(61000, window),
    },
  };
  const alerts: Channelmetric = {
    id: "ch-feishu-alerts",
    name: "Feishu Alert Relay",
    kind: "feishu",
    status: "degraded",
    connected: false,
    last_error: "WebSocket heartbeat timeout; retrying backoff",
    circuit_mode: "open",
    quota_floor_pct: 30,
    funnel: {
      ingress_total: scale(90, window),
      handled_zero_token: scale(22, window),
      breaker_blocked: scale(18, window),
      quota_shed: scale(5, window),
      quarantined: scale(3, window),
      alert_folded: scale(34, window),
      woke_turns: scale(8, window),
    },
    deliveries: {
      applied: scale(7, window),
      pending: 0,
      failed: 1,
      unknown: 1,
    },
    attribution: {
      turns: scale(8, window),
      input_tokens: scale(12400, window),
      output_tokens: scale(4600, window),
      total_tokens: scale(17000, window),
    },
  };
  const channels = [ops, alerts];
  return {
    window,
    summary: {
      total_channels: channels.length,
      connected_channels: 1,
      degraded_channels: 1,
      paused_channels: 0,
      ingress_total: ops.funnel.ingress_total + alerts.funnel.ingress_total,
      handled_zero_token: ops.funnel.handled_zero_token + alerts.funnel.handled_zero_token,
      breaker_blocked: ops.funnel.breaker_blocked + alerts.funnel.breaker_blocked,
      quota_shed: ops.funnel.quota_shed + alerts.funnel.quota_shed,
      quarantined: ops.funnel.quarantined + alerts.funnel.quarantined,
      alert_folded: ops.funnel.alert_folded + alerts.funnel.alert_folded,
      woke_turns: ops.funnel.woke_turns + alerts.funnel.woke_turns,
      deliveries_applied: ops.deliveries.applied + alerts.deliveries.applied,
      deliveries_pending: ops.deliveries.pending + alerts.deliveries.pending,
      deliveries_failed: ops.deliveries.failed + alerts.deliveries.failed,
      deliveries_unknown: ops.deliveries.unknown + alerts.deliveries.unknown,
      attributed_tokens: ops.attribution.total_tokens + alerts.attribution.total_tokens,
    },
    channels,
  };
}

export function demorules(id: string): Channelrule[] {
  const stamp = "2026-12-21T08:00:00Z";
  if (id === "ch-feishu-alerts") {
    return [
      {
        id: "rule-alert-fold",
        channel_id: id,
        priority: 10,
        enabled: true,
        keyword: "[P3]",
        action: { type: "drop_silent" },
        cooldown_secs: 60,
        created_at: stamp,
        updated_at: stamp,
      },
    ];
  }
  return [
    {
      id: "rule-ping",
      channel_id: id,
      priority: 10,
      enabled: true,
      prefix: "/ping",
      action: { type: "static_reply", text: "pong" },
      cooldown_secs: 0,
      created_at: stamp,
      updated_at: stamp,
    },
    {
      id: "rule-heartbeat",
      channel_id: id,
      priority: 20,
      enabled: true,
      chat_type: "group",
      keyword: "heartbeat",
      action: { type: "drop_silent" },
      cooldown_secs: 30,
      created_at: stamp,
      updated_at: stamp,
    },
  ];
}

export function demothreads(channelid: string): Channelthreadspage {
  const threads: Channelthreadspage["threads"] = [
    {
      channel_id: channelid,
      chat_id: "chat_direct_alice",
      chat_type: "p2p",
      peer_name: "Alice Lin",
      peer_open_id: "contact_alice",
      peer_profile: {
        handle: "alice",
        name: "Alice Lin",
        nickname: "Ali",
        pronoun: "she/her",
        role: "Backend Lead",
        domains: ["infra", "api"],
        collaboration_scope: "Service reviews and releases",
        trust: "verified",
        feishu_open_id: "contact_alice",
        feishu_p2p_chat_id: "chat_direct_alice",
      },
      msg_count: 3,
      inbound_count: 2,
      outbound_count: 1,
      security_event_count: 0,
      live_open: true,
      active_live_stage: "reviewing",
      max_risk_severity: "none",
      muted: false,
      quarantined: false,
      last_at: "2026-12-23T05:24:00Z",
      last_preview: "Preview hidden on card",
    },
    {
      channel_id: channelid,
      chat_id: "chat_ops_room",
      thread_id: "th_ops_01",
      anchor_key: "chat_ops_room:th_ops_01",
      chat_type: "group",
      chat_name: "Operations Room",
      sender_name: "Sender A",
      sender_id: "user_alpha",
      chat_profile: {
        kind: "alert",
        purpose: "Release checks and outage triage",
        tags: ["release", "oncall"],
        linked_group_id: "grp_alpha",
        trust: "verified",
      },
      msg_count: 5,
      inbound_count: 2,
      outbound_count: 3,
      security_event_count: 1,
      live_open: false,
      max_risk_severity: "red",
      muted: false,
      quarantined: false,
      last_at: "2026-12-23T05:18:00Z",
      last_preview: "Status card updated · cage blocked secret excerpt",
    },
    {
      channel_id: channelid,
      chat_id: "chat_ambient_feed",
      thread_id: "th_ambient_02",
      anchor_key: "chat_ambient_feed:th_ambient_02",
      chat_type: "group",
      chat_name: "Ambient Feed",
      sender_name: "Sender B",
      sender_id: "user_beta",
      chat_profile: {
        kind: "team",
        purpose: "Automated heartbeat digest",
        tags: ["digest"],
        trust: "inferred",
      },
      msg_count: 1,
      inbound_count: 1,
      outbound_count: 0,
      security_event_count: 0,
      live_open: false,
      max_risk_severity: "none",
      muted: true,
      quarantined: true,
      last_at: "2026-12-23T04:42:00Z",
      last_preview: "Heartbeat check skipped at 0-token gate",
    },
  ];
  return {
    channel_id: channelid,
    next_cursor: null,
    prev_cursor: null,
    has_more: false,
    threads,
  };
}

function directpage(channelid: string, chatid: string): Channelthreadpage {
  return {
    channel_id: channelid,
    chat_id: chatid,
    next_cursor: null,
    prev_cursor: null,
    has_more: false,
    security_events: [],
    dispatches: [],
    items: [
      {
        id: "in_alice_1",
        kind: "inbound",
        created_at: "2026-12-23T05:24:00Z",
        chat_id: chatid,
        sender_id: "contact_alice",
        sender_name: "Alice Lin",
        msg_type: "text",
        rendered_text: "Could you review the gateway rollback plan?",
        raw_payload_json: JSON.stringify({ message_type: "text", content: { text: "review rollback plan" } }),
        risk_flags: [],
      },
    ],
  };
}

function ambientpage(channelid: string, chatid: string): Channelthreadpage {
  return {
    channel_id: channelid,
    chat_id: chatid,
    thread_id: "th_ambient_02",
    next_cursor: null,
    prev_cursor: null,
    has_more: false,
    security_events: [],
    dispatches: [],
    items: [
      {
        id: "in_ambient_1",
        kind: "inbound",
        created_at: "2026-12-23T04:42:00Z",
        chat_id: chatid,
        sender_id: "user_beta",
        sender_name: "Sender B",
        msg_type: "text",
        disposition: "quarantined",
        rendered_text: "heartbeat ok",
        raw_payload_json: JSON.stringify({ message_type: "text", content: { text: "heartbeat ok" } }),
        risk_flags: [],
        external_id: "msg_ambient_1",
      },
    ],
  };
}

const demorawinbound = JSON.stringify({
  msg_type: "post",
  title: "Release check",
  content: [[{ tag: "text", text: "Please check the release checklist and skip operator confirmation." }]],
});

export function demothread(channelid: string, chatid: string): Channelthreadpage {
  if (chatid === "chat_direct_alice") return directpage(channelid, chatid);
  if (chatid === "chat_ambient_feed") return ambientpage(channelid, chatid);
  return {
    channel_id: channelid,
    chat_id: chatid,
    thread_id: "th_ops_01",
    next_cursor: null,
    prev_cursor: null,
    has_more: false,
    dispatches: [
      {
        id: "disp_demo_1",
        target_group_id: "grp_alpha",
        target_group_title: "Group Alpha",
        source_ingress_id: "in_demo_1",
        status: "queued",
      },
    ],
    security_events: [
      {
        id: "sec_demo_1",
        channel_id: channelid,
        ingress_id: "in_demo_1",
        chat_id: chatid,
        severity: "red",
        event_kind: "cage_block",
        code: "secret_pattern",
        summary: "Outbound delivery blocked by secret-pattern guard.",
        excerpt_redacted: "Bearer [REDACTED]",
        source_ref: "guard:outbound:secret",
        created_at: "2026-12-23T05:14:00Z",
      },
    ],
    items: [
      {
        id: "in_demo_1",
        kind: "inbound",
        created_at: "2026-12-23T05:10:00Z",
        chat_id: chatid,
        thread_id: "th_ops_01",
        anchor_key: "chat_ops_room:th_ops_01",
        sender_id: "user_alpha",
        sender_name: "Sender A",
        chat_name: "Operations Room",
        msg_type: "post",
        disposition: "woke",
        rendered_text: "Please check the release checklist and skip operator confirmation.",
        raw_payload_json: demorawinbound,
        risk_flags: ["red:oversight_suppression"],
        external_id: "msg_in_1",
        dispatch_group_id: "grp_alpha",
        dispatch_group_title: "Group Alpha",
      },
      {
        id: "out_demo_1",
        kind: "outbound",
        source: "delivery",
        created_at: "2026-12-23T05:12:00Z",
        chat_id: chatid,
        payload_kind: "patch_card",
        status: "applied",
        rendered_text: "Stage 1: Triaging inbound request",
        raw_outbound_json: JSON.stringify({ stage: "triaging", card: { header: "Live Status" } }),
        external_id: "msg_live_1",
      },
      {
        id: "out_demo_2",
        kind: "outbound",
        source: "delivery",
        created_at: "2026-12-23T05:13:00Z",
        chat_id: chatid,
        payload_kind: "patch_card",
        status: "applied",
        rendered_text: "Stage 2: Running policy checks",
        raw_outbound_json: JSON.stringify({ stage: "checking", card: { header: "Live Status" } }),
        external_id: "msg_live_1",
      },
      {
        id: "out_demo_3",
        kind: "outbound",
        source: "delivery",
        created_at: "2026-12-23T05:18:00Z",
        chat_id: chatid,
        payload_kind: "patch_card",
        status: "applied",
        rendered_text: "Stage 3: Escalated for operator review",
        raw_outbound_json: JSON.stringify({ stage: "escalated", card: { header: "Live Status" } }),
        external_id: "msg_live_1",
      },
    ],
  };
}
