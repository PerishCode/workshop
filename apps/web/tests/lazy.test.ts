import { render } from "svelte/server";
import { afterEach, expect, it, vi } from "vitest";
import { WorkshopClient, empty, type Groupinspection, type Post, type Turn } from "@workshop/client";
import Channelpanel from "@/channels/Channelpanel.svelte";
import Channels from "@/channels/Channels.svelte";
import { demooverview, demorules } from "@/channels/demo";
import { offloadratio, readroute, shieldedcount, summaryratio, writeroute } from "@/channels/metrics";
import { loadoverview, loadrules, switchcircuit, togglechannel } from "@/channels/service";
import Header from "@/lib/components/Header.svelte";
import { demodashboard, demoharnesses, fixture } from "@/lib/fixture";
import { Store, load, view } from "@/lib/store";
import Dashboard from "@/views/Dashboard.svelte";
import Trackmix from "@/views/group/Trackmix.svelte";
import { parsedashtab, parsegrouptab, readdashtab, readgrouptab, writedashtab, writegrouptab } from "@/window/theme";

afterEach(() => vi.unstubAllGlobals());

const at = "2026-12-18T04:00:00Z";

function maketurn(id: string, agent: string, output: string, started = at): Turn {
  return {
    id,
    group_id: "g1",
    agent_id: agent,
    lease_id: "lease-" + agent,
    template_id: null,
    harness: "codex",
    model: "gpt-6.3-astra",
    state: "completed",
    prompt: "prompt-" + id,
    output,
    tools: [],
    usage: { input: 10, output: 5, cached: 0, total: 15 },
    started_at: started,
    ended_at: started,
    error: null,
  };
}

function makepost(id: string, seq: number): Post {
  return {
    id,
    seq,
    group_id: "g1",
    author_agent_id: null,
    author_label: "Operator",
    body: "body-" + seq,
    mentions: [],
    woke_agent_ids: [],
    material_ids: [],
    created_at: at,
  };
}

it("slims non-active groups during initial load and tracks postwindow for the active group", async () => {
  const data = fixture();
  const harnesses = demoharnesses(data);
  const dashboard = demodashboard(data);
  const daemon = {
    status: "ready",
    version: "0.1.0",
    host: "workshop.perish",
    harnesses: ["codex", "antigravity"],
    event_seq: 9,
  };
  const fetcher = vi
    .fn()
    .mockResolvedValueOnce(Response.json(daemon))
    .mockResolvedValueOnce(Response.json({ groups: data.groups }))
    .mockResolvedValueOnce(Response.json({ templates: data.templates }))
    .mockResolvedValueOnce(Response.json({ providers: data.providers }))
    .mockResolvedValueOnce(Response.json({ harnesses }))
    .mockResolvedValueOnce(Response.json({ dashboard }))
    .mockResolvedValueOnce(Response.json({ hint: data.hint }))
    .mockResolvedValueOnce(Response.json({ preferences: { theme: "system" } }))
    .mockResolvedValueOnce(Response.json({ dashboard }))
    .mockResolvedValueOnce(Response.json({ ...view(data, data.groups[0]), turns: [], posts: [] }))
    .mockResolvedValueOnce(
      Response.json({
        ...view(data, data.groups[1]),
        posts_has_older: true,
        posts_oldest_cursor: 5,
        posts_newest_cursor: 8,
      }),
    );
  vi.stubGlobal("fetch", fetcher);
  const result = await load(new WorkshopClient(), empty(), "audit");
  expect(fetcher.mock.calls.map((call) => call[0])).toEqual([
    "/api/v1/health",
    "/api/v1/groups",
    "/api/v1/templates",
    "/api/v1/providers",
    "/api/v1/harnesses",
    "/api/v1/dashboard",
    "/api/v1/settings/hint",
    "/api/v1/preferences",
    "/api/v1/dashboard?group_id=audit",
    "/api/v1/groups/release?turns_limit=0&posts_limit=0",
    "/api/v1/groups/audit",
    "/api/v1/settings/secretary",
    "/api/v1/interactions?limit=100",
    "/api/v1/charter",
  ]);
  expect(result.data.postwindows.audit).toMatchObject({
    oldest: 5,
    newest: 8,
    hasolder: true,
    hasnewer: false,
    loaded: true,
  });
  expect(result.data.postwindows.release).toBeUndefined();
});

function deferred() {
  let resolve!: (value: Response) => void;
  const promise = new Promise<Response>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

it("loads turns and posts bidirectionally, deduplicates concurrent fetches, and drops stale responses", async () => {
  const live = maketurn("t2", "a1", "rich streaming output", "2026-12-18T04:01:00Z");
  const initial = {
    ...empty(),
    history: [live],
    turns: { "lease-a1": live },
    output: { "lease-a1": live.output },
  };
  const snapshots: number[] = [];
  const store = new Store(initial, new WorkshopClient("https://workshop.perish"), (next) => {
    snapshots.push(next.history.length);
  });

  const hold = deferred();
  const second = deferred();
  const fetcher = vi
    .fn()
    .mockResolvedValueOnce(
      Response.json({
        turns: [{ ...live, output: "short" }],
        has_older: true,
        has_newer: true,
        oldest_cursor: 20,
        newest_cursor: 20,
      }),
    )
    .mockImplementationOnce(() => hold.promise)
    .mockResolvedValueOnce(
      Response.json({
        turns: [maketurn("t3", "a1", "newer", "2026-12-18T04:02:00Z")],
        has_older: true,
        has_newer: false,
        oldest_cursor: 21,
        newest_cursor: 21,
      }),
    )
    .mockResolvedValueOnce(
      Response.json({
        posts: [makepost("p2", 2)],
        has_older: true,
        has_newer: false,
        oldest_cursor: 2,
        newest_cursor: 2,
      }),
    )
    .mockResolvedValueOnce(
      Response.json({
        posts: [makepost("p1", 1), makepost("p2", 2)],
        has_older: false,
        has_newer: true,
        oldest_cursor: 1,
        newest_cursor: 2,
      }),
    )
    .mockImplementationOnce(() => second.promise);
  vi.stubGlobal("fetch", fetcher);

  store.select("g1", "a1");
  expect(await store.loadturns("g1", "a1")).toBe(true);
  expect(store.data.history[0].output).toBe("rich streaming output");
  expect(store.data.turnwindows.a1).toMatchObject({ oldest: 20, newest: 20, hasolder: true, hasnewer: true });

  const first = store.loadolderturns("g1", "a1");
  const duplicate = store.loadolderturns("g1", "a1");
  expect(await duplicate).toBe(false);
  expect(fetcher).toHaveBeenCalledTimes(2);
  hold.resolve(
    Response.json({
      turns: [maketurn("t1", "a1", "older", "2026-12-18T04:00:00Z")],
      has_older: false,
      has_newer: true,
      oldest_cursor: 10,
      newest_cursor: 10,
    }),
  );
  expect(await first).toBe(true);
  expect(store.data.history.map((row) => row.id)).toEqual(["t1", "t2"]);
  expect(store.data.turnwindows.a1).toMatchObject({ oldest: 10, newest: 20, hasolder: false, hasnewer: true });

  expect(await store.loadnewerturns("g1", "a1")).toBe(true);
  expect(store.data.history.map((row) => row.id)).toEqual(["t1", "t2", "t3"]);
  expect(store.data.turnwindows.a1).toMatchObject({ oldest: 10, newest: 21, hasolder: false, hasnewer: false });
  expect(snapshots.length).toBeGreaterThan(0);

  expect(await store.loadposts("g1")).toBe(true);
  expect(await store.loadolderposts("g1")).toBe(true);
  expect(store.data.posts.map((row) => row.seq)).toEqual([1, 2]);
  expect(store.data.postwindows.g1).toMatchObject({ oldest: 1, newest: 2, hasolder: false, hasnewer: false });

  store.select("g1", "a2");
  const stale = store.loadturns("g1", "a2");
  const signal = fetcher.mock.calls.at(-1)?.[1]?.signal as AbortSignal | undefined;
  store.select("g2", "a3");
  expect(signal?.aborted).toBe(true);
  second.resolve(
    Response.json({
      turns: [maketurn("stale", "a2", "ignore")],
      has_older: false,
      has_newer: false,
      oldest_cursor: 1,
      newest_cursor: 1,
    }),
  );
  expect(await stale).toBe(false);
  expect(store.data.history.some((row) => row.id === "stale")).toBe(false);
  expect(store.data.turnwindows.a2?.loadingolder).toBe(false);
});

it("renders Dashboard Channelpanel, standalone Channels view, 3-link Header, and funnel ratios", () => {
  const overview = demooverview("24h");
  const bot = overview.channels[0];
  expect(shieldedcount(bot.funnel)).toBe(112);
  expect(offloadratio(bot.funnel)).toBeCloseTo(112 / 140, 5);
  expect(offloadratio({ ...bot.funnel, ingress_total: 0 })).toBe(0);
  expect(summaryratio(overview.summary)).toBeCloseTo(194 / 230, 5);
  expect(readroute("#/channels")).toEqual({ surface: "channels", group: "", agent: "" });
  expect(writeroute({ surface: "channels", group: "", agent: "" })).toBe("#/channels");
  expect(readroute("#/dashboard/telemetry")).toEqual({ surface: "dashboard", tab: "telemetry", group: "", agent: "" });
  expect(writeroute({ surface: "dashboard", tab: "telemetry", group: "", agent: "" })).toBe("#/dashboard/telemetry");
  expect(writeroute({ surface: "dashboard", tab: "overview", group: "", agent: "" })).toBe("#/dashboard");

  const head = render(Header, {
    props: { status: "Live", busy: false, surface: "channels", tone: "dark", navigate: vi.fn(), refresh: vi.fn() },
  }).body;
  for (const label of ["Workspace", "Dashboard", "Channels"]) expect(head).toContain(label);
  expect(head).toContain('aria-current="page"');

  const data = fixture();
  const dashhtml = render(Dashboard, {
    props: {
      data,
      dashboard: demodashboard(data),
      window: "24h",
      refresh: vi.fn(),
      openchannels: vi.fn(),
    },
  }).body;
  for (const label of ["Bots &amp; Channels", "1 / 2 online", "84% shielded", "Open Channels", "1 unknown", "78K"]) {
    expect(dashhtml).toContain(label);
  }

  const channelshtml = render(Channels, {
    props: {
      initial: overview,
      initialtab: "telemetry",
      initialrules: {
        [overview.channels[0].id]: demorules(overview.channels[0].id),
        [overview.channels[1].id]: demorules(overview.channels[1].id),
      },
    },
  }).body;
  for (const label of [
    "Channels",
    "Feishu Secretary Bot",
    "Feishu Alert Relay",
    "WebSocket heartbeat timeout; retrying backoff",
    "0-Token Static 78",
    "Alert Folded 25",
    "Breaker Blocked 6",
    "Quota Shed 2",
    "Quarantined 1",
    "Woke Turns 28",
    "Quota floor 25%",
    "Open · Kill-Switch",
    "Auto",
    "Open (Kill)",
    "Closed",
    'prefix "/ping"',
    "Static reply: pong",
    "1 unknown",
    "cannot be blindly retried",
    "61K",
    "28 turns",
  ]) {
    expect(channelshtml).toContain(label);
  }
});

it("switches channel circuit mode, toggles pause/resume, and degrades cleanly on HTTP 404", async () => {
  const overview = demooverview("24h");
  const notify = vi.fn();
  const fetcher = vi
    .fn()
    .mockResolvedValueOnce(
      Response.json({
        config: { channel_id: overview.channels[0].id, mode: "open", quota_floor_pct: 35 },
        status: { channel_id: overview.channels[0].id, mode: "open", state: "open" },
      }),
    )
    .mockResolvedValueOnce(Response.json({ channel: { id: overview.channels[0].id, status: "paused" } }))
    .mockResolvedValueOnce(Response.json({ channel: { id: overview.channels[0].id, status: "connected" } }))
    .mockResolvedValueOnce(new Response(JSON.stringify({ error: "not found" }), { status: 404 }))
    .mockResolvedValueOnce(new Response(JSON.stringify({ error: "not found" }), { status: 404 }));
  vi.stubGlobal("fetch", fetcher);

  const live = new Store(fixture(), new WorkshopClient("https://workshop.perish"), vi.fn(), notify);
  const tripped = await switchcircuit(live, overview, overview.channels[0].id, "open");
  expect(tripped?.channels[0]).toMatchObject({ circuit_mode: "open", quota_floor_pct: 35 });

  const paused = await togglechannel(live, tripped!, tripped!.channels[0]);
  expect(paused?.channels[0]).toMatchObject({ status: "paused", connected: false });
  expect(paused?.summary.paused_channels).toBe(1);
  expect(paused?.summary.connected_channels).toBe(0);

  const resumed = await togglechannel(live, paused!, paused!.channels[0]);
  expect(resumed?.channels[0]).toMatchObject({ status: "connected", connected: true });
  expect(resumed?.summary.connected_channels).toBe(1);

  const missing = await loadoverview(live, "7d");
  expect(missing.status).toBe("unavailable");
  expect(missing.overview.channels).toEqual([]);

  const missingrules = await loadrules(live, overview.channels[0].id);
  expect(missingrules).toEqual({ rules: [], unavailable: true });

  expect(fetcher.mock.calls.map((call) => [call[0], call[1].method])).toEqual([
    ["https://workshop.perish/api/v1/channels/ch-feishu-secretary/circuit", "PATCH"],
    ["https://workshop.perish/api/v1/channels/ch-feishu-secretary/pause", "POST"],
    ["https://workshop.perish/api/v1/channels/ch-feishu-secretary/resume", "POST"],
    ["https://workshop.perish/api/v1/channels/overview?window=7d", "GET"],
    ["https://workshop.perish/api/v1/channels/ch-feishu-secretary/rules", "GET"],
  ]);

  const panel404 = render(Channelpanel, { props: { unavailable: true, openchannels: vi.fn() } }).body;
  expect(panel404).toContain("Unavailable");
  expect(panel404).toContain("Upgrade workshopd");

  const view404 = render(Channels, { props: { unavailable: true } }).body;
  expect(view404).toContain("Channel telemetry unavailable");
  expect(view404).toContain("HTTP 404");
});

it("switches Global Dashboard 4-tab lazy IA, persists tabs, and mounts each panel on demand", async () => {
  const storage = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => storage.set(key, value),
  });
  expect(readdashtab()).toBe("overview");
  for (const next of ["telemetry", "operations", "governance", "overview"] as const) {
    writedashtab(next);
    expect(readdashtab()).toBe(next);
    expect(parsedashtab(next)).toBe(next);
  }
  expect(parsedashtab("channels")).toBeUndefined();
  expect(parsedashtab("bogus")).toBeUndefined();
  expect(readgrouptab()).toBe("metrics");
  writegrouptab("governance");
  expect(readgrouptab()).toBe("governance");
  expect(parsegrouptab("bad")).toBeUndefined();

  const data = fixture();
  data.groups[0] = { ...data.groups[0], labels: ["resident", "routing:light-canary"] };
  const store = new Store(data);
  await store.updatePreferences({ dashboard_tab: "governance" });
  expect(store.data.preferences?.dashboard_tab).toBe("governance");
  await store.updatePreferences({ group_dashboard_tab: "governance" });
  expect(store.data.preferences).toMatchObject({ dashboard_tab: "governance", group_dashboard_tab: "governance" });

  const cohort = (groups: number, avg: number, billable: number) => ({
    groups,
    settled_tasks: 10,
    first_pass_tasks: 9,
    first_pass_rate: 0.9,
    repair_tasks: 1,
    repair_rate: 0.1,
    avg_duration_ms: 12000,
    avg_billable_per_task: avg,
    billable_tokens: billable,
  });
  const slowturn = {
    turn_id: "t1",
    group_id: "release",
    agent_id: "ada",
    agent_name: "Ada",
    duration_ms: 165000,
    tool_calls: 8,
    started_at: at,
  };
  const streakrow = {
    turn_id: "t2",
    group_id: "release",
    agent_id: "ada",
    tool_calls: 9,
    read_calls: 6,
    duration_ms: 42000,
    started_at: at,
  };
  const tieralert = {
    kind: "heavy_worker_in_canary",
    group_id: "release",
    group_title: "Release readiness",
    agent_id: "lin",
    agent_name: "Lin",
    detail: "Avoid heavy worker in canary group",
  };
  const richdash = {
    ...demodashboard(data),
    human_turn_latency: {
      sample_count: 4,
      p50_ms: 15000,
      p90_ms: 140000,
      max_ms: 165000,
      threshold_ms: 120000,
      slow_count: 1,
      slow_turns: [slowturn],
    },
    leader_tool_streak_alerts: { tool_budget: 6, over_budget_turns: 1, read_heavy_turns: 1, recent: [streakrow] },
    canary_comparison: { canary: cohort(2, 4000, 40000), control: cohort(3, 12000, 144000) },
    tier_overprovisioning_alerts: [tieralert],
  };

  const overview = render(Dashboard, {
    props: { store, data: store.data, dashboard: richdash, tab: "overview", openchannels: vi.fn(), refresh: vi.fn() },
  }).body;
  for (const label of "Overview|Telemetry|Operations|Governance|Bots &amp; Channels|Open Channels|Key Decisions Radar|Self-Scheduled Wake Alarms|Friction &amp; Anomaly Callouts".split(
    "|",
  )) {
    expect(overview).toContain(label);
  }
  expect(overview).not.toContain(">Channels<");
  expect(overview).not.toContain("data-chart");
  expect(overview).not.toContain("Workshop Charter");
  expect(overview).not.toContain("Global Active Tasks");

  const tel = render(Dashboard, {
    props: { store, data: store.data, dashboard: richdash, tab: "telemetry", refresh: vi.fn() },
  }).body;
  for (const label of "Token Usage Mix|data-chart|Tier Overprovisioning Alerts|heavy_worker_in_canary|Usage by Role".split(
    "|",
  )) {
    expect(tel).toContain(label);
  }
  expect(tel).not.toContain("Canary vs Control");
  expect(tel).not.toContain("Workshop Charter");

  const inspection: Groupinspection = {
    id: "insp-1",
    group_id: "release",
    trigger: "periodic",
    status: "completed",
    summary: "No blindspots detected",
    started_at: at,
    ended_at: at,
  };
  const opsprops = { store, data: store.data, dashboard: richdash, tab: "operations" as const, refresh: vi.fn() };
  const ops = render(Dashboard, {
    props: { ...opsprops, initialinspections: [inspection], opengroup: vi.fn() },
  }).body;
  for (const label of "Global Active Tasks|Secretary Queued Dispatches|Resident Blindspot Inspections|Resident Groups (1)|No blindspots detected|Human Turn Latency|Leader Tool Streak Alerts|Inspect".split(
    "|",
  )) {
    expect(ops).toContain(label);
  }
  expect(ops).not.toContain("Workshop Charter");
  expect(ops).not.toContain("data-chart");

  const ops404 = render(Dashboard, { props: { ...opsprops, inspectionsunavailable: true } }).body;
  expect(ops404).toContain("HTTP 404");

  const gov = render(Dashboard, {
    props: {
      store,
      data: store.data,
      dashboard: richdash,
      openharnesses: vi.fn(),
      opentemplates: vi.fn(),
      refresh: vi.fn(),
    },
  }).body;
  for (const label of ["Workshop Charter", "Harnesses", "Templates", "1 light-canary"]) expect(gov).toContain(label);
  expect(gov).not.toContain("Global Active Tasks");
  const clean = render(Trackmix, {
    props: { dashboard: { ...demodashboard(data), tier_overprovisioning_alerts: [] } },
  }).body;
  expect(clean).not.toContain("Canary vs Control");
  expect(clean).not.toContain("Tier Overprovisioning Alerts");
});
