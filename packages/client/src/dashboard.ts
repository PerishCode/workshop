import type { Usage } from "./types";

export interface Stalledturn {
  "turn_id": string;
  "group_id": string;
  "agent_id": string;
  "agent_name": string;
  role: string;
  "elapsed_ms": number;
  "tool_count": number;
}

export interface Turnstreak {
  category: string;
  ops: number;
  "serial_waves": number;
  "duration_ms": number;
}

export interface Turnopssummary {
  "total_ops": number;
  "edit_ops": number;
  streaks: Turnstreak[];
}

export interface Fleet {
  "total_groups": number;
  "active_groups": number;
  "total_agents": number;
  "streaming_agents": number;
  "error_agents": number;
  "working_agents"?: number;
  "idle_agents"?: number;
  "live_leases"?: number;
  "active_agents"?: number;
  "retired_agents"?: number;
  "inbox_timeouts"?: number;
  "stalled_turns"?: Stalledturn[];
}

export interface Bucket {
  key: string;
  label: string;
  turns: number;
  usage: Usage;
  "duration_ms": number;
  "completed_turns"?: number;
  "ended_turns"?: number;
  "success_rate"?: number;
  "billable_tokens"?: number;
  "cache_hit_pct"?: number;
  "quota_weight"?: number;
  "weighted_quota_units"?: number;
  "effective_weight"?: number;
  "coord_turns"?: number;
  "exec_turns"?: number;
  "coord_billable"?: number;
  "exec_billable"?: number;
  "zero_tool_turns"?: number;
  "one_tool_turns"?: number;
  "settled_tasks"?: number;
  "first_pass_tasks"?: number;
  "repair_tasks"?: number;
  "wasted_tokens"?: number;
}

export interface Usagemetrics {
  total: Usage;
  "cache_hit_rate": number;
  turns: number;
  "by_harness": Bucket[];
  "by_model": Bucket[];
  "by_group": Bucket[];
  "by_role"?: Bucket[];
  "coordination_by_origin"?: Bucket[];
  breakdown?: Usagebreakdown;
  "by_tier"?: Bucket[];
  "by_lane"?: Bucket[];
  "by_lane_tier"?: Bucket[];
  "by_provider"?: Bucket[];
  "avg_tokens_per_step"?: number;
  "uncached_input"?: number;
  "billable_tokens"?: number;
  "exact_quota_units"?: number;
  "max_context_tokens"?: number;
  "p90_tokens_per_step"?: number;
}

export interface Usagebreakdown {
  "by_role"?: Bucket[];
  "coordination_by_origin"?: Bucket[];
}

export interface Efficiency {
  "avg_turn_ms": number;
  "total_active_ms": number;
  "avg_task_cycle_ms": number;
  "tokens_per_settled_task": number;
  "wall_clock_busy_ms"?: number;
  "effective_concurrency"?: number;
  "single_thread_ratio"?: number;
  "avg_exec_ms"?: number;
  "avg_settle_lag_ms"?: number;
  "p90_task_cycle_ms"?: number;
  "leader_direct_edits"?: number;
  "total_edits"?: number;
  "leader_edit_ratio"?: number;
  "coordination_quota_share"?: number;
  "exec_tokens_per_completed_task"?: number;
}

export interface Quality {
  "total_tasks": number;
  "open_tasks": number;
  "settled_tasks": number;
  "first_pass_rate": number;
  "total_repairs": number;
  "failed_turns": number;
  "limited_turns": number;
  "cancelled_turns": number;
  "unknown_turns"?: number;
  "completed_turns"?: number;
  "wasted_ms"?: number;
  "wasted_time_ratio"?: number;
  "wasted_tokens"?: number;
  "active_open_tasks"?: number;
  "awaiting_review_tasks"?: number;
  "verified_tasks"?: number;
  "terminal_settlement_rate"?: number;
}

export interface Streakbucket {
  bucket: string;
  streaks: number;
  ops: number;
  "duration_ms": number;
  "ops_ratio": number;
  "duration_ratio": number;
}

export interface Categorystats {
  category: string;
  ops: number;
  "duration_ms": number;
  "streak_ge3_ops": number;
  "streak_ge3_ops_ratio": number;
  "streak_ge3_duration_ms": number;
  "streak_ge3_duration_ratio": number;
  "avg_serial_waves": number;
}

export interface Topstreak {
  "turn_id": string;
  "group_id": string;
  "agent_id": string;
  "agent_name": string;
  category: string;
  ops: number;
  "serial_waves": number;
  "duration_ms": number;
}

export interface Operationsmetrics {
  "total_ops": number;
  "total_streaks": number;
  "total_duration_ms": number;
  "ge4_ops_ratio": number;
  "ge4_duration_ratio": number;
  "avg_serial_waves": number;
  "serial_streak_ops_ratio": number;
  "repeated_prefix_alerts_24h"?: number;
  "firing_prefix_alerts"?: number;
  buckets: Streakbucket[];
  "by_category": Categorystats[];
  "top_streaks": Topstreak[];
}

export type Dashboardwindow = "1h" | "6h" | "24h" | "7d" | "30d" | "all";

export type Quotastatus = "ok" | "stale" | "error" | "unavailable";

export interface Quotabucket {
  id: string;
  label: string;
  window: string;
  "remaining_pct": number;
  "used_pct": number;
  "reset_at"?: string | null;
  detail?: string | null;
}

export interface Quotaprovider {
  id: string;
  label: string;
  status: Quotastatus;
  plan?: string | null;
  buckets: Quotabucket[];
  error?: string | null;
  "updated_at": string;
}

export interface Quotasnapshot {
  providers: Quotaprovider[];
  "refreshed_at"?: string | null;
  refreshing: boolean;
}

export interface Quotahistory {
  snapshots: Quotasnapshot[];
  count: number;
}

export interface Slowhumanturn {
  "turn_id": string;
  "group_id": string;
  "agent_id": string;
  "agent_name": string;
  "duration_ms": number;
  "tool_calls": number;
  "started_at": string;
}

export interface Humanturnlatency {
  "sample_count": number;
  "p50_ms": number;
  "p90_ms": number;
  "max_ms": number;
  "threshold_ms": number;
  "slow_count": number;
  "slow_turns": Slowhumanturn[];
}

export interface Leaderstreakalert {
  "turn_id": string;
  "group_id": string;
  "agent_id": string;
  "tool_calls": number;
  "read_calls": number;
  "duration_ms": number;
  "started_at": string;
}

export interface Leadertoolstreakalerts {
  "tool_budget": number;
  "over_budget_turns": number;
  "read_heavy_turns": number;
  recent: Leaderstreakalert[];
}

export interface Compactrecoveryoverhead {
  "compact_count": number;
  "recovery_read_calls": number;
  "total_read_calls": number;
  "recovery_read_ratio": number;
}

export interface Canarycohort {
  groups: number;
  "settled_tasks": number;
  "first_pass_tasks": number;
  "first_pass_rate": number;
  "repair_tasks": number;
  "repair_rate": number;
  "avg_duration_ms": number;
  "avg_billable_per_task": number;
  "billable_tokens": number;
}

export interface Canarycomparison {
  canary: Canarycohort;
  control: Canarycohort;
}

export interface Tieralert {
  kind: string;
  "group_id": string;
  "group_title": string;
  "agent_id"?: string | null;
  "agent_name"?: string | null;
  detail: string;
}

export interface Stalledgroup {
  "group_id": string;
  "group_title": string;
  reason: string;
  "idle_mins": number;
  "last_leader_seq"?: number | null;
  excerpt?: string | null;
  fingerprint: string;
}

export interface Dashboard {
  window?: Dashboardwindow;
  fleet: Fleet;
  usage: Usagemetrics;
  efficiency: Efficiency;
  quality: Quality;
  operations?: Operationsmetrics;
  "human_turn_latency"?: Humanturnlatency;
  "leader_tool_streak_alerts"?: Leadertoolstreakalerts;
  "compact_recovery_overhead"?: Compactrecoveryoverhead;
  "canary_comparison"?: Canarycomparison;
  "tier_overprovisioning_alerts"?: Tieralert[];
  "stalled_groups"?: Stalledgroup[];
  command?: Command;
}

export type Diagkind =
  | "jank"
  | "freeze"
  | "longtask"
  | "sse_disconnect"
  | "sse_reconnect"
  | "sse_error"
  | "sse_burst"
  | "boot_change"
  | "web_change"
  | "snapshot_fetch"
  | "snapshot_apply"
  | "reload"
  | "error"
  | "breadcrumb";

export interface Diagevent {
  at: string;
  kind: Diagkind;
  "duration_ms"?: number;
  bytes?: number;
  count?: number;
  route?: string;
  "boot_id"?: string;
  "web_version"?: string;
  detail?: string;
}

export interface Diagbatch {
  "session_id": string;
  "client_version"?: string;
  "boot_id"?: string;
  "web_version"?: string;
  route?: string;
  events: Diagevent[];
}

export interface Diagreceipt {
  accepted: number;
  "total_stored": number;
  path: string;
}

export interface Diagoptions {
  token?: string;
  signal?: AbortSignal;
  timeout?: number;
  keepalive?: boolean;
}

export async function diagnostics(base: string, batch: Diagbatch, options: Diagoptions = {}): Promise<Diagreceipt> {
  const headers = new Headers({ Accept: "application/json", "Content-Type": "application/json" });
  if (options.token) headers.set("Authorization", "Bearer " + options.token);
  const url = base.replace(/\/$/, "") + "/api/v1/diagnostics/client";
  const timeout = options.timeout ?? 5000;
  const timed = timeout > 0 && typeof AbortSignal.timeout === "function" ? AbortSignal.timeout(timeout) : undefined;
  const signal =
    options.signal && timed && typeof AbortSignal.any === "function"
      ? AbortSignal.any([options.signal, timed])
      : (options.signal ?? timed);
  const response = await fetch(url, {
    credentials: "include",
    headers,
    method: "POST",
    body: JSON.stringify(batch),
    signal,
    keepalive: options.keepalive,
  });
  const raw = await response.text();
  let value: unknown;
  try {
    value = raw ? JSON.parse(raw) : undefined;
  } catch {
    value = raw;
  }
  if (!response.ok) {
    const obj = value as { error?: { message?: string } | string; message?: string } | undefined;
    const msg =
      (typeof obj?.error === "object" ? obj.error?.message : undefined) ??
      obj?.message ??
      (typeof obj?.error === "string" ? obj.error : undefined) ??
      response.statusText;
    throw new Error(typeof msg === "string" && msg ? msg : `HTTP ${response.status}`);
  }
  return value as Diagreceipt;
}

export interface Deputyalert {
  "agent_id": string;
  "agent_name": string;
  "group_id"?: string | null;
  "firing_total"?: number;
  "firing_count"?: number;
  "firing_high"?: number;
  "high_count"?: number;
  "resolved_window"?: number;
  "resolved_count"?: number;
}
export interface Firingalert {
  id: string;
  severity: string;
  kind: string;
  summary: string;
  occurrences?: number;
  "group_id"?: string | null;
  "group_title"?: string | null;
  "deputy_agent_id"?: string | null;
  "deputy_name"?: string | null;
  "routed_agent_id"?: string | null;
  "routed_agent_name"?: string | null;
  "created_at"?: string | null;
  "fired_at"?: string | null;
  "last_seen_at"?: string | null;
  "updated_at"?: string | null;
}
export interface Commandalerts {
  "firing_total"?: number;
  "firing_high"?: number;
  "firing_warn"?: number;
  "resolved_window"?: number;
  "suppressed_occurrences_window"?: number;
  "by_deputy"?: Deputyalert[];
  "recent_firing"?: Firingalert[];
}
export interface Commanddispatch {
  id: string;
  title?: string | null;
  summary?: string | null;
  status?: string | null;
  "group_id"?: string | null;
  "group_title"?: string | null;
  "target_group_id"?: string | null;
  "target_group_title"?: string | null;
  "created_at"?: string | null;
  "updated_at"?: string | null;
}
export interface Commandgroup {
  "group_id"?: string | null;
  id?: string | null;
  title: string;
  "latest_dispatch_summary"?: string | null;
  "latest_dispatch"?: Commanddispatch | null;
  "active_open_tasks"?: number;
  "working_agents"?: number;
  "blocked_tasks"?: number;
  "firing_alerts"?: number;
  "awaiting_review_tasks"?: number;
  "updated_at"?: string | null;
  status?: "decision" | "alert" | "working" | "review" | "queued" | "idle";
  "current_focus"?: string | null;
  "current_focus_kind"?: string | null;
  "deputy_label"?: string | null;
  "domain_label"?: string | null;
  "queued_dispatches"?: number;
  "pending_decisions"?: number;
  "next_timer_at"?: string | null;
  "last_activity_at"?: string | null;
}
export interface Commandinitiatives {
  "pending_interactions"?: number;
  "active_dispatches"?: Commanddispatch[];
  "active_groups"?: Commandgroup[];
  "queued_dispatches"?: number;
  "active_timers"?: number;
  "idle_groups_count"?: number;
  "idle_groups"?: Commandgroup[];
}
export interface Command {
  alerts?: Commandalerts;
  initiatives?: Commandinitiatives;
}
