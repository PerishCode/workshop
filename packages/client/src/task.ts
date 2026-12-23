import type { Timestamp, Turnorigin } from "./types";

export type Taskphase = "queued" | "working" | "verifying" | "blocked" | "review" | "done";

export type Stepstatus = "pending" | "doing" | "done" | "blocked";

export interface Taskstep {
  id: string;
  label: string;
  status: Stepstatus;
}

export interface Turnsteer {
  id: string;
  origin: Turnorigin;
  "source_label"?: string | null;
  "source_ref"?: string | null;
  text: string;
  "sent_at": string;
  "tool_index": number;
  "output_offset"?: number | null;
}

export interface Stepinput {
  id?: string;
  label: string;
  status?: Stepstatus;
}

export interface Stepupdate {
  id: string;
  status: Stepstatus;
  label?: string;
}

export interface Taskprogress {
  phase?: Taskphase;
  progress?: number;
  "status_note"?: string | null;
  steps?: Array<string | Stepinput>;
  "step_updates"?: Stepupdate[];
}

export type Taskkind = "implement" | "verify" | "repair" | "decide" | "investigate";

export type Taskstatus = "open" | "submitted" | "verified" | "rejected" | "repairing" | "settled" | "cancelled";

export interface Task {
  id: string;
  "group_id": string;
  kind: Taskkind;
  "assignee_agent_id": string;
  "issuer_agent_id": string | null;
  status: Taskstatus;
  "repair_budget": number;
  "repair_count": number;
  title: string;
  summary: string | null;
  "material_ids": string[];
  verdict: string | null;
  "item_id"?: string | null;
  "parent_task_id"?: string | null;
  phase?: Taskphase;
  progress?: number | null;
  "status_note"?: string | null;
  steps?: Taskstep[];
  "started_at"?: Timestamp | null;
  "submitted_at"?: Timestamp | null;
  "settled_at"?: Timestamp | null;
  "created_at": Timestamp;
  "updated_at": Timestamp;
}

export type Interactiontarget = "leader" | "secretary" | "hanyuanxi#human" | "hanyuanxi" | "human" | "operator";

export type Interactionroute = "escalate" | "direct";

export type Interactionpriority = "normal" | "high" | "critical";

export type Timeoutpolicy = "adopt_default" | "escalate" | "hold" | "expire";

export type Interactionstatus =
  "pending" | "resolved" | "adopted_default" | "escalated" | "held" | "expired" | "cancelled" | "deferred_to_session";

export interface Materialsummary {
  id: string;
  name?: string;
  title?: string;
  kind?: string;
  bytes?: number;
  "group_id"?: string;
  preview?: string;
}

export interface Jumptarget {
  "group_id": string;
  "agent_id": string;
}

export interface Deferresult {
  interaction: Interaction;
  "jump_target": Jumptarget;
}

export type Interactchoice = {
  const: string | number | boolean;
  title: string;
  description?: string;
};

export type Interactwhen = {
  path: string;
  eq?: unknown;
  ne?: unknown;
  in?: unknown[];
};

export type Interactprop = {
  type: "boolean" | "string" | "number" | "integer" | "object";
  title?: string;
  description?: string;
  default?: unknown;
  enum?: (string | number | boolean)[];
  "oneOf"?: Interactchoice[];
  "maxLength"?: number;
  minimum?: number;
  maximum?: number;
  "multipleOf"?: number;
  "writeOnly"?: boolean;
  format?: "secret" | string;
  properties?: Record<string, Interactprop>;
  required?: string[];
  "x-when"?: Interactwhen;
};

export type Interactschema = {
  type: "object";
  properties: Record<string, Interactprop>;
  required?: string[];
  default?: Record<string, unknown>;
  title?: string;
  description?: string;
};

export interface Interaction {
  id: string;
  "source_group_id": string;
  "source_agent_id"?: string | null;
  "task_id"?: string | null;
  target: Interactiontarget;
  "holder_group_id"?: string | null;
  route: Interactionroute;
  priority: Interactionpriority;
  title: string;
  facts: string[];
  discuss?: boolean;
  "material_id"?: string | null;
  "material_summary"?: Materialsummary | null;
  schema: Interactschema;
  "ttl_secs": number;
  "expires_at": string;
  "on_timeout": Timeoutpolicy;
  action?: Record<string, unknown> | null;
  status: Interactionstatus;
  "redacted_payload"?: Record<string, unknown> | null;
  "secret_digests"?: Record<string, string>;
  "secret_burned"?: boolean;
  note?: string | null;
  "resolved_by"?: string | null;
  "created_at": string;
  "updated_at": string;
  "resolved_at"?: string | null;
}
