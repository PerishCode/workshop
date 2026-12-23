import type {
  Agent,
  Cursor,
  Effort,
  Group,
  Groupstatus,
  Harness,
  Lease,
  Material,
  Post,
  Task,
  Tier,
  Turn,
  Timestamp,
  Turnstate,
} from "./types";

export interface Detail {
  group: Group;
  "children"?: Group[];
  agents: Agent[];
  leases: Lease[];
  materials: Material[];
  tasks: Task[];
  posts: Post[];
  cursors: Cursor[];
  turns: Turn[];
  "turns_has_older"?: boolean;
  "turns_oldest_cursor"?: number | null;
  "turns_newest_cursor"?: number | null;
  "posts_has_older"?: boolean;
  "posts_oldest_cursor"?: number | null;
  "posts_newest_cursor"?: number | null;
  "retired_agent_count"?: number;
}

export interface Agentquery {
  status?: "active" | "retired" | "all";
  q?: string;
  limit?: number;
  before?: string;
  signal?: AbortSignal;
}

export interface Agentpage {
  agents: Agent[];
  "retired_count"?: number;
  total?: number;
  "has_more"?: boolean;
  "next_cursor"?: string | null;
  "prev_cursor"?: string | null;
}

export interface Groupquery {
  label?: string;
  "turns_limit"?: number;
  "posts_limit"?: number;
  "turnsLimit"?: number;
  "postsLimit"?: number;
}

export interface Turnquery {
  "agent_id"?: string;
  "agentId"?: string;
  before?: number;
  after?: number;
  limit?: number;
  signal?: AbortSignal;
}

export interface Postquery {
  before?: number;
  after?: number;
  limit?: number;
  signal?: AbortSignal;
}

export interface Blueprint {
  name: string;
  harness: Harness;
  tier?: Tier;
  model: string;
  effort?: Effort;
  description?: string;
  context?: string;
  "provider_id"?: string | null;
  "clear_provider"?: boolean;
}

export interface Creategroup {
  title: string;
  goal?: string;
  "leader_name"?: string;
  "template_id"?: string;
  template?: string;
  tags?: string[];
  labels?: string[];
  harness?: Harness;
  tier?: Tier;
  model?: string;
  effort?: Effort;
  context?: string;
  cwd?: string;
  "repo_root"?: string;
  "base_branch"?: string;
  "worktree_item"?: string;
  "worktree_target"?: string;
  "item_id"?: string;
  "checkout_id"?: string;
  "provider_id"?: string;
  provider?: string;
  "parent_group_id"?: string;
  prompt?: string;
}

export type Groupreportkind = "progress" | "done" | "blocked" | "decide";

export interface Groupreportinput {
  kind: Groupreportkind;
  summary: string;
  detail?: string;
  wake?: boolean;
  "material_ids"?: string[];
}

export interface Spawn {
  name: string;
  "template_id"?: string;
  template?: string;
  tags?: string[];
  labels?: string[];
  harness?: Harness;
  tier?: Tier;
  model?: string;
  effort?: Effort;
  context?: string;
  cwd?: string;
  "repo_root"?: string;
  "base_branch"?: string;
  "worktree_item"?: string;
  "worktree_target"?: string;
  "item_id"?: string;
  "checkout_id"?: string;
  "provider_id"?: string;
  provider?: string;
}

export interface Rebind {
  "template_id"?: string;
  template?: string;
  harness?: Harness;
  tier?: Tier;
  model?: string;
  effort?: Effort;
  context?: string;
  cwd?: string;
  "provider_id"?: string | null;
  provider?: string;
}

export interface Author {
  "author_agent_id"?: string;
}

export interface Message extends Author {
  "author_label": string;
  body: string;
  mentions?: string[];
  "material_ids"?: string[];
  wake?: boolean;
}

export interface Assignment extends Pick<Task, "kind" | "assignee_agent_id" | "title"> {
  summary: string;
  "issuer_agent_id"?: string;
  "repair_budget"?: number;
  "material_ids"?: string[];
}

export type Action = "submit" | "verify" | "reject" | "repair" | "settle" | "cancel";

export interface Transition {
  action: Action;
  verdict?: string;
  "material_ids"?: string[];
}

export interface Secretaryconfig {
  "group_id": string | null;
  "alert_on_decide": boolean;
}

export type Dispatchtrigger = "immediate" | "when_idle" | "scheduled";
export type Dispatchstatus = "queued" | "delivered" | "cancelled";

export interface Dispatch {
  id: string;
  "target_group_id": string;
  summary: string;
  body: string;
  trigger: Dispatchtrigger;
  "deliver_after": string | null;
  "auto_deliver": boolean;
  "wake_target": boolean;
  status: Dispatchstatus;
  note: string | null;
  "delivered_post_id": string | null;
  "source_ingress_id"?: string | null;
  "created_at": string;
  "updated_at": string;
  "delivered_at": string | null;
}

export interface Dispatchinput {
  "target_group_id": string;
  summary: string;
  body: string;
  trigger?: Dispatchtrigger;
  "deliver_after"?: string;
  "auto_deliver"?: boolean;
  "wake_target"?: boolean;
  "source_ingress_id"?: string;
  note?: string;
}

export interface Dispatchpatch {
  action?: "deliver" | "cancel";
  summary?: string;
  body?: string;
  trigger?: Dispatchtrigger;
  "deliver_after"?: string | null;
  "auto_deliver"?: boolean;
  "wake_target"?: boolean;
  note?: string | null;
}

export type Wakestatus = "pending" | "fired" | "cancelled";

export interface Wakealarm {
  id: string;
  "group_id": string;
  "agent_id"?: string | null;
  "wake_at": string;
  note: string;
  status: Wakestatus;
  "created_at": string;
  "fired_at": string | null;
}

export interface Radarseat {
  id: string;
  name: string;
  harness: Harness;
  model: string;
  "turn_state": Turnstate;
}

export interface Radargroup {
  id: string;
  title: string;
  goal: string | null;
  scope?: string | null;
  "bylaws_rev"?: number;
  status: Groupstatus;
  labels?: string[];
  "leader_agent_id": string | null;
  "leader_turn_state": Turnstate | null;
  busy: boolean;
  "has_open_work": boolean;
  "last_activity_at": string;
  "last_human_at": string | null;
  "active_agents": number;
  "active_children": number;
  "queued_dispatches": number;
  "pending_decisions": number;
  "operator_mentions": number;
  "error_agents": number;
  "in_sync_leases"?: number;
  "stale_leases"?: number;
  "active_seats"?: Radarseat[];
}

export interface Radardecision {
  kind: "decide_task" | "operator_mention" | "agent_alert";
  "group_id": string;
  "group_title": string;
  "ref_id": string;
  summary: string;
  "created_at": string;
}

export interface Groupinspection {
  id: string;
  "group_id": string;
  trigger: string;
  status: string;
  "inspector_agent_id"?: string | null;
  "material_id"?: string | null;
  summary?: string | null;
  "started_at": Timestamp;
  "ended_at"?: Timestamp | null;
}

export interface Inspectquery {
  "group_id"?: string;
  limit?: number;
}

export interface Inspectinput {
  "group_id": string;
  force?: boolean;
}

export interface Secretaryradar {
  "secretary_group_id": string | null;
  groups: Radargroup[];
  decisions: Radardecision[];
  dispatches: Dispatch[];
  alarms: Wakealarm[];
  "recent_inspections"?: Groupinspection[];
}

export interface Charter {
  body: string;
  rev: number;
  "updated_at": Timestamp;
}

export interface Agentsync {
  "agent_id": string;
  name: string;
  role: "leader" | "worker";
  "lease_id": string | null;
  "charter_rev": number | null;
  "bylaws_rev": number | null;
  "in_sync": boolean;
  status: "in_sync" | "stale" | "detached";
}

export interface Syncsummary {
  "in_sync": number;
  stale: number;
  detached: number;
}

export interface Groupprompt {
  "group_id": string;
  "group_title": string;
  scope: string | null;
  bylaws: string | null;
  "bylaws_rev": number;
  charter: Charter;
  prompts: {
    leader: string;
    worker: string;
  };
  agents: Agentsync[];
  sync: Syncsummary;
}

export interface Grouppatch {
  title?: string;
  goal?: string;
  bylaws?: string;
  scope?: string;
  status?: Groupstatus;
  labels?: string[];
  "add_labels"?: string[];
  "remove_labels"?: string[];
  "parent_group_id"?: string | null;
}

export type Feedbackscope =
  "group" | "session" | "message" | "board_post" | "task" | "interaction" | "material" | "element";

export interface Feedbackanchor {
  scope: Feedbackscope;
  "group_id"?: string | null;
  "group_title": string;
  "session_id"?: string | null;
  "agent_name"?: string | null;
  "message_id"?: string | null;
  seq?: number | null;
  "task_id"?: string | null;
  "interaction_id"?: string | null;
  "material_id"?: string | null;
  excerpt?: string | null;
  route: string;
  selector?: string | null;
  component?: string | null;
  html?: string | null;
  bounds?: string | null;
  styles?: string | null;
}

export interface Feedbackinput {
  anchor: Feedbackanchor;
  comment: string;
  "target_agent_id"?: string;
  "target_agent"?: string;
}

export interface Feedbackresult {
  task: Task;
  "agent_id": string;
  "agent_name": string;
  "secretary_group_id": string;
}
