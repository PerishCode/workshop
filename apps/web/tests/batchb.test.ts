import { render } from "svelte/server";
import { Ring, maxbytes, maxentries, scrub } from "@/recorder";
import { expect, it, vi } from "vitest";
import Create from "@/lib/components/Create.svelte";
import Rail from "@/lib/components/Rail.svelte";
import Rebind from "@/lib/components/Rebind.svelte";
import Agentchat from "@/views/Agentchat.svelte";
import Groupchat from "@/views/Groupchat.svelte";
import Groupdash from "@/views/Groupdash.svelte";
import Templates from "@/views/Templates.svelte";
import { demodashboard, demoharnesses } from "@/lib/fixture";
import { ctxlabel, datetime, defaultmodel, geminimodel, harnessmodels, modelerror } from "@/lib/format";
import Harnesses from "@/views/Harnesses.svelte";
import Telemetry from "@/dashboard/Telemetry.svelte";
import { groupoption, spendoption, tokenoption } from "@/views/group/charts";
import { Store, view } from "@/lib/store";

function panel() {
  const store = new Store();
  const data = store.data;
  const harnesses = demoharnesses(data);
  const dashboard = demodashboard(data);
  return { store, data, harnesses, dashboard, detail: view(data, data.groups[0]) };
}

it("distinguishes human, relay and system messages and handles retired sessions cleanly", async () => {
  const { store, data } = panel();
  const retired = {
    ...data.agents[1],
    id: "old",
    name: "Oldworker",
    active_lease: null,
    turn_state: "cancelled" as const,
    retired_at: "2026-12-18T05:10:00Z",
    retire_reason: "Completed Batch A",
  };
  data.agents.push(retired);
  data.posts.push(
    {
      id: "human",
      seq: 2,
      group_id: data.groups[0].id,
      author_agent_id: null,
      author_label: "Operator",
      origin: "human",
      body: "Direct human post",
      mentions: [],
      woke_agent_ids: [],
      material_ids: [],
      created_at: "2026-12-18T05:01:00Z",
    },
    {
      id: "sys",
      seq: 3,
      group_id: data.groups[0].id,
      author_agent_id: null,
      author_label: "System",
      origin: "system",
      system_event: "session_retired",
      body: "Oldworker retired",
      mentions: [],
      woke_agent_ids: [],
      material_ids: [],
      created_at: "2026-12-18T05:10:00Z",
    },
    {
      id: "legacy",
      seq: 4,
      group_id: data.groups[0].id,
      author_agent_id: null,
      author_label: "workshop",
      body: "Legacy notice",
      mentions: [],
      woke_agent_ids: [],
      material_ids: [],
      created_at: "2026-12-18T05:11:00Z",
    },
  );
  data.history.push(
    {
      ...data.history[1],
      id: "turn-board",
      agent_id: "lin",
      origin: "board",
      source_label: "Board #1 · Ada",
      source_ref: "board:1",
      prompt: "Review cache changes",
    },
    {
      ...data.history[1],
      id: "turn-sys",
      agent_id: "lin",
      origin: "system",
      source_label: "System · resume_fallback",
      source_ref: "resume_fallback",
      prompt: "Replaying unread inbox",
    },
    {
      ...data.history[1],
      id: "turn-old",
      agent_id: "old",
      origin: "task",
      source_label: "Task · Batch A",
      source_ref: "task:1",
      prompt: "Ship Batch A",
    },
  );
  const detail = view(data, data.groups[0]);

  const rail = render(Rail, {
    props: { data, select: vi.fn(), create: vi.fn(), inspect: vi.fn() },
  }).body;
  expect(rail).toContain("Ada");
  expect(rail).toContain("Lin");
  expect(rail).not.toContain("Oldworker");
  expect(rail).toContain("2 agents");

  const board = render(Groupchat, {
    props: {
      store,
      detail,
      inspect: vi.fn(),
      add: vi.fn(),
    },
  }).body;
  expect(board).toContain("Session Retired");
  expect(board).toContain("Legacy notice");
  expect(board).toContain('class="system');
  expect(board).toContain('class="user');
  expect(board).toContain('class="agent');
  expect(board).not.toContain("@Oldworker");

  const linchat = render(Agentchat, {
    props: {
      store,
      detail,
      data,
      agent: detail.agents[1],
      inspect: vi.fn(),
      back: vi.fn(),
    },
  }).body;
  expect(linchat).toContain("hanyuanxi");
  expect(linchat).toContain("Ada");
  expect(linchat).toContain("Board #1");
  expect(linchat).toContain("System");
  expect(linchat).toContain("Resume Fallback");
  expect(linchat).toContain('class="relay');
  expect(linchat).toContain('class="system');

  const retiredchat = render(Agentchat, {
    props: {
      store,
      detail,
      data,
      agent: retired,
      inspect: vi.fn(),
      back: vi.fn(),
    },
  }).body;
  expect(retiredchat).toContain("Release readiness");
  expect(retiredchat).toContain("Oldworker");
  expect(retiredchat).toContain("Batch A");
  expect(retiredchat).toContain("Task");
  const stamp = datetime(retired.retired_at);
  expect(retiredchat).toContain(`Session retired · ${stamp} · Completed Batch A`);
  expect(retiredchat).not.toContain("<textarea");
  expect(retiredchat).not.toContain(">Start<");

  const collapsed = render(Groupdash, {
    props: {
      store,
      detail,
      data,
      inspect: vi.fn(),
      openagent: vi.fn(),
      add: vi.fn(),
    },
  }).body;
  expect(collapsed).toContain("Retired Sessions (1)");
  expect(collapsed).toContain("Show");
  expect(collapsed).toContain("Retire");
  expect(collapsed).not.toContain("Completed Batch A");

  const expanded = render(Groupdash, {
    props: {
      store,
      detail,
      data,
      retired: true,
      inspect: vi.fn(),
      openagent: vi.fn(),
      add: vi.fn(),
    },
  }).body;
  expect(expanded).toContain("Oldworker");
  expect(expanded).toContain(stamp);
  expect(expanded).toContain("Completed Batch A");
  expect(expanded).toContain("Read-only");

  const demo = new Store();
  await demo.retire(demo.data.agents[1], "Batch done");
  expect(demo.data.agents[1].retired_at).toBeTruthy();
  expect(demo.data.agents[1].retire_reason).toBe("Batch done");
  expect(demo.data.agents[1].active_lease).toBeNull();
});

it("echoes harness profile env and context watermark read-only", () => {
  const { store, data, harnesses, detail } = panel();
  const page = render(Harnesses, { props: { harnesses, reprobe: vi.fn() } }).body;
  expect(page).toContain("~/.config/workshop/profile");
  expect(page).toContain("AGY_CLI_AUTO_COMPACT_OVERRIDE=180K");

  expect(ctxlabel({ context_used: 156977, context_limit: 180000 })).toBe("ctx 157K / 180K");
  expect(ctxlabel({ context_used: 42000 })).toBe("ctx 42K");
  expect(ctxlabel({ context_used: 0 })).toBe("");

  data.usage[detail.agents[0].id] = {
    input: 10000,
    output: 300,
    cached: 8000,
    total: 10300,
    context_used: 156977,
    context_limit: 180000,
  };
  const chat = render(Agentchat, {
    props: {
      store,
      detail,
      data,
      agent: detail.agents[0],
      inspect: vi.fn(),
      back: vi.fn(),
    },
  }).body;
  expect(chat).toContain("ctx 157K / 180K");
});

it("enforces Gemini-only Antigravity candidates and validation across Create, Rebind and Templates", () => {
  const { store, data, harnesses } = panel();
  const agy = harnesses.find((row) => row.kind === "antigravity")!;
  const pi = harnesses.find((row) => row.kind === "pi")!;
  expect(agy.default_model?.startsWith("gemini-")).toBe(true);
  expect(agy.models.every(geminimodel)).toBe(true);
  expect(agy.models.some((row) => row.includes("claude"))).toBe(false);
  expect(pi.default_model).toBe("deepseek-chat");
  expect(pi.models).toEqual(["deepseek-chat", "deepseek-reasoner"]);
  expect(data.harnesses).toEqual(harnesses);

  const agynote =
    "Antigravity only supports gemini-4-neon, gemini-4-carbon, gemini-helium, or gemini-pro-orchestrator models.";
  expect(geminimodel("gemini-4-neon")).toBe(true);
  expect(geminimodel("gemini-4-neon-high")).toBe(true);
  expect(geminimodel("gemini-4-carbon")).toBe(true);
  expect(geminimodel("gemini-4-carbon-high")).toBe(true);
  expect(geminimodel("gemini-helium")).toBe(true);
  expect(geminimodel(" gemini-helium-high ")).toBe(true);
  expect(geminimodel("gemini-pro-orchestrator")).toBe(true);
  expect(geminimodel("gemini-pro-orchestrator-high")).toBe(true);
  expect(geminimodel("gemini-4-neon-")).toBe(false);
  expect(geminimodel("gemini-4-hydrogen")).toBe(false);
  expect(geminimodel("gemini-4-hydrogen-high")).toBe(false);
  expect(geminimodel("gemini-")).toBe(false);
  expect(geminimodel("claude-sonnet-4")).toBe(false);
  expect(modelerror("antigravity", "claude-sonnet-4")).toBe(agynote);
  expect(modelerror("antigravity", "gemini-4-hydrogen-high")).toBe(agynote);
  expect(modelerror("antigravity", "gemini-4-hydrogen")).toBe(agynote);
  expect(modelerror("antigravity", "gemini-")).toBe(agynote);
  expect(modelerror("antigravity", "gemini-4-neon-high")).toBe("");
  expect(modelerror("antigravity", "gemini-helium")).toBe("");
  expect(modelerror("antigravity", "gemini-pro-orchestrator")).toBe("");
  expect(modelerror("antigravity", "")).toBe("");
  expect(modelerror("codex", "gpt-6.3-astra")).toBe("");
  expect(modelerror("pi", "deepseek-chat")).toBe("");
  expect(modelerror("pi", "claude-sonnet-4")).toBe("");

  const pollutedagy = {
    ...agy,
    default_model: "gemini-4-hydrogen-high",
    models: ["claude-sonnet-4", "gemini-4-hydrogen-high", "gemini-4-hydrogen-medium", "gemini-", ...agy.models],
  };
  const polluted = harnesses.map((row) => (row.kind === "antigravity" ? pollutedagy : row));
  expect(harnessmodels(polluted, "antigravity")).toEqual(agy.models);
  expect(defaultmodel(polluted, "antigravity")).toBe("gemini-4-neon-high");

  store.data = { ...data, harnesses: polluted };
  const validcreate = render(Create, {
    props: {
      store,
      modal: "agent",
      id: "release",
      preset: { name: "Scout", harness: "antigravity", model: "gemini-4-neon-high" },
      select: vi.fn(),
    },
  }).body;
  expect(validcreate).toContain("Model preset");
  expect(validcreate).toContain("gemini-4-neon-high");
  expect(validcreate).not.toContain("claude-sonnet-4");
  expect(validcreate).not.toContain("gemini-4-hydrogen-high");
  expect(validcreate).not.toContain(agynote);
  expect(validcreate).not.toMatch(/disabled[^>]*>[\s\S]*?Spawn Agent/);

  const badcreate = render(Create, {
    props: {
      store,
      modal: "agent",
      id: "release",
      preset: { name: "Scout", harness: "antigravity", model: "claude-sonnet-4" },
      select: vi.fn(),
    },
  }).body;
  expect(badcreate).toContain(agynote);
  expect(badcreate).toMatch(/disabled[^>]*>[\s\S]*?Spawn Agent/);

  const hydrogencreate = render(Create, {
    props: {
      store,
      modal: "agent",
      id: "release",
      preset: { name: "Scout", harness: "antigravity", model: "gemini-4-hydrogen-high" },
      select: vi.fn(),
    },
  }).body;
  expect(hydrogencreate).toContain(agynote);
  expect(hydrogencreate).toMatch(/disabled[^>]*>[\s\S]*?Spawn Agent/);

  const picreate = render(Create, {
    props: {
      store,
      modal: "agent",
      id: "release",
      preset: { name: "PiWorker", harness: "pi", model: "deepseek-chat" },
      select: vi.fn(),
    },
  }).body;
  expect(picreate).toContain("deepseek-chat");
  expect(picreate).toContain("deepseek-reasoner");
  expect(picreate).not.toContain(agynote);
  expect(picreate).not.toMatch(/disabled[^>]*>[\s\S]*?Spawn Agent/);

  const ada = data.agents[0];
  const validrebind = render(Rebind, {
    props: { store, agent: ada, templates: data.templates, open: true },
  }).body;
  expect(validrebind).toContain("Model preset");
  expect(validrebind).toContain("gemini-4-neon-high");
  expect(validrebind).not.toContain("claude-sonnet-4");
  expect(validrebind).not.toContain("gemini-4-hydrogen-high");
  expect(validrebind).not.toContain(agynote);
  expect(validrebind).not.toMatch(/disabled[^>]*>[\s\S]*?Apply &amp; Restart/);

  const badrebind = render(Rebind, {
    props: { store, agent: { ...ada, model: "gemini-4-hydrogen-medium" }, templates: data.templates, open: true },
  }).body;
  expect(badrebind).toContain(agynote);
  expect(badrebind).toMatch(/disabled[^>]*>[\s\S]*?Apply &amp; Restart/);

  const pirebind = render(Rebind, {
    props: {
      store,
      agent: { ...ada, harness: "pi", model: "deepseek-reasoner" },
      templates: data.templates,
      open: true,
    },
  }).body;
  expect(pirebind).toContain("deepseek-chat");
  expect(pirebind).toContain("deepseek-reasoner");
  expect(pirebind).not.toContain(agynote);
  expect(pirebind).not.toMatch(/disabled[^>]*>[\s\S]*?Apply &amp; Restart/);

  const validtpl = render(Templates, {
    props: { store, data: store.data, open: true, editing: data.templates[0] },
  }).body;
  expect(validtpl).toContain("Model preset");
  expect(validtpl).toContain("gemini-4-neon-high");
  expect(validtpl).not.toContain("claude-sonnet-4");
  expect(validtpl).not.toContain("gemini-4-hydrogen-high");
  expect(validtpl).not.toContain(agynote);
  expect(validtpl).not.toMatch(/disabled[^>]*>[\s\S]*?Save Template/);

  const badtpl = render(Templates, {
    props: { store, data: store.data, open: true, editing: { ...data.templates[0], model: "gemini-4-hydrogen-high" } },
  }).body;
  expect(badtpl).toContain(agynote);
  expect(badtpl).toMatch(/disabled[^>]*>[\s\S]*?Save Template/);

  const pitpl = render(Templates, {
    props: {
      store,
      data: store.data,
      open: true,
      editing: { ...data.templates[3], harness: "pi", model: "deepseek-chat" },
    },
  }).body;
  expect(pitpl).toContain("deepseek-chat");
  expect(pitpl).toContain("deepseek-reasoner");
  expect(pitpl).not.toContain(agynote);
  expect(pitpl).not.toMatch(/disabled[^>]*>[\s\S]*?Save Template/);
});

function memstore(): Storage {
  const map = new Map<string, string>();
  return {
    get length() {
      return map.size;
    },
    clear: () => map.clear(),
    getItem: (key: string) => map.get(key) ?? null,
    key: (index: number) => [...map.keys()][index] ?? null,
    removeItem: (key: string) => void map.delete(key),
    setItem: (key: string, value: string) => void map.set(key, value),
  };
}

it("bounds the localStorage ring buffer, survives reload, scrubs secrets, and acks partially", () => {
  const storage = memstore();
  const ring = new Ring(storage, maxentries, maxbytes);
  for (let i = 0; i < maxentries + 15; i += 1) {
    ring.push("breadcrumb", { detail: `step-${i} Bearer secret123 token=abc password=xyz` });
  }
  expect(ring.size()).toBe(maxentries);
  const first = ring.peek(1)[0];
  expect(first.event.detail).toContain("step-15");
  expect(first.event.detail).not.toContain("secret123");
  expect(first.event.detail).not.toContain("=abc");
  expect(first.event.detail).not.toContain("=xyz");
  expect(scrub("Authorization: Bearer tok_999 cookie=sid123", 64)).toBe("Authorization=[redacted] cookie=[redacted]");
  const ackids = ring.peek(10).map((row) => row.id);
  const fresh = ring.push("freeze", { duration_ms: 2500, detail: "hard_stall" });
  expect(ring.ack(ackids)).toBe(9);
  const reloaded = new Ring(storage, maxentries, maxbytes);
  expect(reloaded.size()).toBe(71);
  expect(reloaded.peek(100).some((row) => row.id === fresh.id)).toBe(true);
  reloaded.checkpoint({ at: "2026-12-22T09:00:00Z", route: "#/board", stalled: true, duration_ms: 3100 });
  const after = new Ring(storage, maxentries, maxbytes);
  expect(after.take()?.duration_ms).toBe(3100);
  expect(after.take()).toBeUndefined();
});

it("renders codex, pi and antigravity tracks without alphabetical truncation or double counting", () => {
  const { dashboard } = panel();
  const bucket = (key: string, label: string, turns: number, input: number, cached: number, output: number) => ({
    key,
    label,
    turns,
    usage: { input, cached, output, total: input + output },
    duration_ms: 1000,
  });
  const agy = Array.from({ length: 9 }, (unused, index) => {
    void unused;
    return bucket(`antigravity:gemini-${index}`, `gemini-${index}`, 10 + index, 500 + index * 50, 400, 10);
  });
  const models = [
    ...agy,
    bucket("codex:gpt-6.3-astra", "gpt-6.3-astra", 388, 8000, 7900, 20),
    bucket("pi:deepseek-flash", "deepseek-flash", 75, 400, 300, 5),
  ];
  const harnesses = [
    bucket("antigravity", "antigravity", 1800, 2400, 2300, 20),
    bucket("codex", "codex", 398, 8000, 7900, 20),
    bucket("pi", "pi", 75, 400, 300, 5),
  ];
  const rich = {
    ...dashboard,
    usage: {
      ...dashboard.usage,
      total: { input: 10800, cached: 10500, output: 45, total: 10845 },
      turns: 2273,
      by_harness: harnesses,
      by_model: models,
      by_group: Array.from({ length: 10 }, (unused, index) => {
        void unused;
        return bucket(`g${index}`, `Group ${index}`, 1, 100 * (index + 1), 50, 10);
      }),
      by_lane: [
        { ...harnesses[0], key: "subscription", label: "Subscription", billable_tokens: 240 },
        { ...harnesses[2], key: "external_api", label: "External API", billable_tokens: 105 },
      ],
      by_provider: [{ ...harnesses[2], key: "deepseek", label: "deepseek", billable_tokens: 105 }],
    },
  };
  type Baropt = { "yAxis": { data: string[] }; series: { name: string; data: number[] }[] };
  const spend = spendoption(rich) as Baropt;
  expect(spend["yAxis"].data[0]).toBe("gpt-6.3-astra");
  expect(spend["yAxis"].data).toContain("deepseek-flash");
  expect(spend.series[0]).toMatchObject({ name: "Uncached", data: expect.arrayContaining([100]) });
  const grp = groupoption(rich) as Baropt;
  expect(grp["yAxis"].data[0]).toBe("Group 9");
  const donut = tokenoption(rich) as { series: { data: { name: string; value: number }[] }[] };
  expect(donut.series[0].data.map((item) => [item.name, item.value])).toEqual([
    ["Uncached", 300],
    ["Cached", 10500],
    ["Output", 45],
  ]);
  const html = render(Telemetry, { props: { dashboard: rich } }).body;
  for (const text of ["codex · 398 turns", "antigravity · 1800 turns", "pi · 75 turns", "deepseek"]) {
    expect(html).toContain(text);
  }
});
