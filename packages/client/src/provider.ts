import type { Dashboardwindow, Timestamp } from "./types";

export type Wireapi = "responses" | "chat" | "anthropic";

export interface Provider {
  id: string;
  name: string;
  harness: "codex" | "pi";
  "base_url": string;
  "wire_api": Wireapi;
  "has_api_key": boolean;
  "api_key_hint": string | null;
  "created_at": Timestamp;
  "updated_at": Timestamp;
}

export interface Providerinput {
  name: string;
  "base_url": string;
  "wire_api"?: Wireapi;
  "api_key": string;
  harness?: "codex" | "pi";
}

export interface Providerprobeinput {
  model?: string;
  "wire_api"?: Wireapi;
  "timeout_secs"?: number;
}

export interface Providerprobe {
  ok: boolean;
  provider: string;
  "provider_id": string;
  harness: string;
  "wire_api": Wireapi;
  endpoint: string;
  model: string | null;
  "http_status": number | null;
  "latency_ms": number;
  "response_preview": string | null;
  error: string | null;
}

export type Circuitmode = "auto" | "open" | "closed";
export type Circuitstate = "closed" | "open" | "quota_shed";
export type Channelstatus = "disconnected" | "connecting" | "connected" | "degraded" | "paused" | "retired";

export interface Channelfunnel {
  "ingress_total": number;
  "handled_zero_token": number;
  "breaker_blocked": number;
  "quota_shed": number;
  quarantined: number;
  "alert_folded": number;
  "woke_turns": number;
}

export interface Channeldeliveries {
  applied: number;
  pending: number;
  failed: number;
  unknown: number;
}

export interface Channelattribution {
  turns: number;
  "input_tokens": number;
  "output_tokens": number;
  "total_tokens": number;
}

export interface Channelmetric {
  id: string;
  name: string;
  kind: string;
  status: Channelstatus;
  connected: boolean;
  "last_error": string | null;
  "circuit_mode": Circuitmode;
  "quota_floor_pct": number;
  funnel: Channelfunnel;
  deliveries: Channeldeliveries;
  attribution: Channelattribution;
}

export interface Channelsummary {
  "total_channels": number;
  "connected_channels": number;
  "degraded_channels": number;
  "paused_channels": number;
  "ingress_total": number;
  "handled_zero_token": number;
  "breaker_blocked": number;
  "quota_shed": number;
  quarantined: number;
  "alert_folded": number;
  "woke_turns": number;
  "deliveries_applied": number;
  "deliveries_pending": number;
  "deliveries_failed": number;
  "deliveries_unknown": number;
  "attributed_tokens": number;
}

export interface Channeloverview {
  window: Dashboardwindow;
  summary: Channelsummary;
  channels: Channelmetric[];
}

export interface Breakerconfig {
  "channel_id": string;
  mode: Circuitmode;
  "per_sender_limit": number;
  "per_sender_window_secs": number;
  "per_chat_limit": number;
  "per_chat_window_secs": number;
  "per_channel_limit": number;
  "per_channel_window_secs": number;
  "global_limit": number;
  "global_window_secs": number;
  "cooldown_secs": number;
  "quota_floor_pct": number;
  "quarantine_reply"?: string | null;
  "degrade_reply"?: string | null;
  "reply_cooldown_secs"?: number;
  "updated_at": Timestamp;
}

export interface Circuitstatus {
  "channel_id": string;
  mode: Circuitmode;
  state: Circuitstate;
  reason?: string | null;
  "cooldown_until"?: Timestamp | null;
  "handled_0token_today": number;
  "blocked_today": number;
  "wakes_today": number;
  "quota_min_pct"?: number | null;
}

export interface Channelcircuit {
  config: Breakerconfig;
  status: Circuitstatus;
}

export interface Circuitpatch {
  mode?: Circuitmode;
  "quota_floor_pct"?: number;
  "per_sender_limit"?: number;
  "per_sender_window_secs"?: number;
  "per_chat_limit"?: number;
  "per_chat_window_secs"?: number;
  "per_channel_limit"?: number;
  "per_channel_window_secs"?: number;
  "global_limit"?: number;
  "global_window_secs"?: number;
  "cooldown_secs"?: number;
  "quarantine_reply"?: string;
  "clear_quarantine_reply"?: boolean;
  "degrade_reply"?: string;
  "clear_degrade_reply"?: boolean;
  "reply_cooldown_secs"?: number;
}

export type Ruleaction =
  | { type: "static_reply"; text?: string | null; "card_json"?: unknown }
  | { type: "drop_silent" }
  | { type: "pass_to_breaker" };

export interface Channelrule {
  id: string;
  "channel_id": string;
  priority: number;
  enabled: boolean;
  "chat_type"?: string | null;
  "chat_id"?: string | null;
  "sender_id"?: string | null;
  prefix?: string | null;
  keyword?: string | null;
  action: Ruleaction;
  "cooldown_secs": number;
  "created_at": Timestamp;
  "updated_at": Timestamp;
}

export interface Channelrecord {
  id: string;
  name: string;
  kind: string;
  mode: "ingress_only" | "ingress_and_delivery" | "paused";
  status: Channelstatus;
  "delivery_policy": "disabled" | "secretary_only";
  "app_id"?: string | null;
  "bot_open_id"?: string | null;
  "admin_open_id"?: string | null;
  "has_credentials": boolean;
  "credential_hint"?: string | null;
  "last_event_at"?: Timestamp | null;
  "last_error"?: string | null;
  "created_at": Timestamp;
  "updated_at": Timestamp;
  "retired_at"?: Timestamp | null;
}
