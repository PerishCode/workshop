import { readFileSync } from "node:fs";
import { render } from "svelte/server";
import { expect, it, vi } from "vitest";
import Header from "@/lib/components/Header.svelte";
import Rail from "@/lib/components/Rail.svelte";
import { formathash, parsehash } from "@/lib/route";
import { Store, view } from "@/lib/store";
import Charterpanel from "@/window/Charterpanel.svelte";
import Bylawspanel from "@/views/group/sub/Bylawspanel.svelte";
import { chartermax, democharter, demoprompt, groupsync, savebylaws, savecharter } from "@/window/charter";
import Dashboard from "@/views/Dashboard.svelte";
import Trackmix from "@/views/group/Trackmix.svelte";
import { buildmix, guardrailwarn, lanetierlabel } from "@/views/group/sub/trackmix";
import Groupdash from "@/views/Groupdash.svelte";
import Agentchat from "@/views/Agentchat.svelte";
import Templates from "@/views/Templates.svelte";
import { demodashboard, fixture } from "@/lib/fixture";

it("renders group overview dashboard, 3-way switcher, and board routes", () => {
  const store = new Store();
  const data = store.data;
  const detail = view(data, data.groups[0]);
  const emptygroup = view(data, data.groups[1]);

  const groupdash = render(Groupdash, {
    props: {
      store,
      detail,
      data,
      inspect: vi.fn(),
      openagent: vi.fn(),
      add: vi.fn(),
      mode: vi.fn(),
    },
  }).body;
  for (const label of "Verify cache isolation and ship release|Overview|Project|Board|Attention|Delivery|Crew|Group Usage|Active Crew|Active Delivery|Recent Board|Recent Materials &amp; Tasks|release/cache".split(
    "|",
  )) {
    expect(groupdash).toContain(label);
  }

  expect(
    render(Groupdash, {
      props: {
        store,
        detail: emptygroup,
        data,
        inspect: vi.fn(),
        openagent: vi.fn(),
        add: vi.fn(),
      },
    }).body,
  ).toContain("No runtime agents");

  const boardheader = render(Header, {
    props: {
      status: "Live",
      busy: false,
      surface: "board",
      tone: "dark",
      navigate: vi.fn(),
      refresh: vi.fn(),
    },
  }).body;
  expect(boardheader).toContain('aria-current="page"');

  const boardrail = render(Rail, {
    props: {
      data,
      surface: "board",
      active: "release",
      select: vi.fn(),
      create: vi.fn(),
      inspect: vi.fn(),
    },
  }).body;
  expect(boardrail).toContain("Release readiness");

  expect(parsehash("#/groups/g1/board")).toEqual({ surface: "board", group: "g1", agent: "" });
  expect(formathash({ surface: "board", group: "g1", agent: "" })).toBe("#/groups/g1/board");
  expect(parsehash("#/groups/g1")).toEqual({ surface: "group", group: "g1", agent: "" });
  expect(formathash({ surface: "group", group: "g1", agent: "" })).toBe("#/groups/g1");
});

it("renders providers section and bound template provider tags", () => {
  const store = new Store();
  const data = store.data;
  const bound = {
    ...data.templates[3],
    id: "tpl-bound",
    name: "codex-bound",
    builtin: false,
    provider_id: "prv-openrouter",
  };
  const body = render(Templates, {
    props: { store, data: { ...data, templates: [...data.templates, bound] } },
  }).body;
  for (const label of "Providers|New Provider|OpenRouter|https://openrouter.ai/api/v1|Key sk-…demo|1 template|Default (~/.codex)".split(
    "|",
  )) {
    expect(body).toContain(label);
  }
});

it("renders Pi provider and template bindings", () => {
  const store = new Store();
  const data = store.data;
  const provider = {
    ...data.providers[0],
    id: "prv-pi",
    name: "Pi Endpoint",
    harness: "pi" as const,
    wire_api: "anthropic" as const,
  };
  const bound = {
    ...data.templates[3],
    id: "tpl-pi-bound",
    name: "pi-bound",
    harness: "pi" as const,
    provider_id: provider.id,
  };
  const unbound = { ...bound, id: "tpl-pi-unbound", name: "pi-unbound", provider_id: null };
  const body = render(Templates, {
    props: {
      store,
      data: { ...data, providers: [...data.providers, provider], templates: [...data.templates, bound, unbound] },
    },
  }).body;
  for (const label of ["Pi Endpoint", "pi", "anthropic", "pi-bound", "Pi Endpoint", "pi-unbound", "Default (pi)"]) {
    expect(body).toContain(label);
  }
});

it("renders active fleet, governance cards, friction alerts, and operation streaks on Dashboard and Groupdash", () => {
  const base = fixture();
  const retired = {
    ...base.agents[1],
    id: "ret-1",
    name: "OldWorker",
    active_lease: null,
    retired_at: "2026-12-17T09:00:00Z",
    retire_reason: "done",
  };
  const stalledturn = {
    ...base.history[0],
    id: "turn-stalled",
    agent_id: "ada",
    state: "streaming" as const,
    started_at: "2026-12-17T08:00:00Z",
    ended_at: null,
  };
  const unknownturn = {
    ...base.history[1],
    id: "turn-unk",
    harness: "codex" as const,
    state: "unknown" as const,
    usage: { input: 1000, output: 200, cached: 0, total: 1200 },
  };
  const settledtask = {
    ...base.tasks[0],
    id: "task-settled",
    status: "settled" as const,
    created_at: "2026-12-17T10:00:00Z",
    updated_at: "2026-12-17T10:01:00Z",
  };
  const timeoutpost = {
    ...base.posts[0],
    id: "post-timeout",
    seq: 2,
    origin: "system" as const,
    system_event: "inbox_timeout",
    body: "[Inbox Timeout] @Ada waiting 120s",
  };
  const rich = {
    ...base,
    agents: [...base.agents, retired],
    history: [...base.history, stalledturn, unknownturn],
    tasks: [...base.tasks, settledtask],
    posts: [...base.posts, timeoutpost],
  };

  const dash = demodashboard(rich, "release");
  expect(dash.fleet.active_agents).toBe(2);
  expect(dash.fleet.retired_agents).toBe(1);
  expect(dash.fleet.live_leases).toBe(2);
  expect(dash.fleet.inbox_timeouts).toBe(1);
  expect(dash.fleet.stalled_turns?.length).toBe(1);
  expect(dash.quality.unknown_turns).toBe(1);
  expect(dash.quality.wasted_tokens).toBe(1200);
  expect(dash.efficiency.avg_exec_ms).toBeGreaterThan(0);
  expect(dash.operations?.buckets.map((b) => b.bucket)).toEqual(["1", "2-3", "4-6", "7+"]);
  expect(dash.operations?.top_streaks.length).toBeGreaterThan(0);
  expect(Number.isNaN(dash.efficiency.effective_concurrency)).toBe(false);

  const overviewhtml = render(Dashboard, {
    props: { data: rich, dashboard: dash, tab: "overview", refresh: vi.fn() },
  }).body;
  for (const label of [
    "2 live",
    "1 retired",
    "2 friction",
    "1 inbox timeouts",
    "stalled",
    "Friction &amp; Anomaly Callouts",
    "Secretary Desk",
    "Key Decisions Radar",
    "Self-Scheduled Wake Alarms",
  ]) {
    expect(overviewhtml).toContain(label);
  }
  expect(overviewhtml).not.toContain(">3<");
  expect(overviewhtml).not.toContain("data-chart");
  expect(overviewhtml).not.toContain("data-dashgrid");
  expect(overviewhtml).toContain('class="metric');

  const telhtml = render(Dashboard, {
    props: { data: rich, dashboard: dash, tab: "telemetry", refresh: vi.fn() },
  }).body;
  for (const label of [
    "Token Usage Mix",
    "Usage by Harness &amp; Model",
    "Operation Streaks Distribution",
    "Reliability &amp; Harness Success",
    "Usage by Group",
    "Efficiency &amp; Cost Governance",
    "data-dashgrid",
    "data-chart",
  ]) {
    expect(telhtml).toContain(label);
  }

  const opshtml = render(Dashboard, {
    props: { data: rich, dashboard: dash, tab: "operations", refresh: vi.fn() },
  }).body;
  for (const label of [
    "Friction Alerts",
    "1 inbox timeouts",
    "stalled",
    "Parallelism &amp; Cycle Split",
    "Exec ",
    "Settle lag ",
    "P90 cycle ",
    "Delegation &amp; Context Pressure",
    "By Role",
    "Leader",
    "Worker",
    "By Tier",
    "heavy",
    "standard",
    "Leader edits ",
    "Reliability &amp; Waste",
    "1 unknown",
    "Wasted ",
    "Harness Reliability",
    "Operation Streaks",
    "Len 1",
    "Len 2-3",
    "Len 4-6",
    "Len 7+",
    "Category Matrix",
    "Top 5 Streaks",
    "shell",
    "verify",
  ]) {
    expect(opshtml).toContain(label);
  }

  const store = new Store(rich);
  const detail = view(rich, rich.groups[0]);
  const grouphtml = render(Groupdash, {
    props: {
      store,
      detail,
      data: rich,
      inspect: vi.fn(),
      openagent: vi.fn(),
      add: vi.fn(),
      mode: vi.fn(),
    },
  }).body;
  for (const label of ["1 inbox timeout(s)", "Telemetry ↗", "Group Labels", "Group Scope &amp; Bylaws", "Inspect"]) {
    expect(grouphtml).toContain(label);
  }
  for (const absent of ["Telemetry Cockpit", "data-dashgrid", "data-chart", "Track Mix", "Secretary Desk"]) {
    expect(grouphtml).not.toContain(absent);
  }
  expect(grouphtml).toContain('class="metric');

  const livebase = fixture();
  const liveturn = {
    ...livebase.history[0],
    output: "",
    tools: [{ tool: "shell", detail: "pnpm -r test", status: "running" as const }],
  };
  livebase.history = [liveturn, livebase.history[1]];
  const livestore = new Store(livebase);
  const livedetail = view(livebase, livebase.groups[0]);
  const livechat = render(Agentchat, {
    props: {
      store: livestore,
      detail: livedetail,
      data: livebase,
      agent: livedetail.agents[0],
      inspect: vi.fn(),
      back: vi.fn(),
    },
  }).body;
  expect(livechat).toContain('data-paint="accent"');
  expect(livechat).toContain("pulse");
  expect(livechat).toContain("Live");
  expect(livechat).toContain("shell · pnpm -r test");
});

it("renders the dashboard scope picker inline without a stacked label", () => {
  const data = fixture();
  const body = render(Dashboard, {
    props: { data, dashboard: demodashboard(data), refresh: vi.fn(), openagent: vi.fn() },
  }).body;
  expect(body).toContain('aria-label="Scope"');
  expect(body).toContain("All groups");
});

it("hides the left rail on the global dashboard surface", () => {
  const app = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
  expect(app).toContain('rail={surface === "dashboard" ? undefined : rail}');
  expect(app).toContain("{#snippet rail()}");
});

it("renders charter and bylaws panels with sync and offline saves", async () => {
  const store = new Store();
  const group = store.data.groups[0];
  const sync = groupsync(store.data, group);
  expect(sync.insync + sync.stale + sync.detached).toBe(sync.agents.length);
  const stale = groupsync(
    {
      ...store.data,
      charter: { ...democharter(), rev: 9 },
      leases: store.data.leases.map((row) => ({ ...row, charter_rev: 1, bylaws_rev: 0 })),
    },
    group,
  );
  expect(stale.stale).toBe(stale.agents.filter((row) => row.state !== "detached").length);
  expect(demoprompt(store.data, group).prompts.leader).toContain("[Workshop Charter · rev 1]");
  expect(demoprompt(store.data, group).prompts.worker).toContain(`[Group Bylaws · ${group.title} · rev 0]`);
  const html = render(Charterpanel, { props: { store, data: store.data, opengroup: vi.fn() } }).body;
  for (const text of ["Workshop Charter", "rev 1", `/ ${chartermax}`, "Group Bylaws", group.title]) {
    expect(html).toContain(text);
  }
  const detail = view(store.data, group);
  const panel = render(Bylawspanel, { props: { store, detail, snap: store.data } }).body;
  for (const text of ["Group Scope", "Session Sync Status", "Leader View", "Worker View"])
    expect(panel).toContain(text);
  expect(await savecharter(store, "  ")).toBe(false);
  expect(await savecharter(store, "Be precise")).toBe(true);
  expect(store.data.charter).toMatchObject({ body: "Be precise", rev: 2 });
  expect(await savebylaws(store, group, "x".repeat(161), "")).toBe(false);
  expect(await savebylaws(store, group, "Release scope", "Ship it")).toBe(true);
  expect(store.data.groups[0]).toMatchObject({ scope: "Release scope", goal: "Ship it", bylaws_rev: 1 });
});

it("builds trackmix attribution, enforces light guardrail, and falls back smoothly when by_lane is absent", () => {
  const base = demodashboard(fixture());
  const usage = { input: 5000, output: 1000, cached: 1000, total: 6000 };
  const sublane = {
    key: "subscription",
    label: "Subscription",
    turns: 12,
    usage,
    duration_ms: 48000,
    billable_tokens: 5000,
    settled_tasks: 10,
    first_pass_tasks: 9,
    repair_tasks: 1,
    wasted_tokens: 400,
  };
  const extlane = {
    ...sublane,
    key: "external_api",
    label: "External API",
    turns: 8,
    duration_ms: 16000,
    billable_tokens: 3000,
    settled_tasks: 6,
    first_pass_tasks: 4,
    repair_tasks: 2,
    wasted_tokens: 800,
  };
  const extlight = { ...extlane, key: "external_api:light", label: "external_api:light" };
  const sublight = {
    ...sublane,
    key: "subscription:light",
    label: "subscription:light",
    settled_tasks: 6,
    first_pass_tasks: 3,
  };
  const substd = {
    ...sublane,
    key: "subscription:standard",
    label: "subscription:standard",
    settled_tasks: 2,
    billable_tokens: 316000,
  };
  expect(guardrailwarn(extlight)).toBe(true);
  expect(guardrailwarn({ ...extlight, settled_tasks: 4, first_pass_tasks: 1 })).toBe(false);
  expect(guardrailwarn(sublight)).toBe(false);
  expect(lanetierlabel(extlight)).toBe("External API · Light");

  const richdash = {
    ...base,
    usage: {
      ...base.usage,
      by_lane: [extlane, sublane],
      by_lane_tier: [substd, sublight, extlight, { ...sublane, key: "subscription:heavy", settled_tasks: 0 }],
      by_provider: [{ ...extlane, key: "deepseek", label: "DeepSeek" }],
    },
  };
  const mix = buildmix(richdash.usage);
  expect(mix).toMatchObject({
    fallback: false,
    anywarn: true,
    offload: { tasks: 4, billable: 2200, wasted: 800 },
    lightcompare: { extlabel: "Light", sublabel: "Sub Light", extbillable: 500, subbillable: 833, ratio: 833 / 500 },
  });
  expect(mix.lanes.map((row) => row.key)).toEqual(["subscription", "external_api"]);
  expect(mix.tiers.map((row) => row.key)).toEqual(
    "external_api:light|subscription:light|subscription:standard|subscription:heavy".split("|"),
  );
  expect(mix.tiers.map((row) => [row.billablepertask, row.mspertask])).toEqual([
    [500, 2667],
    [833, 8000],
    [158000, 24000],
    [null, null],
  ]);
  expect(mix.providers[0]).toMatchObject({ billablepertask: 500, mspertask: 2667 });

  const html = render(Trackmix, { props: { dashboard: richdash } }).body;
  const labels =
    "Track Mix · Subscription vs External API|Valid Offload · 4 first-pass (25%) · 2.2K|Wasted 800|Light 500/task vs Sub Light 833/task · 1.7x leaner|500/task|833/task|2.7s/task|External API · Light|Subscription · Light|Light Offload|Guardrail warning|Guardrail: first-pass &lt; 75%|External Providers Attribution|DeepSeek";
  for (const text of labels.split("|")) expect(html).toContain(text);

  const stddash = {
    ...base,
    usage: {
      ...base.usage,
      by_lane: [{ ...extlane, wasted_tokens: 9999 }, sublane],
      by_lane_tier: [
        { ...extlight, settled_tasks: 5, billable_tokens: 31000 },
        { ...sublight, settled_tasks: 0 },
        substd,
      ],
    },
  };
  expect(buildmix(stddash.usage)).toMatchObject({
    offload: { billable: 0, wasted: 9999 },
    lightcompare: {
      extlabel: "Light",
      sublabel: "Sub Standard",
      extbillable: 6200,
      subbillable: 158000,
      ratio: 158000 / 6200,
    },
  });
  expect(render(Trackmix, { props: { dashboard: stddash } }).body).toContain(
    "Light 6.2K/task vs Sub Standard 158K/task · 25.5x leaner",
  );

  const fallbackdash = {
    ...base,
    usage: {
      ...base.usage,
      by_lane: undefined,
      by_lane_tier: undefined,
      by_provider: undefined,
      by_harness: [
        { key: "codex", label: "codex", turns: 3, usage, duration_ms: 9000 },
        { key: "pi", label: "pi", turns: 2, usage, duration_ms: 4000 },
      ],
    },
  };
  const fallbackmix = buildmix(fallbackdash.usage);
  expect(fallbackmix).toMatchObject({ fallback: true, lightcompare: null });
  expect(fallbackmix.lanes.map((row) => row.key)).toEqual(["subscription", "external_api"]);
  const fallbackhtml = render(Trackmix, { props: { dashboard: fallbackdash } }).body;
  expect(fallbackhtml).toContain("Harness fallback");
  expect(fallbackhtml).not.toContain("External Providers Attribution");

  const src = readFileSync("src/views/Groupdash.svelte", "utf8");
  expect(src).toContain("let groupid = $derived(detail.group.id);");
  expect(src).toContain("const target = groupid;");
  expect(src).not.toContain("const target = detail.group.id;");
});
it("hides empty stalled_groups and renders stalled alerts on Governance", () => {
  const data = fixture();
  const base = demodashboard(data);
  const props = { data, tab: "governance" as const, refresh: vi.fn(), opengroup: vi.fn() };
  expect(render(Dashboard, { props: { ...props, dashboard: base } }).body).not.toContain("Stalled Ephemeral Groups");
  const g1 = { group_id: "g1", group_title: "CI", reason: "silent_stall", idle_mins: 95, fingerprint: "f1" };
  const d = { ...base, stalled_groups: [{ ...g1, last_leader_seq: 42, excerpt: "Stuck" }] };
  expect(render(Dashboard, { props: { ...props, dashboard: d } }).body).toMatch(/Silent Stall.*1h 35m.*#42.*Stuck/s);
});
