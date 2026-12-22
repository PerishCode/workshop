import {
  applyproject,
  type Checkout,
  type Createitem,
  type Finish,
  type Finishcheckout,
  type Group,
  type Integrateitem,
  type Item,
  type Itemlane,
  type Itempriority,
  type Opencheckout,
  type Patchitem,
  type Project,
  type Projectpatch,
  type Projectrepo,
  type Verifyitem,
} from "@workshop/client";
import type { Store } from "./store";

const at = "2026-12-17T10:30:00Z";
const fetched = new WeakMap<Store, Set<string>>();
const inflight = new WeakMap<Store, Map<string, Promise<boolean>>>();

export const lanes: Itemlane[] = ["backlog", "ready", "in_progress", "in_review", "done"];

export const priorities: Itempriority[] = ["p0", "p1", "p2"];

export const labels: Record<Itemlane, string> = {
  backlog: "Backlog",
  ready: "Ready",
  in_progress: "In Progress",
  in_review: "In Review",
  done: "Done",
};

export function demoprojects(): Project[] {
  return [
    {
      id: "proj-release",
      group_id: "release",
      title: "Release readiness",
      summary: "Coordinate cache isolation and documentation across repositories.",
      repos: [
        { alias: "atlas", repo_root: "/projects/atlas", default_branch: "main" },
        { alias: "docs", repo_root: "/projects/docs", default_branch: "main" },
      ],
      created_at: at,
      updated_at: at,
    },
    {
      id: "proj-audit",
      group_id: "audit",
      title: "Dependency audit",
      summary: "Audit third-party licenses",
      repos: [],
      created_at: at,
      updated_at: at,
    },
  ];
}

const itemone: Item = {
  id: "item-1",
  project_id: "proj-release",
  group_id: "release",
  key: "P-1",
  title: "Verify cold cache isolation",
  summary: "Include target platform in cache key and verify cold runs.",
  lane: "in_review",
  priority: "p0",
  wave: "W3",
  external_ref: "ISSUE-42",
  repo_root: "/projects/atlas",
  base_branch: "main",
  checkout_id: "chk-1",
  assignee_agent_id: "lin",
  task_ids: ["verify"],
  verifications: [
    {
      command: "pnpm test:cold",
      passed: true,
      head_sha: "abc1234",
      material_id: "brief2",
      actor: "Lin",
      at,
    },
  ],
  integration: null,
  created_at: at,
  updated_at: at,
};

const itemtwo: Item = {
  id: "item-2",
  project_id: "proj-release",
  group_id: "release",
  key: "P-2",
  title: "Document cache key format",
  summary: "Update platform cache matrix in operator docs.",
  lane: "ready",
  priority: "p1",
  wave: "W3",
  external_ref: "DOCS-19",
  repo_root: "/projects/docs",
  base_branch: "main",
  checkout_id: null,
  assignee_agent_id: "ada",
  task_ids: [],
  verifications: [],
  integration: null,
  created_at: at,
  updated_at: at,
};

const itemthree: Item = {
  id: "item-3",
  project_id: "proj-release",
  group_id: "release",
  key: "P-3",
  title: "Tag v0.2.0 release",
  summary: "Finalize changelog and confirm merge onto main.",
  lane: "done",
  priority: "p1",
  wave: "W2",
  external_ref: null,
  repo_root: "/projects/atlas",
  base_branch: "main",
  checkout_id: "chk-2",
  assignee_agent_id: "ada",
  task_ids: [],
  verifications: [
    {
      command: "cargo test",
      passed: true,
      head_sha: "def5678",
      material_id: null,
      actor: "Ada",
      at,
    },
  ],
  integration: {
    target_branch: "main",
    merge_sha: "99aa11bb",
    confirmed_by: "Operator",
    at,
  },
  created_at: at,
  updated_at: at,
};

export function demoitems(): Item[] {
  return [itemone, itemtwo, itemthree];
}

export function democheckouts(): Checkout[] {
  return [
    {
      id: "chk-1",
      group_id: "release",
      item_id: "item-1",
      repo_root: "/projects/atlas",
      base_branch: "main",
      item: "P-1",
      target: "release/cache",
      branch: "release/cache",
      worktree_path: "/worktrees/cache",
      base_sha: "1111aaaa",
      head_sha: "abc1234",
      owner_agent_id: "lin",
      state: "verified",
      finish_outcome: null,
      created_at: at,
      updated_at: at,
    },
    {
      id: "chk-2",
      group_id: "release",
      item_id: "item-3",
      repo_root: "/projects/atlas",
      base_branch: "main",
      item: "P-3",
      target: "release/tag",
      branch: "release/tag",
      worktree_path: "/worktrees/tag",
      base_sha: "0000bbbb",
      head_sha: "def5678",
      owner_agent_id: "ada",
      state: "integrated",
      finish_outcome: "Removed",
      created_at: at,
      updated_at: at,
    },
  ];
}

export function blankproject(group: Group, reporoot?: string, branch?: string): Project {
  const name = reporoot ? (reporoot.split(/[\\/]/).filter(Boolean).at(-1) ?? "repo") : "";
  return {
    id: "proj-" + group.id,
    group_id: group.id,
    title: group.title,
    summary: group.goal ?? "",
    repos: reporoot ? [{ alias: name, repo_root: reporoot, default_branch: branch || "main" }] : [],
    created_at: group.created_at,
    updated_at: group.updated_at,
  };
}

function nextkey(items: Item[], groupid: string) {
  let max = 0;
  for (const row of items) {
    if (row.group_id !== groupid) continue;
    const hit = /^P-(\d+)$/.exec(row.key);
    if (hit) max = Math.max(max, Number.parseInt(hit[1], 10));
  }
  return "P-" + (max + 1);
}

export function loadproject(store: Store, group: string, force = false): Promise<boolean> {
  if (!store.api) return Promise.resolve(true);
  let seen = fetched.get(store);
  if (!seen) fetched.set(store, (seen = new Set()));
  if (!force && seen.has(group)) return Promise.resolve(true);
  let pending = inflight.get(store);
  if (!pending) inflight.set(store, (pending = new Map()));
  const existing = pending.get(group);
  if (existing) return existing;
  const api = store.api;
  const task = api
    .getProject(group)
    .then((bundle) => {
      seen.add(group);
      store.update((snap) => applyproject(snap, bundle));
      return true;
    })
    .catch((error) => {
      store.notify(error instanceof Error ? error.message : String(error), true);
      return false;
    })
    .finally(() => {
      pending.delete(group);
    });
  pending.set(group, task);
  return task;
}

export function saveproject(store: Store, project: Project, patch: Projectpatch) {
  return store.run(
    "Project updated",
    async (api) => (await api.updateProject(project.group_id, patch)).project,
    (): Project => ({
      ...project,
      title: patch.title ?? project.title,
      summary: patch.summary ?? project.summary,
      repos: patch.repos ?? project.repos,
      updated_at: new Date().toISOString(),
    }),
    (data) => store.change({ type: "project_changed", data }),
  );
}

export function addrepo(store: Store, project: Project, repo: Projectrepo) {
  const clean: Projectrepo = {
    alias: repo.alias.trim(),
    repo_root: repo.repo_root.trim(),
    default_branch: repo.default_branch.trim() || "main",
  };
  const rest = project.repos.filter((row) => row.repo_root !== clean.repo_root && row.alias !== clean.alias);
  return saveproject(store, project, { repos: [...rest, clean] });
}

export function removerepo(store: Store, project: Project, root: string) {
  return saveproject(store, project, { repos: project.repos.filter((row) => row.repo_root !== root) });
}

export function createitem(store: Store, project: Project, body: Createitem) {
  const now = new Date().toISOString();
  return store.run(
    "Item created",
    async (api) => (await api.createItem(project.group_id, body)).item,
    (): Item => ({
      id: store.id(),
      project_id: project.id,
      group_id: project.group_id,
      key: nextkey(store.data.items, project.group_id),
      title: body.title.trim(),
      summary: body.summary?.trim() ?? "",
      lane: body.lane ?? "backlog",
      priority: body.priority ?? "p1",
      wave: body.wave?.trim() || null,
      external_ref: body.external_ref?.trim() || null,
      repo_root: body.repo_root?.trim() || null,
      base_branch: body.base_branch?.trim() || null,
      checkout_id: null,
      assignee_agent_id: body.assignee_agent_id || null,
      task_ids: [],
      verifications: [],
      integration: null,
      created_at: now,
      updated_at: now,
    }),
    (data) => store.change({ type: "item_changed", data }),
  );
}

export function updateitem(store: Store, item: Item, body: Patchitem, label = "Item updated") {
  return store.run(
    label,
    async (api) => (await api.updateItem(item.group_id, item.id, body)).item,
    (): Item => ({
      ...item,
      ...body,
      updated_at: new Date().toISOString(),
    }),
    (data) => store.change({ type: "item_changed", data }),
  );
}

export function removeitem(store: Store, item: Item) {
  return store.run(
    "Item deleted",
    async (api) => {
      await api.deleteItem(item.group_id, item.id);
      return item.id;
    },
    () => item.id,
    (id) => store.change({ type: "item_deleted", data: { group_id: item.group_id, item_id: id } }),
  );
}

export function verifyitem(store: Store, item: Item, body: Verifyitem) {
  const now = new Date().toISOString();
  const entry = {
    command: body.command.trim(),
    passed: body.passed,
    head_sha: body.head_sha?.trim() || null,
    material_id: body.material_id || null,
    actor: body.actor?.trim() || "Operator",
    at: now,
  };
  return store.run(
    body.passed ? "Verification recorded" : "Verification failed",
    async (api) => (await api.verifyItem(item.group_id, item.id, body)).item,
    (): Item => ({ ...item, verifications: [...item.verifications, entry], updated_at: now }),
    (data) => store.change({ type: "item_changed", data }),
  );
}

export function integrateitem(store: Store, item: Item, body: Integrateitem) {
  const now = new Date().toISOString();
  const linked = item.checkout_id ? store.data.checkouts.find((row) => row.id === item.checkout_id) : undefined;
  const integration = {
    target_branch: body.target_branch.trim(),
    merge_sha: body.merge_sha.trim(),
    confirmed_by: "Operator",
    at: now,
  };
  return store.run(
    "Integration confirmed",
    async (api) => await api.integrateItem(item.group_id, item.id, body),
    () => ({
      item: { ...item, lane: "done" as const, integration, updated_at: now },
      checkout: linked ? { ...linked, state: "integrated" as const, updated_at: now } : null,
    }),
    (result) => {
      store.change({ type: "item_changed", data: result.item });
      if (result.checkout) store.change({ type: "checkout_changed", data: result.checkout });
    },
  );
}

export function opencheckout(store: Store, item: Item, body: Opencheckout) {
  const now = new Date().toISOString();
  const id = store.id();
  const target = body.target?.trim() || item.key.toLowerCase();
  return store.run(
    "Checkout opened",
    async (api) => await api.openCheckout(item.group_id, { ...body, item_id: item.id }),
    () => ({
      checkout: {
        id,
        group_id: item.group_id,
        item_id: item.id,
        repo_root: body.repo_root?.trim() || item.repo_root || "/repo",
        base_branch: body.base_branch?.trim() || item.base_branch || "main",
        item: item.key,
        target,
        branch: target,
        worktree_path: "/worktrees/" + target,
        base_sha: "demo-base",
        head_sha: "demo-head",
        owner_agent_id: body.owner_agent_id || item.assignee_agent_id || null,
        state: "active" as const,
        finish_outcome: null,
        created_at: now,
        updated_at: now,
      },
      item: { ...item, checkout_id: id, updated_at: now },
    }),
    (result) => {
      store.change({ type: "checkout_changed", data: result.checkout });
      if (result.item) store.change({ type: "item_changed", data: result.item });
    },
  );
}

export async function finishcheckout(
  store: Store,
  checkout: Checkout,
  body: Finishcheckout,
  done?: (report: Finish) => void,
) {
  const now = new Date().toISOString();
  const outcome = body.dry_run ? "Ready" : body.retain ? "Retained" : "Removed";
  const nextstate = (body.retain ? "retained" : "retired") as Checkout["state"];
  const updated = body.dry_run ? checkout : { ...checkout, state: nextstate, finish_outcome: outcome, updated_at: now };
  const report = {
    outcome,
    head_sha: checkout.head_sha ?? "demo-head",
    reference: checkout.worktree_path,
    reason: null,
  } as Finish;
  return store.run(
    body.dry_run ? "Checkout dry run complete" : "Checkout finished",
    async (api) => await api.finishCheckout(checkout.group_id, checkout.id, body),
    () => ({ checkout: updated, report }),
    (result) => {
      store.change({ type: "checkout_changed", data: result.checkout });
      done?.(result.report);
    },
  );
}
