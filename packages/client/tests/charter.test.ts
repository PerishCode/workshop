import { afterEach, expect, it, vi } from "vitest";
import { WorkshopClient, applyEvent, empty, type Charter, type Payload } from "@/index";

afterEach(() => vi.unstubAllGlobals());
const base = "https://workshop.perish";
const client = new WorkshopClient(base + "/");
const at = "2026-12-17T08:00:00Z";
const charter: Charter = { body: "Be kind", rev: 2, updated_at: at };

it("serializes charter and prompt routes", async () => {
  const prompt = {
    group_id: "a/b",
    group_title: "Alpha",
    scope: "api",
    bylaws: "rules",
    bylaws_rev: 3,
    charter,
    prompts: { leader: "L", worker: "W" },
    agents: [],
    sync: { in_sync: 0, stale: 0, detached: 0 },
  };
  const group = { id: "a/b", title: "Alpha" };
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockResolvedValueOnce(Response.json({ charter }))
      .mockResolvedValueOnce(Response.json({ charter }))
      .mockResolvedValueOnce(Response.json(prompt))
      .mockResolvedValueOnce(Response.json(prompt))
      .mockResolvedValueOnce(Response.json({ group })),
  );
  await expect(client.getCharter()).resolves.toEqual({ charter });
  await expect(client.patchCharter("Be kind")).resolves.toEqual({ charter });
  await expect(client.getGroupPrompt("a/b")).resolves.toEqual(prompt);
  await expect(client.getGroupPrompt("a/b", "leader")).resolves.toEqual(prompt);
  await client.patchGroup("a/b", { scope: "api", bylaws: "rules" });
  const calls = vi.mocked(fetch).mock.calls;
  expect(calls.map(([url]) => url)).toEqual([
    base + "/api/v1/charter",
    base + "/api/v1/charter",
    base + "/api/v1/groups/a%2Fb/prompt",
    base + "/api/v1/groups/a%2Fb/prompt?role=leader",
    base + "/api/v1/groups/a%2Fb",
  ]);
  expect(calls[1][1]?.method).toBe("PATCH");
  expect(JSON.parse(String(calls[1][1]?.body))).toEqual({ body: "Be kind" });
  expect(JSON.parse(String(calls[4][1]?.body))).toEqual({ scope: "api", bylaws: "rules" });
});

it("applies charter_changed events", () => {
  const payload: Payload = { type: "charter_changed", data: charter };
  const data = empty();
  const next = applyEvent(data, { seq: data.seq + 1, group_id: null, at, payload });
  expect(next.charter).toEqual(charter);
  expect(data.charter).toBeUndefined();
});

it("serializes paginated retired agent query and handles legacy shapes", async () => {
  const page = {
    agents: [
      {
        id: "w-ret-1",
        group_id: "g1",
        template_id: null,
        name: "worker-alpha",
        tags: [],
        harness: "codex",
        tier: "standard",
        model: "gpt",
        effort: "medium",
        context: null,
        cwd: null,
        repo_root: null,
        base_branch: null,
        worktree_path: null,
        branch: null,
        active_lease: null,
        turn_state: "cancelled",
        retired_at: at,
        created_at: at,
      },
    ],
    retired_count: 14,
    has_more: true,
    next_cursor: "cur-2",
    prev_cursor: null,
  };
  const legacy = { agents: page.agents };
  const detail = {
    group: {
      id: "g1",
      title: "Alpha",
      goal: null,
      leader_agent_id: "lead-1",
      status: "active",
      retired_agent_count: 14,
      created_at: at,
      updated_at: at,
    },
    agents: [],
    leases: [],
    materials: [],
    tasks: [],
    posts: [],
    cursors: [],
    turns: [],
    retired_agent_count: 14,
  };
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockResolvedValueOnce(Response.json(page))
      .mockResolvedValueOnce(Response.json(legacy))
      .mockResolvedValueOnce(Response.json(detail)),
  );
  await expect(
    client.queryAgents("g1", { status: "retired", q: "alpha", limit: 20, before: "cur-1" }),
  ).resolves.toEqual(page);
  await expect(client.queryAgents("g1", { status: "retired" })).resolves.toEqual(legacy);
  const loaded = await client.getGroup("g1");
  expect(loaded.retired_agent_count).toBe(14);
  expect(loaded.group.retired_agent_count).toBe(14);
  expect(empty().retiredcounts).toEqual({});
  const urls = vi.mocked(fetch).mock.calls.map(([url]) => String(url));
  expect(urls[0]).toBe(base + "/api/v1/groups/g1/agents?status=retired&q=alpha&limit=20&before=cur-1");
  expect(urls[1]).toBe(base + "/api/v1/groups/g1/agents?status=retired");
  expect(urls[2]).toBe(base + "/api/v1/groups/g1");
});
