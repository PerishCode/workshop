import { afterEach, expect, it, vi } from "vitest";
import {
  WorkshopClient,
  ApiError,
  EventStream,
  applyEvent,
  empty,
  type Payload,
  type Timestamp,
  type Agent,
  type Daemonstatus,
  type Dashboard,
  type Post,
  type Provider,
  type Spawn,
  type Template,
  type Wireapi,
} from "@/index";
afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});
const base = "https://workshop.perish";
const client = new WorkshopClient(base + "/");
const folder = "groups/a%2Fb";
const path = folder + "/agents/x%20y";
const id = "a/b";
const key = "x y";
const group = { title: "Test", goal: "Ship release" };
const blueprint = {
  name: "coder",
  harness: "codex",
  model: "gpt",
  tier: "heavy",
  effort: "high",
  description: "Coder preset",
  context: "Ship cleanly.",
} as const;
const spawn = {
  name: "One",
  harness: "codex" as const,
  tags: ["backend"],
  model: "gpt",
  tier: "heavy" as const,
  effort: "high" as const,
  repo_root: "/repo",
  worktree_item: "item",
  worktree_target: "dev",
} satisfies Spawn;
const message = {
  author_label: "Operator",
  body: "Review",
  mentions: ["One"],
  material_ids: ["m"],
  wake: true,
};
const material = { name: "Notes", kind: "note", content: "Example" } as const;
const assignment = {
  kind: "verify",
  assignee_agent_id: key,
  title: "Verify",
  summary: "Tests",
  repair_budget: 1,
} as const;
it("serializes every route with credentials and escaped identifiers", async () => {
  const fetcher = vi.fn(async () => Response.json({ value: 1 }));
  vi.stubGlobal("fetch", fetcher);
  async function check(call: Promise<unknown>, route: string, body?: unknown, method = body ? "POST" : "GET") {
    expect(await call).toEqual({ value: 1 });
    expect(fetcher).toHaveBeenLastCalledWith(
      base + (route.startsWith("/") ? route : "/api/v1/" + route),
      expect.objectContaining({ method, credentials: "include", body: JSON.stringify(body) }),
    );
  }
  await check(client.health(), "health");
  await check(client.getDaemon(), "daemon");
  await check(client.upgradeDaemon(), "daemon/upgrade", {});
  await check(client.upgradeDaemon({ force: true, timeout_secs: 15 }), "daemon/upgrade", {
    force: true,
    timeout_secs: 15,
  });
  await check(client.upgradeDaemon({ when_idle: true }), "daemon/upgrade", { when_idle: true });
  await check(client.cancelUpgrade(), "daemon/upgrade", undefined, "DELETE");
  await check(client.listHarnesses(), "harnesses");
  await check(client.getDashboard(), "dashboard");
  await check(client.getDashboard(id), "dashboard?group_id=a%2Fb");
  await check(client.listTemplates(), "templates");
  await check(client.createTemplate(blueprint), "templates", blueprint);
  await check(client.patchTemplate(id, { model: "o3" }), "templates/a%2Fb", { model: "o3" }, "PATCH");
  await check(client.deleteTemplate(id), "templates/a%2Fb", undefined, "DELETE");
  const providerinput = {
    name: "Moonshot",
    base_url: "https://api.moonshot.ai/v1",
    wire_api: "chat",
    api_key: "sk-test",
  } as const;
  await check(client.listProviders(), "providers");
  await check(client.createProvider(providerinput), "providers", providerinput);
  await check(client.patchProvider(id, { name: "Kimi" }), "providers/a%2Fb", { name: "Kimi" }, "PATCH");
  await check(client.deleteProvider(id), "providers/a%2Fb", undefined, "DELETE");
  await check(client.listGroups(), "groups");
  await check(client.listGroups("active", id), "groups?status=active&parent_id=a%2Fb");
  const nestedgroup = { ...group, parent_group_id: "parent", prompt: "Lead this squad" };
  await check(client.createGroup(nestedgroup), "groups", nestedgroup);
  await check(client.getGroup(id), folder);
  await check(
    client.patchGroup(id, { status: "paused", parent_group_id: "parent" }),
    folder,
    {
      status: "paused",
      parent_group_id: "parent",
    },
    "PATCH",
  );
  await check(client.reportParent(id, { kind: "progress", summary: "Halfway", wake: true }), folder + "/report", {
    kind: "progress",
    summary: "Halfway",
    wake: true,
  });
  await check(client.listAgents(id), folder + "/agents");
  await check(client.listAgents(id, "retired"), folder + "/agents?status=retired");
  await check(client.spawnAgent(id, spawn), folder + "/agents", spawn);
  await check(client.updateAgentTags(id, key, { tags: ["qa"] }), path + "/tags", { tags: ["qa"] }, "PATCH");
  const prompt = { text: "continue", steer: true };
  await check(client.promptAgent(id, key, prompt), path + "/prompt", prompt);
  await check(client.cancelAgent(id, key), path + "/cancel", undefined, "POST");
  await check(client.rebindAgent(id, key), path + "/rebind", {});
  await check(client.stopAgent(id, key), path + "/stop", undefined, "POST");
  await check(client.stopAgent(id, key, { retire: true, reason: "done" }), path + "/stop", {
    retire: true,
    reason: "done",
  });
  await check(client.retireAgent(id, key), path + "/retire", {});
  await check(client.retireAgent(id, key, "batch finished"), path + "/retire", { reason: "batch finished" });
  await check(client.listPosts(id, 42), folder + "/posts?since_seq=42");
  await check(client.createPost(id, message), folder + "/posts", message);
  await check(client.updateCursor(id, key, { last_seq: 4 }), path + "/cursor", { last_seq: 4 });
  await check(client.listMaterials(id), folder + "/materials");
  await check(client.createMaterial(id, material), folder + "/materials", material);
  await check(client.listTasks(id), folder + "/tasks");
  await check(client.createTask(id, assignment), folder + "/tasks", assignment);
  await check(client.transitionTask(id, key, { action: "repair" }), folder + "/tasks/x%20y/transition", {
    action: "repair",
  });
  await check(client.workspaceDoctor({ repo_root: "/" }), "workspace/doctor", { repo_root: "/" });
  const worktree = { worktree_root: "/tree" };
  await check(client.workspaceCheck(worktree), "workspace/check", worktree);
  const finish = { ...worktree, dry_run: true };
  await check(client.workspaceFinish(finish), "workspace/finish", finish);
  await check(client.cleanupScan({ root: "/" }), "workspace/cleanup/scan", { root: "/" });
  const plan = { root: "/", targets: ["a"], retained: ["b"], reason: "cleanup" };
  await check(client.cleanupPlan(plan), "workspace/cleanup/plan", plan);
  await check(client.cleanupApply({ plan_id: id }), "workspace/cleanup/apply", { plan_id: id });
  await check(client.cleanupRetire({ plan_id: id }), "workspace/cleanup/retire", { plan_id: id });
});
it("preserves error bodies, rejects invalid JSON and accepts empty responses", async () => {
  const body = { error: { message: "Denied", code: "auth" } };
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockResolvedValueOnce(Response.json(body, { status: 403 }))
      .mockResolvedValueOnce(new Response("bad", { status: 502 }))
      .mockResolvedValueOnce(new Response("html"))
      .mockResolvedValueOnce(new Response(null, { status: 204 })),
  );
  await expect(client.listGroups()).rejects.toMatchObject({ name: "ApiError", message: "Denied", body, status: 403 });
  await expect(client.health()).rejects.toMatchObject({ status: 502, message: "bad" });
  await expect(client.health()).rejects.toBeInstanceOf(ApiError);
  await expect(client.deleteTemplate("t")).resolves.toBeUndefined();
});
const at: Timestamp = "2026-12-17T08:00:00Z";
const common = { group_id: id, created_at: at };
const template: Template = {
  ...blueprint,
  id: "tpl",
  description: "Coder preset",
  builtin: false,
  created_at: at,
  updated_at: at,
};
const agent: Agent = {
  ...common,
  id: key,
  template_id: "tpl",
  name: spawn.name,
  tags: ["system:worker", "backend"],
  harness: spawn.harness,
  tier: spawn.tier,
  model: spawn.model,
  effort: spawn.effort,
  context: null,
  cwd: null,
  repo_root: "/repo",
  base_branch: "main",
  turn_state: "queued",
  active_lease: null,
  worktree_path: null,
  branch: null,
};
const post: Post = {
  ...common,
  author_label: message.author_label,
  body: message.body,
  mentions: message.mentions,
  material_ids: message.material_ids,
  woke_agent_ids: [key],
  id: "p",
  seq: 2,
  author_agent_id: null,
};
it("reduces every event immutably, orders posts and ignores stale leases and repeated sequences", () => {
  let data = empty();
  function send(payload: Payload) {
    const before = structuredClone(data);
    const event = { seq: data.seq + 1, group_id: id, at, payload };
    const next = applyEvent(data, event);
    expect(data).toEqual(before);
    expect(applyEvent(next, event)).toBe(next);
    data = next;
  }
  send({ type: "template_changed", data: template });
  expect(data.templates).toHaveLength(1);
  send({ type: "template_deleted", data: { template_id: "tpl" } });
  expect(data.templates).toHaveLength(0);
  const provider: Provider = {
    id: "prv",
    name: "OpenRouter",
    harness: "codex",
    base_url: "https://openrouter.ai/api/v1",
    wire_api: "responses",
    has_api_key: true,
    api_key_hint: "sk-…abcd",
    created_at: at,
    updated_at: at,
  };
  send({ type: "provider_changed", data: provider });
  expect(data.providers).toEqual([provider]);
  send({ type: "provider_deleted", data: { provider_id: "prv" } });
  expect(data.providers).toHaveLength(0);
  send({
    type: "group_changed",
    data: { ...group, id, leader_agent_id: key, status: "active", created_at: at, updated_at: at },
  });
  expect(data.groups[0].title).toBe("Test");
  send({ type: "agent_changed", data: agent });
  expect(data.agents).toEqual([agent]);
  send({
    type: "lease_changed",
    data: {
      id: "b",
      group_id: id,
      agent_id: key,
      generation: 1,
      harness: "codex",
      model: "gpt",
      token_hash: "",
      thread_ref: null,
      active: true,
      started_at: at,
      ended_at: null,
    },
  });
  expect(data.agents[0].active_lease).toBe("b");
  const usage = { input: 1, output: 2, total: 3, cached: 0 };
  const turn = {
    id: "t1",
    group_id: id,
    agent_id: key,
    lease_id: "b",
    template_id: "tpl",
    harness: "codex" as const,
    model: "gpt",
    prompt: "Check status",
    output: "",
    tools: [],
    usage,
    error: null,
    started_at: at,
    ended_at: null,
  };
  send({ type: "turn_changed", data: { ...turn, state: "streaming" } });
  send({ type: "turn_changed", data: { ...turn, lease_id: "old", state: "failed" } });
  expect(data.agents[0].turn_state).toBe("streaming");
  for (const delta of ["a", "b"]) send({ type: "turn_delta", data: { lease_id: "b", delta } });
  expect(data.output.b).toBe("ab");
  send({ type: "tool_activity", data: { lease_id: "b", tool: "git", detail: "status" } });
  expect(data.tools.b[0].tool).toBe("git");
  send({ type: "post_created", data: post });
  send({ type: "post_created", data: { ...post, id: "early", seq: 1 } });
  expect(data.posts.map((row) => row.seq)).toEqual([1, 2]);
  send({ type: "cursor_updated", data: { agent_id: key, last_seq: 2, updated_at: at } });
  expect(data.cursors[0].last_seq).toBe(2);
  send({
    type: "task_changed",
    data: {
      ...assignment,
      ...common,
      id: "o",
      status: "open",
      issuer_agent_id: null,
      repair_count: 0,
      material_ids: [],
      verdict: null,
      updated_at: at,
    },
  });
  expect(data.tasks[0].id).toBe("o");
  send({ type: "material_created", data: { ...material, ...common, id: "m", author_agent_id: null, version: 1 } });
  expect(data.materials[0].version).toBe(1);
  send({ type: "usage_updated", data: { agent_id: key, lease_id: "b", usage: { ...usage, total: 7 } } });
  expect(data.usage[key].total).toBe(7);
  send({ type: "workspace_changed", data: { workspace_id: "w" } });
  expect(data.workspaces.w).toBe(data.seq);
  const daemon: Daemonstatus = {
    status: "ready",
    version: "0.1.0",
    host: "workshop.perish",
    harnesses: ["codex", "antigravity"],
    boot_id: "boot-1",
    pid: 1234,
    started_at: at,
    upgrade_available: true,
    binary_changed: true,
    web_changed: false,
    upgrade_state: "draining",
    active_agents: 2,
    busy_agents: 1,
    busy_names: ["Leader"],
    upgrade_error: null,
  };
  send({ type: "daemon_changed", data: daemon });
  expect(data.daemon).toEqual(daemon);
  send({
    type: "daemon_changed",
    data: { ...daemon, boot_id: "boot-0", started_at: "2025-12-17T00:00:00Z", upgrade_state: "restarting" },
  });
  expect(data.daemon?.boot_id).toBe("boot-1");
  expect(data.daemon?.upgrade_state).toBe("draining");
  send({
    type: "daemon_changed",
    data: { ...daemon, boot_id: "boot-2", started_at: "2027-01-01T00:00:00Z", upgrade_state: "idle" },
  });
  expect(data.daemon?.boot_id).toBe("boot-2");
  expect(data.daemon?.upgrade_state).toBe("idle");
  send({ type: "turn_changed", data: { ...turn, id: "t2", state: "started" } });
  expect(data.output.b).toBe("");
  expect(data.tools.b).toEqual([]);
  expect(data.history.map((item) => item.id)).toEqual(["t1", "t2"]);
  expect(data.history[0].output).toBe("ab");
  expect(data.history[0].tools[0].tool).toBe("git");
  send({
    type: "post_created",
    data: {
      ...post,
      id: "sys",
      seq: 3,
      author_label: "System",
      origin: "system",
      system_event: "session_retired",
    },
  });
  expect(data.posts[2].origin).toBe("system");
  expect(data.posts[2].system_event).toBe("session_retired");
  send({
    type: "turn_changed",
    data: {
      ...turn,
      id: "t3",
      state: "completed",
      origin: "board",
      source_label: "Board #1 · Leader",
      source_ref: "board:1",
    },
  });
  expect(data.history[2].origin).toBe("board");
  expect(data.history[2].source_label).toBe("Board #1 · Leader");
  send({
    type: "agent_changed",
    data: {
      ...agent,
      active_lease: null,
      retired_at: at,
      retire_reason: "done",
    },
  });
  expect(data.agents[0].retired_at).toBe(at);
  expect(data.agents[0].retire_reason).toBe("done");
});
it.each(["ws", "sse"] as const)("reconnects %s with backoff and resumes once per sequence", (transport) => {
  vi.useFakeTimers();
  const channels: Channel[] = [];
  class Channel {
    onmessage = (frame: { data: string }) => {};
    onerror = () => {};
    close = vi.fn();
    constructor(readonly url: URL) {
      channels.push(this);
    }
  }
  vi.stubGlobal("WebSocket", Channel);
  vi.stubGlobal("EventSource", Channel);
  const stream = new EventStream(base, 3, transport);
  const listener = vi.fn();
  const unsubscribe = stream.subscribe(listener);
  const path = transport === "ws" ? "wss://workshop.perish/api/v1/events" : base + "/api/v1/stream";
  expect(channels[0].url.href).toBe(path + "?since_seq=3");
  const frame = { data: JSON.stringify({ seq: 8, payload: { type: "post_created", data: post } }) };
  channels[0].onmessage({ data: "bad" });
  channels[0].onmessage(frame);
  channels[0].onmessage(frame);
  expect(listener).toHaveBeenCalledTimes(1);
  channels[0].onerror();
  vi.advanceTimersByTime(500);
  expect(channels[1].url.href).toBe(path + "?since_seq=8");
  channels[1].onerror();
  vi.advanceTimersByTime(999);
  expect(channels).toHaveLength(2);
  vi.advanceTimersByTime(1);
  expect(channels).toHaveLength(3);
  channels[2].onerror();
  unsubscribe();
  vi.runAllTimers();
  expect(channels).toHaveLength(3);
});
it("accepts Lathe providers across supported wire APIs", () => {
  const providers: Provider[] = (["chat", "responses", "anthropic"] as Wireapi[]).map((wireapi) => ({
    id: "prv-" + wireapi,
    name: "Lathe " + wireapi,
    harness: "pi",
    base_url: "https://api.example.com",
    "wire_api": wireapi,
    has_api_key: false,
    api_key_hint: null,
    created_at: at,
    updated_at: at,
  }));
  expect(providers.map((item) => item.wire_api)).toEqual(["chat", "responses", "anthropic"]);
});
it("parses extended dashboard governance payload and supports legacy fields", async () => {
  const usage = { input: 1000, output: 200, cached: 500, total: 1200 };
  const legacy: Dashboard = {
    fleet: { total_groups: 1, active_groups: 1, total_agents: 1, streaming_agents: 0, error_agents: 0 },
    usage: { total: usage, cache_hit_rate: 0.5, turns: 1, by_harness: [], by_model: [], by_group: [] },
    efficiency: { avg_turn_ms: 1000, total_active_ms: 1000, avg_task_cycle_ms: 0, tokens_per_settled_task: 0 },
    quality: {
      total_tasks: 0,
      open_tasks: 0,
      settled_tasks: 0,
      first_pass_rate: 0,
      total_repairs: 0,
      failed_turns: 0,
      limited_turns: 0,
      cancelled_turns: 0,
    },
  };
  const extended: Dashboard = {
    fleet: {
      ...legacy.fleet,
      live_leases: 1,
      active_agents: 2,
      retired_agents: 1,
      inbox_timeouts: 1,
      stalled_turns: [],
    },
    usage: { ...legacy.usage, by_role: [], by_tier: [], avg_tokens_per_step: 120 },
    efficiency: { ...legacy.efficiency, effective_concurrency: 1.5, single_thread_ratio: 0.4, leader_edit_ratio: 0.25 },
    quality: {
      ...legacy.quality,
      unknown_turns: 1,
      completed_turns: 3,
      wasted_ms: 4000,
      wasted_time_ratio: 0.2,
      wasted_tokens: 300,
    },
    operations: {
      total_ops: 5,
      total_streaks: 2,
      total_duration_ms: 8000,
      ge4_ops_ratio: 0.8,
      ge4_duration_ratio: 0.75,
      avg_serial_waves: 2,
      serial_streak_ops_ratio: 0,
      buckets: [],
      by_category: [],
      top_streaks: [],
    },
  };
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockResolvedValueOnce(Response.json({ dashboard: extended }))
      .mockResolvedValueOnce(Response.json({ dashboard: legacy })),
  );
  expect((await client.getDashboard("g1")).dashboard.operations?.ge4_ops_ratio).toBe(0.8);
  expect((await client.getDashboard()).dashboard.operations).toBeUndefined();
});
