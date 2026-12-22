import type { Timestamp } from "./types";

export interface Projectrepo {
  alias: string;
  "repo_root": string;
  "default_branch": string;
}

export interface Project {
  id: string;
  "group_id": string;
  title: string;
  summary: string;
  repos: Projectrepo[];
  "created_at": Timestamp;
  "updated_at": Timestamp;
}

export type Itemlane = "backlog" | "ready" | "in_progress" | "in_review" | "done";

export type Itempriority = "p0" | "p1" | "p2";

export type Checkoutstate = "active" | "verified" | "integrated" | "retained" | "retired";

export interface Checkout {
  id: string;
  "group_id": string;
  "item_id": string | null;
  "repo_root": string;
  "base_branch": string;
  item: string;
  target: string;
  branch: string;
  "worktree_path": string;
  "base_sha": string | null;
  "head_sha": string | null;
  "owner_agent_id": string | null;
  state: Checkoutstate;
  "finish_outcome": string | null;
  "created_at": Timestamp;
  "updated_at": Timestamp;
}

export interface Verification {
  command: string;
  passed: boolean;
  "head_sha": string | null;
  "material_id": string | null;
  actor: string;
  at: Timestamp;
}

export interface Integration {
  "target_branch": string;
  "merge_sha": string;
  "confirmed_by": string;
  at: Timestamp;
}

export interface Item {
  id: string;
  "project_id": string;
  "group_id": string;
  key: string;
  title: string;
  summary: string;
  lane: Itemlane;
  priority: Itempriority;
  wave: string | null;
  "external_ref": string | null;
  "repo_root": string | null;
  "base_branch": string | null;
  "checkout_id": string | null;
  "assignee_agent_id": string | null;
  "task_ids": string[];
  verifications: Verification[];
  integration: Integration | null;
  "created_at": Timestamp;
  "updated_at": Timestamp;
}

export interface Projectbundle {
  project: Project;
  items: Item[];
  checkouts: Checkout[];
}

export interface Projectpatch {
  title?: string;
  summary?: string;
  repos?: Projectrepo[];
}

export interface Createitem {
  title: string;
  summary?: string;
  lane?: Itemlane;
  priority?: Itempriority;
  wave?: string;
  "external_ref"?: string;
  "repo_root"?: string;
  "base_branch"?: string;
  "assignee_agent_id"?: string;
}

export interface Patchitem {
  title?: string;
  summary?: string;
  lane?: Itemlane;
  priority?: Itempriority;
  wave?: string | null;
  "external_ref"?: string | null;
  "repo_root"?: string | null;
  "base_branch"?: string | null;
  "checkout_id"?: string | null;
  "assignee_agent_id"?: string | null;
  "task_ids"?: string[];
}

export interface Verifyitem {
  command: string;
  passed: boolean;
  "head_sha"?: string;
  "material_id"?: string;
  actor?: string;
}

export interface Integrateitem {
  "target_branch": string;
  "merge_sha": string;
}

export interface Opencheckout {
  "item_id"?: string;
  "repo_root"?: string;
  "base_branch"?: string;
  target?: string;
  "owner_agent_id"?: string;
}

export interface Finishcheckout {
  "dry_run"?: boolean;
  retain?: boolean;
}
