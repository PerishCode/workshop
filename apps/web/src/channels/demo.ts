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
