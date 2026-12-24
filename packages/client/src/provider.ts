import type { Chatprofile, Personprofile } from "./project";
import type { Channeldraft, Dashboardwindow, Json, Timestamp } from "./types";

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
  admitted?: number;
  filtered?: number;
  dropped?: number;
  "ingress_total": number;
  "handled_zero_token": number;
  "breaker_blocked": number;
  "quota_shed": number;
  quarantined: number;
  "alert_folded": number;
  "woke_turns": number;
}

export interface Channeldeliveries {
  "message_applied"?: number;
  "message_pending"?: number;
  "message_failed"?: number;
  "message_unknown"?: number;
  "ephemeral_applied"?: number;
  "ephemeral_failed"?: number;
  applied: number;
  pending: number;
  failed: number;
  unknown: number;
}

export interface Channelattribution {
  "billable_tokens"?: number;
  "cached_tokens"?: number;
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
  admitted?: number;
  filtered?: number;
  dropped?: number;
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
  "message_deliveries_applied"?: number;
  "message_deliveries_pending"?: number;
  "message_deliveries_failed"?: number;
  "message_deliveries_unknown"?: number;
  "ephemeral_deliveries_applied"?: number;
  "ephemeral_deliveries_failed"?: number;
  "attributed_billable_tokens"?: number;
  "attributed_turns"?: number;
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
  "footer_mode"?: "auto" | "card_only" | "off";
  "preserve_periods"?: boolean;
  "app_id"?: string | null;
  "bot_open_id"?: string | null;
  "admin_open_id"?: string | null;
  "alert_agent_id"?: string | null;
  "has_credentials": boolean;
  "credential_hint"?: string | null;
  "last_event_at"?: Timestamp | null;
  "last_error"?: string | null;
  "created_at": Timestamp;
  "updated_at": Timestamp;
  "retired_at"?: Timestamp | null;
}

export interface Channelpatch {
  mode?: "ingress_only" | "ingress_and_delivery" | "paused";
  "delivery_policy"?: "disabled" | "secretary_only";
  "footer_mode"?: "auto" | "card_only" | "off";
  "preserve_periods"?: boolean;
  "app_id"?: string | null;
  "bot_open_id"?: string | null;
  "admin_open_id"?: string | null;
  "alert_agent_id"?: string | null;
  "alert_agent"?: string | null;
}

export interface Draftinput
  extends Omit<Channeldraft, "id" | "channel_id" | "status" | "gate_verdict" | "created_at" | "updated_at"> {}

export interface Ruleinput {
  priority?: number;
  enabled?: boolean;
  "chat_type"?: string;
  "chat_id"?: string;
  "sender_id"?: string;
  prefix?: string;
  keyword?: string;
  action: Ruleaction;
  "cooldown_secs"?: number;
}

export interface Rulepatch {
  priority?: number;
  enabled?: boolean;
  "chat_type"?: string;
  "clear_chat_type"?: boolean;
  "chat_id"?: string;
  "clear_chat_id"?: boolean;
  "sender_id"?: string;
  "clear_sender_id"?: boolean;
  prefix?: string;
  "clear_prefix"?: boolean;
  keyword?: string;
  "clear_keyword"?: boolean;
  action?: Ruleaction;
  "cooldown_secs"?: number;
}

export type Threadorder = "asc" | "desc";
export type Threaditemkind = "inbound" | "outbound" | "security";
export type Outboundsource = "delivery" | "draft";
export type Actorkind = "bot" | "user";

export interface Sealedsecret {
  key: string;
  "sha256_prefix": string;
  "expires_at": string;
  burned: boolean;
}

export interface Channellivestatus {
  closed?: boolean;
  stage?: string | null;
  label?: string | null;
  eta?: string | null;
  "updated_at"?: string | null;
}

export interface Channelthread {
  "channel_id"?: string;
  "chat_id": string;
  "thread_id"?: string | null;
  "anchor_key"?: string | null;
  "chat_type"?: "p2p" | "group" | null;
  "display_name"?: string | null;
  "chat_name"?: string | null;
  "peer_name"?: string | null;
  "peer_open_id"?: string | null;
  "peer_profile"?: Personprofile | null;
  "chat_profile"?: Chatprofile | null;
  "active_live_stage"?: string | null;
  "live_status"?: Channellivestatus | null;
  "sender_name"?: string | null;
  "sender_id"?: string | null;
  "msg_count"?: number;
  "message_count"?: number;
  "inbound_count"?: number;
  "outbound_count"?: number;
  "has_user_actor"?: boolean;
  "user_actor_count"?: number;
  "risk_count"?: number;
  "security_event_count"?: number;
  "live_open"?: boolean;
  "max_risk_severity"?: string | null;
  muted?: boolean;
  quarantined?: boolean;
  "last_at"?: Timestamp | null;
  "last_preview"?: string | null;
  "last_msg_type"?: string | null;
  "last_direction"?: string | null;
  tags?: string[];
}

export interface Channelthreadsquery {
  "chat_id"?: string;
  "chat_type"?: "p2p" | "group";
  limit?: number;
  cursor?: string;
  q?: string;
  tag?: string;
}

export interface Channelthreadspage {
  "channel_id": string;
  threads: Channelthread[];
  "next_cursor": string | null;
  "prev_cursor"?: string | null;
  "has_more": boolean;
}

export interface Channelthreaditem {
  id: string;
  kind: Threaditemkind;
  at?: Timestamp;
  "created_at"?: Timestamp;
  source?: Outboundsource;
  "chat_id"?: string | null;
  "thread_id"?: string | null;
  "anchor_key"?: string | null;
  sender?: string | null;
  "sender_id"?: string | null;
  "sender_name"?: string | null;
  "sender_profile"?: Personprofile | null;
  "sealed_secrets"?: Sealedsecret[];
  "active_live_status"?: Channellivestatus | null;
  "live_status"?: Channellivestatus | null;
  "sender_type"?: string | null;
  "chat_name"?: string | null;
  "actor_agent_id"?: string | null;
  "actor_kind"?: Actorkind | null;
  "delegated_by"?: string | null;
  "msg_type"?: string | null;
  "payload_kind"?: string | null;
  disposition?: string | null;
  "disposition_reason"?: string | null;
  "mentioned_bot"?: boolean;
  status?: string | null;
  "template_name"?: string | null;
  "summary_text"?: string | null;
  "rendered_text"?: string | null;
  text?: string | null;
  "raw_payload_json"?: string | Json | null;
  "detail_json"?: string | Json | null;
  detail?: Json | null;
  "raw_outbound_json"?: string | Json | null;
  "raw_truncated"?: boolean;
  "risk_flags"?: string[];
  "external_id"?: string | null;
  "external_message_id"?: string | null;
  "delivery_kind"?: "message" | "ephemeral_status";
  "live_stages_count"?: number;
  "live_stages"?: string[];
  "delivery_id"?: string | null;
  "draft_id"?: string | null;
  "dispatch_group_id"?: string | null;
  "dispatch_group_title"?: string | null;
  "source_ingress_id"?: string | null;
  severity?: string | null;
  "event_kind"?: string | null;
  code?: string | null;
  "rule_id"?: string | null;
  summary?: string | null;
  "source_ref"?: string | null;
  "excerpt_redacted"?: string | null;
}

export interface Channelsecurityevent {
  id: string;
  "channel_id": string;
  "ingress_id"?: string | null;
  "anchor_key"?: string | null;
  "chat_id"?: string | null;
  "thread_id"?: string | null;
  direction?: string;
  "sender_id"?: string | null;
  "actor_agent_id"?: string | null;
  "actor_label"?: string | null;
  severity: string;
  kind?: string | null;
  "event_kind"?: string | null;
  code?: string | null;
  "rule_id"?: string | null;
  summary?: string | null;
  "detail_json"?: string | Json | null;
  detail?: Json | null;
  "risk_flags"?: string[];
  "excerpt_redacted"?: string | null;
  "source_ref"?: string | null;
  "created_at": Timestamp;
}

export interface Channeldispatchref {
  id: string;
  "target_group_id": string;
  "target_group_title"?: string | null;
  summary?: string | null;
  status?: string | null;
  "source_ingress_id"?: string | null;
  "created_at"?: Timestamp | null;
}

export interface Channelthreadquery {
  "thread_id"?: string;
  limit?: number;
  cursor?: string;
  before?: string;
  after?: string;
  order?: Threadorder;
  "include_ephemeral"?: boolean;
}

export interface Channelthreadpage {
  "channel_id": string;
  "chat_id": string;
  "thread_id"?: string | null;
  "peer_profile"?: Personprofile | null;
  "chat_profile"?: Chatprofile | null;
  items: Channelthreaditem[];
  "security_events": Channelsecurityevent[];
  dispatches?: Channeldispatchref[];
  "next_cursor": string | null;
  "prev_cursor"?: string | null;
  "has_more": boolean;
  "has_older"?: boolean;
  "retention_days"?: number;
}

export interface Ingressevent {
  id: string;
  "channel_id": string;
  "chat_id"?: string | null;
  "thread_id"?: string | null;
  "anchor_key"?: string | null;
  "sender_id"?: string | null;
  "sender_name"?: string | null;
  "sender_profile"?: Personprofile | null;
  "chat_name"?: string | null;
  "msg_type"?: string | null;
  text?: string | null;
  "raw_payload_json"?: string | Json | null;
  "detail_json"?: string | Json | null;
  detail?: Json | null;
  "risk_flags"?: string[];
  disposition?: string | null;
  "external_id"?: string | null;
  "created_at": Timestamp;
}

export interface Ingressquery {
  "channel_id"?: string;
  "group_id"?: string;
  "chat_id"?: string;
  "anchor_key"?: string;
  limit?: number;
}
