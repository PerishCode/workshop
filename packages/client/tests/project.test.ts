import { afterEach, expect, it, vi } from "vitest";
import {
  applyEvent,
  applyproject,
  empty,
  WorkshopClient,
  type Checkout,
  type Item,
  type Payload,
  type Project,
  type Timestamp,
} from "@/index";

afterEach(() => {
  vi.unstubAllGlobals();
});

const base = "https://workshop.perish";
const client = new WorkshopClient(base + "/");
const group = "g/1";
const folder = "groups/g%2F1";
const at: Timestamp = "2026-12-18T08:00:00Z";

it("serializes project, item, checkout and agent inheritance routes", async () => {
  const fetcher = vi.fn(async () => Response.json({ ok: true }));
  vi.stubGlobal("fetch", fetcher);
  async function check(call: Promise<unknown>, route: string, body?: unknown, method = body ? "POST" : "GET") {
    await call;
    expect(fetcher).toHaveBeenLastCalledWith(
      base + "/api/v1/" + route,
      expect.objectContaining({ method, credentials: "include", body: JSON.stringify(body) }),
    );
  }
  await check(client.getProject(group), folder + "/project");
  const patch = {
    title: "Multi-repo",
    summary: "Two repos",
    repos: [{ alias: "api", repo_root: "/repo/api", default_branch: "main" }],
  };
  await check(client.updateProject(group, patch), folder + "/project", patch, "PATCH");
  const create = { title: "Ship feature", lane: "ready" as const, priority: "p0" as const, repo_root: "/repo/api" };
  await check(client.createItem(group, create), folder + "/items", create);
  await check(
    client.updateItem(group, "i/1", { lane: "in_progress" }),
    folder + "/items/i%2F1",
    { lane: "in_progress" },
    "PATCH",
  );
  await check(client.deleteItem(group, "i/1"), folder + "/items/i%2F1", undefined, "DELETE");
  const verify = { command: "pnpm test", passed: true, head_sha: "abc1234", actor: "Lin" };
  await check(client.verifyItem(group, "i/1", verify), folder + "/items/i%2F1/verify", verify);
  const integrate = { target_branch: "main", merge_sha: "def5678" };
  await check(client.integrateItem(group, "i/1", integrate), folder + "/items/i%2F1/integrate", integrate);
  const open = { item_id: "i1", repo_root: "/repo/api", base_branch: "main", target: "feat/p1" };
  await check(client.openCheckout(group, open), folder + "/checkouts", open);
  await check(client.finishCheckout(group, "c/1", { dry_run: true }), folder + "/checkouts/c%2F1/finish", {
    dry_run: true,
  });
  await check(client.spawnAgent(group, { name: "Worker", item_id: "i1", checkout_id: "c1" }), folder + "/agents", {
    name: "Worker",
    item_id: "i1",
    checkout_id: "c1",
  });
});

it("reduces project_changed, item_changed, item_deleted, checkout_changed and applyproject", () => {
  const project: Project = {
    id: "p1",
    group_id: "g1",
    title: "Release",
    summary: "Track multi-repo work",
    repos: [{ alias: "web", repo_root: "/repo/web", default_branch: "main" }],
    created_at: at,
    updated_at: at,
  };
  const item: Item = {
    id: "i1",
    project_id: "p1",
    group_id: "g1",
    key: "P-1",
    title: "Build board",
    summary: "",
    lane: "ready",
    priority: "p0",
    wave: "W3",
    external_ref: "#4",
    repo_root: "/repo/web",
    base_branch: "main",
    checkout_id: null,
    assignee_agent_id: null,
    task_ids: [],
    verifications: [],
    integration: null,
    created_at: at,
    updated_at: at,
  };
  const checkout: Checkout = {
    id: "c1",
    group_id: "g1",
    item_id: "i1",
    repo_root: "/repo/web",
    base_branch: "main",
    item: "P-1",
    target: "feat/board",
    branch: "feat/board",
    worktree_path: "/worktrees/board",
    base_sha: "1111",
    head_sha: "2222",
    owner_agent_id: null,
    state: "active",
    finish_outcome: null,
    created_at: at,
    updated_at: at,
  };
  let data = empty();
  function send(payload: Payload) {
    data = applyEvent(data, { seq: data.seq + 1, group_id: "g1", at, payload });
  }
  send({ type: "project_changed", data: project });
  expect(data.projects).toEqual([project]);
  send({ type: "item_changed", data: item });
  expect(data.items).toEqual([item]);
  send({ type: "checkout_changed", data: checkout });
  expect(data.checkouts).toEqual([checkout]);
  send({ type: "item_changed", data: { ...item, lane: "in_review", checkout_id: "c1" } });
  expect(data.items[0].lane).toBe("in_review");
  send({ type: "item_deleted", data: { group_id: "g1", item_id: "i1" } });
  expect(data.items).toEqual([]);

  const other: Item = { ...item, id: "i2", project_id: "p2", group_id: "g2", key: "P-1" };
  const seeded = applyproject({ ...data, items: [other] }, { project, items: [item], checkouts: [checkout] });
  expect(seeded.projects).toEqual([project]);
  expect(seeded.items.map((row) => row.id)).toEqual(["i2", "i1"]);
  expect(seeded.checkouts).toEqual([checkout]);
});
