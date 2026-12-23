import type { Turnopssummary } from "./dashboard";
import type { Checkout, Item, Project } from "./project";
import type { Provider } from "./provider";
import type { Interaction, Task, Turnsteer } from "./task";
import type { Charter, Dispatch, Secretaryconfig, Wakealarm } from "./request";
export type Timestamp = string;
export type Draftstatus = "pending" | "published" | "discarded" | "blocked";
export type Drafttarget =
  | { type: "send_message"; "receive_id_type": string; "receive_id": string }
  | { type: "reply_message"; "message_id": string; "reply_in_thread": boolean };
export interface Channeldraft {
  id: string;
  "channel_id": string;
  status: Draftstatus;
  "author_group_id"?: string | null;
  "author_agent_id"?: string | null;
  "author_label": string;
  "source_ingress_id"?: string | null;
  "dedupe_key"?: string | null;
  target: Drafttarget;
  title?: string | null;
  markdown: string;
  "gate_verdict": string;
  "gate_reason"?: string | null;
  "delivery_id"?: string | null;
  "safe_receipt"?: string | null;
  "published_by"?: string | null;
  "published_at"?: Timestamp | null;
  "created_at": Timestamp;
  "updated_at": Timestamp;
}
export type Theme = "system" | "light" | "dark";
export type Dashtab = "overview" | "telemetry" | "operations" | "governance";
export type Grouptab = "metrics" | "governance";
export interface Preferences {
  theme: Theme;
  "dashboard_tab"?: Dashtab | null;
  "group_dashboard_tab"?: Grouptab | null;
}
export interface Telemetryevent {
  component: string;
  action: string;
  label?: string;
  track?: string;
  surface?: string;
  "group_id"?: string | null;
  "duration_ms"?: number;
  ts: string;
}
export interface Telemetrysummary {
  window?: string;
  surface?: string;
  "group_id"?: string;
  events: number;
  components?: Record<string, number>;
  actions?: Record<string, number>;
}
export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };
export type Harness = "codex" | "antigravity" | "pi";
export type Upgradestate = "idle" | "queued" | "draining" | "restarting";
export interface Health {
  status: "ready" | "pending" | "degraded";
  version: string;
  host: string;
  harnesses: Harness[];
  "boot_id"?: string;
  pid?: number;
  "started_at"?: Timestamp;
  "upgrade_available"?: boolean;
  "binary_changed"?: boolean;
  "web_changed"?: boolean;
  "web_version"?: string | null;
  "upgrade_state"?: Upgradestate;
  "active_agents"?: number;
  "busy_agents"?: number;
  "busy_names"?: string[];
  "upgrade_error"?: string | null;
  "event_seq"?: number;
  "runtime_host_pid"?: number | null;
  "runtime_protocol_version"?: number | null;
  "hot_upgrade_ready"?: boolean;
}
export interface Daemonstatus extends Health {
  "boot_id": string;
  pid: number;
  "started_at": Timestamp;
  "upgrade_available": boolean;
  "binary_changed": boolean;
  "web_changed": boolean;
  "web_version"?: string | null;
  "upgrade_state": Upgradestate;
  "active_agents": number;
  "busy_agents": number;
  "busy_names": string[];
  "upgrade_error": string | null;
}
export type Tier = "micro" | "light" | "standard" | "heavy";
export type Effort = "low" | "medium" | "high" | "xhigh";
export interface Enventry {
  key: string;
  value: string;
  source: string;
}
export interface Harnessinfo {
  kind: Harness;
  binary: string;
  available: boolean;
  version: string | null;
  "default_model": string | null;
  models: string[];
  "active_agents": number;
  "profile_path"?: string | null;
  env?: Enventry[];
}
export type Turnstate =
  | "queued"
  | "accepted"
  | "started"
  | "streaming"
  | "completed"
  | "unknown"
  | "failed"
  | "limited"
  | "auth"
  | "cancelled";
export interface Usage {
  input: number;
  output: number;
  cached: number;
  total: number;
  "context_used"?: number;
  "context_limit"?: number;
}
export interface Tooltrace {
  tool: string;
  detail: string;
}
export type Turnorigin = "human" | "board" | "task" | "system";
export interface Turn {
  id: string;
  "group_id": string;
  "agent_id": string;
  "lease_id": string;
  "template_id": string | null;
  harness: Harness;
  model: string;
  state: Turnstate;
  origin?: Turnorigin;
  "source_label"?: string | null;
  "source_ref"?: string | null;
  prompt: string;
  output: string;
  tools: Tooltrace[];
  "ops_summary"?: Turnopssummary | null;
  steers?: Turnsteer[];
  usage: Usage;
  "started_at": Timestamp;
  "ended_at": Timestamp | null;
  error: string | null;
}
export type Groupstatus = "active" | "paused" | "completed" | "archived";
export interface Group {
  id: string;
  title: string;
  goal: string | null;
  scope?: string | null;
  "bylaws_rev"?: number;
  "leader_agent_id": string | null;
  status: Groupstatus;
  labels?: string[];
  "parent_group_id"?: string | null;
  "sort_order"?: number;
  "retired_at"?: Timestamp | null;
  "retire_reason"?: string | null;
  "hint_muted"?: boolean;
  "hint_until_human"?: boolean;
  "hint_snoozed_until"?: Timestamp | null;
  "hint_interval_mins"?: number | null;
  "hint_consecutive"?: number;
  "last_hint_at"?: Timestamp | null;
  "last_human_at"?: Timestamp | null;
  "retired_agent_count"?: number;
  "created_at": Timestamp;
  "updated_at": Timestamp;
}
export type Hintcondition = "open_work" | "always";
export interface Hintconfig {
  enabled: boolean;
  "interval_mins": number;
  condition: Hintcondition;
  "max_consecutive": number;
  message: string;
}
export type Hintaction = "mute" | "unmute" | "snooze";
export type Hintcadence = "15m" | "30m" | "1h" | "2h" | "6h" | "24h" | "off" | "until_human";
export interface Grouphint {
  action?: Hintaction;
  cadence?: Hintcadence;
  "snooze_mins"?: number;
  "until_human"?: boolean;
  "interval_mins"?: number | null;
}
export interface Retireresult {
  group: Group;
  "retired_agents": number;
}
export interface Template {
  id: string;
  name: string;
  harness: Harness;
  tier: Tier;
  model: string;
  effort: Effort;
  description: string;
  context: string;
  builtin: boolean;
  "provider_id"?: string | null;
  "created_at": Timestamp;
  "updated_at": Timestamp;
}
export interface Agent {
  id: string;
  "group_id": string;
  "template_id": string | null;
  name: string;
  tags: string[];
  harness: Harness;
  tier: Tier;
  model: string;
  effort: Effort;
  context: string | null;
  cwd: string | null;
  "repo_root": string | null;
  "base_branch": string | null;
  "worktree_path": string | null;
  branch: string | null;
  "active_lease": string | null;
  "turn_state": Turnstate;
  "retired_at"?: Timestamp | null;
  "retire_reason"?: string | null;
  "provider_id"?: string | null;
  "created_at": Timestamp;
}
export interface Lease {
  id: string;
  "agent_id": string;
  "group_id": string;
  generation: number;
  harness: Harness;
  model: string;
  "token_hash": string;
  "thread_ref": string | null;
  active: boolean;
  "started_at": Timestamp;
  "ended_at": Timestamp | null;
  "charter_rev"?: number;
  "bylaws_rev"?: number;
}
export type Postorigin = "human" | "agent" | "system";
export interface Post {
  id: string;
  seq: number;
  "group_id": string;
  "author_agent_id": string | null;
  "author_label": string;
  "source_label"?: string | null;
  origin?: Postorigin;
  "system_event"?: string | null;
  body: string;
  mentions: string[];
  "woke_agent_ids": string[];
  "material_ids": string[];
  "created_at": Timestamp;
}
export interface Cursor {
  "agent_id": string;
  "last_seq": number;
  "updated_at": Timestamp;
}
export type Kind = "brief" | "diff" | "report" | "evidence" | "log" | "note";
export interface Material {
  id: string;
  "group_id": string;
  name: string;
  version: number;
  kind: Kind;
  content: string;
  "author_agent_id": string | null;
  "created_at": Timestamp;
}
export * from "./dashboard";
export * from "./task";
export interface Doctor {
  clean: boolean;
  dirty: boolean;
  detached: boolean;
  "off_default": boolean;
  ahead: number;
  behind: number;
  diverged: boolean;
  stale: boolean;
  branch: string | null;
  "head_sha": string;
  "default_branch": string | null;
}
export interface Upstream {
  branch: string;
  head: string;
}
export interface Ticket {
  item: string;
  target: string;
  branch: string;
  root: string;
  gitdir: string;
  "common_dir": string;
  "origin_sha256": string;
  "session_id": string;
  base: string;
  upstream: Upstream;
  "fetched_at": number;
  "owned_parent": string | null;
  candidate: string | null;
}
export interface Workcheck {
  ticket: Ticket;
  "head_sha": string;
  dirty: boolean;
  reused: boolean;
}
export type Outcome = "Ready" | "Removed" | "Retained" | "Partial" | "Unverified";
export interface Finish {
  outcome: Outcome;
  "head_sha": string;
  reference: string;
  reason: string | null;
}
export interface Inventory {
  paths: string[];
  visited: number;
  truncated: boolean;
}
export interface Git {
  root: string;
  gitdir: string;
  "common_dir": string;
  "head_sha": string;
  branch: string | null;
}
export interface Revision {
  checkout: Git;
  status: string;
  upstream: string | null;
  relation: string | null;
}
export interface Tree {
  digest: string;
  bytes: number;
  allocated: number;
  entries: number;
  device: number;
  inode: number;
}
export interface Target {
  path: string;
  tree: Tree;
}
export interface Plan {
  version: number;
  id: string;
  created: number;
  state: Revision;
  targets: Target[];
  retained: Target[];
  reason: string;
}
export type Progress = "Started" | "Deleted" | "Failed" | "Skipped";
export interface Row {
  path: string;
  status: Progress;
  reason: string;
  recovery: string | null;
}
export interface Report {
  id: string;
  created: number;
  digest: string;
  before: Revision;
  after: Revision | null;
  rows: Row[];
  estimated: number;
  available: [number, number];
  preserved: boolean;
  complete: boolean;
  error: string | null;
}
export interface Envelope {
  seq: number;
  "group_id": string | null;
  at: Timestamp;
  payload: Payload;
}
export type Payload =
  | { type: "charter_changed"; data: Charter }
  | { type: "preferences_changed"; data: Preferences }
  | { type: "group_changed"; data: Group }
  | { type: "groups_reordered"; data: { groups: Group[] } }
  | { type: "hint_config_changed"; data: Hintconfig }
  | { type: "secretary_config_changed"; data: Secretaryconfig }
  | { type: "dispatch_changed"; data: Dispatch }
  | { type: "wake_changed"; data: Wakealarm }
  | { type: "template_changed"; data: Template }
  | { type: "template_deleted"; data: { "template_id": string } }
  | { type: "provider_changed"; data: Provider }
  | { type: "provider_deleted"; data: { "provider_id": string } }
  | { type: "agent_changed"; data: Agent }
  | { type: "lease_changed"; data: Lease }
  | { type: "turn_delta"; data: { "lease_id": string; delta: string } }
  | { type: "turn_changed"; data: Turn }
  | { type: "tool_activity"; data: { "lease_id": string; tool: string; detail: string } }
  | { type: "post_created"; data: Post }
  | { type: "cursor_updated"; data: Cursor }
  | { type: "task_changed"; data: Task }
  | { type: "material_created"; data: Material }
  | { type: "usage_updated"; data: { "agent_id": string; "lease_id": string; usage: Usage } }
  | { type: "workspace_changed"; data: { "workspace_id": string } }
  | { type: "daemon_changed"; data: Daemonstatus }
  | { type: "project_changed"; data: Project }
  | { type: "item_changed"; data: Item }
  | { type: "item_deleted"; data: { "group_id": string; "item_id": string } }
  | { type: "checkout_changed"; data: Checkout }
  | { type: "interaction_changed"; data: Interaction };
export interface Turnpage {
  turns: Turn[];
  "has_older": boolean;
  "has_newer": boolean;
  "oldest_cursor": number | null;
  "newest_cursor": number | null;
}
export interface Postpage {
  posts: Post[];
  "has_older": boolean;
  "has_newer": boolean;
  "oldest_cursor": number | null;
  "newest_cursor": number | null;
}
export interface Window {
  oldest: number | null;
  newest: number | null;
  hasolder: boolean;
  hasnewer: boolean;
  loadingolder: boolean;
  loadingnewer: boolean;
  loaded: boolean;
}
export type {
  Fleet as FleetMetrics,
  Bucket as UsageBucket,
  Usagemetrics as UsageMetrics,
  Efficiency as EfficiencyMetrics,
  Quality as QualityMetrics,
  Stalledturn as StalledTurn,
  Streakbucket as StreakBucket,
  Categorystats as CategoryStats,
  Topstreak as TopStreak,
  Operationsmetrics as OperationsMetrics,
  Turnstreak as TurnStreak,
  Turnopssummary as TurnOpsSummary,
} from "./dashboard";
export type { Taskkind as TaskKind, Taskstatus as TaskStatus } from "./task";
export type {
  Upgradestate as UpgradeState,
  Daemonstatus as DaemonStatus,
  Harness as HarnessKind,
  Harnessinfo as HarnessStatus,
  Turnstate as TurnState,
  Turnorigin as TurnOrigin,
  Postorigin as PostOrigin,
  Tooltrace as ToolTrace,
  Usage as TokenUsage,
  Groupstatus as GroupStatus,
  Hintcondition as HintCondition,
  Hintconfig as HintConfig,
  Hintaction as HintAction,
  Hintcadence as HintCadence,
  Grouphint as GroupHint,
  Retireresult as RetireResult,
  Kind as MaterialKind,
  Outcome as FinishOutcome,
  Finish as FinishResult,
  Envelope as EventEnvelope,
  Payload as EventPayload,
};
