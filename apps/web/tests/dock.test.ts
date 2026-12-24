import { readFileSync } from "node:fs";
import { render } from "svelte/server";
import { expect, it, vi } from "vitest";
import type { Interaction, Quotasnapshot } from "@workshop/client";
import Dockbar, { again, nextpane, settle } from "@/dock/Dockbar.svelte";
import Interactpane from "@/dock/Interactpane.svelte";
import Progresspane from "@/dock/Progresspane.svelte";
import Quotapane from "@/dock/Quotapane.svelte";
import * as h from "@/dock/helpers";
import { defer } from "@/dock/decide";
import { demointeractions } from "@/dock/demo";
import { billable, uncached, windows } from "@/window/kpi";
import Taskcard from "@/lib/components/Taskcard.svelte";
import Dashboard from "@/views/Dashboard.svelte";
import { Store, view } from "@/lib/store";
import { formathash, parsehash } from "@/lib/route";
import { demodashboard, demoquota } from "@/lib/fixture";

function panel() {
  const store = new Store();
  const data = store.data;
  return { store, data, detail: view(data, data.groups[0]) };
}
const has = (text: string, items: string[]) => items.forEach((item) => expect(text).toContain(item));
const src = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

it("colours quota by remaining percentage thresholds", () => {
  expect([7, 14.9, 15, 29, 30, 98].map(h.quotatone)).toEqual(["danger", "danger", "warn", "warn", "ok", "ok"]);
});

it("filters Antigravity Claude/3p quota buckets and shows only active 3-track pools with brand icons", () => {
  const agy = [
    { id: "gemini-weekly", label: "Gemini · Weekly", window: "weekly", remaining_pct: 5, used_pct: 95 },
    { id: "gemini-5h", label: "Gemini · 5h", window: "5h", remaining_pct: 87, used_pct: 13 },
    { id: "3p-weekly", label: "Claude/GPT · Weekly", window: "weekly", remaining_pct: 78, used_pct: 22 },
    { id: "3p-5h", label: "Claude/GPT · 5h", window: "5h", remaining_pct: 60, used_pct: 40 },
    { id: "claude-pro", label: "Claude · Weekly", window: "weekly", remaining_pct: 91, used_pct: 9 },
  ];
  const codex = [
    { id: "codex-primary", label: "Codex · 7d", window: "7d", remaining_pct: 8, used_pct: 92 },
    { id: "codex-secondary", label: "Codex · 5h", window: "5h", remaining_pct: 4, used_pct: 96 },
  ];
  const pi = [{ id: "pi-weekly", label: "Lathe · Weekly", window: "weekly", remaining_pct: 52, used_pct: 48 }];
  const live: Quotasnapshot = {
    refreshing: false,
    providers: [
      { id: "antigravity", label: "Antigravity", status: "ok", updated_at: "2026-12-19T06:00:00Z", buckets: agy },
      { id: "codex", label: "Codex", status: "ok", updated_at: "2026-12-19T06:00:00Z", buckets: codex },
      { id: "pi", label: "Lathe", status: "ok", updated_at: "2026-12-19T06:00:00Z", buckets: pi },
    ],
  };
  expect([agy[0], agy[2], agy[3], agy[4]].map((row) => h.visiblebucket(live.providers[0], row))).toEqual([
    true,
    false,
    false,
    false,
  ]);
  expect(h.filterquota(live).providers[0].buckets.map((row) => row.id)).toEqual(["gemini-weekly", "gemini-5h"]);

  const picked = h.pills(live);
  expect(picked.map((row) => row.label + " " + row.pct + "%")).toEqual(["Gemini 5%", "Codex 8%", "Lathe 52%"]);
  expect(picked.map((row) => row.aria)).toEqual([
    "Gemini weekly 5% · 5h 87%",
    "Codex weekly 8% · 5h 4%",
    "Lathe weekly 52%",
  ]);
  expect(picked.map((row) => row.icon)).toEqual(["gemini", "codex", "pi"]);
  expect(picked[0].tone).toBe("danger");
  expect(live.providers.map(h.providericon)).toEqual(["gemini", "codex", "pi"]);
  expect(h.bucketlabel(live.providers[0], agy[1])).toBe("Gemini 5h");
  expect(h.bucketlabel(live.providers[1], codex[0])).toBe("Codex weekly");
  const bad = { id: "x", label: "X", status: "error" as const, buckets: [], error: "boom", updated_at: "t" };
  expect(h.pills({ refreshing: false, providers: [bad] })).toEqual([]);
  expect(h.pills({ providers: [], refreshing: false })).toEqual([]);
});

it("keeps rendering quota pills and pane meters when a provider is stale with cached buckets", () => {
  const buckets = [
    { id: "gemini-weekly", label: "Gemini · Weekly", window: "weekly", remaining_pct: 64, used_pct: 36 },
    { id: "3p-weekly", label: "Claude/GPT · Weekly", window: "weekly", remaining_pct: 80, used_pct: 20 },
  ];
  const provider = {
    id: "antigravity",
    label: "Antigravity",
    status: "stale" as const,
    plan: "Pro",
    error: "probe timeout (15s)",
    updated_at: "2026-12-19T05:55:00Z",
    buckets,
  };
  const stale: Quotasnapshot = { refreshing: false, refreshed_at: "2026-12-19T06:00:00Z", providers: [provider] };
  const picked = h.pills(stale);
  expect(picked).toHaveLength(1);
  expect(picked[0]).toMatchObject({
    provider: "antigravity",
    icon: "gemini",
    label: "Gemini",
    aria: "Gemini weekly 64% (stale)",
    pct: 64,
    tone: "ok",
    stale: true,
    error: "probe timeout (15s)",
  });
  const html = render(Quotapane, { props: { quota: stale, refresh: vi.fn() } }).body;
  for (const text of ["Gemini weekly", "stale", "probe timeout (15s)"]) expect(html).toContain(text);
  expect(html).not.toMatch(/claude/i);
});

it("keeps sub-pool names on weekly pills, retains 5h suffix on fallback, and guards label collisions", () => {
  const stamp = "2026-12-19T06:00:00Z";
  const agyshort = [{ id: "gemini-5h", label: "Gemini · 5h", window: "5h", remaining_pct: 42, used_pct: 58 }];
  const codexpro = [
    { id: "codex-pro", label: "Codex Pro · Weekly", window: "weekly", remaining_pct: 70, used_pct: 30 },
  ];
  const shortonly: Quotasnapshot = {
    refreshing: false,
    providers: [
      { id: "antigravity", label: "Antigravity", status: "ok", updated_at: stamp, buckets: agyshort },
      { id: "codex", label: "Codex", status: "ok", updated_at: stamp, buckets: codexpro },
    ],
  };
  const basepicks = h.pills(shortonly);
  expect(basepicks.map((row) => row.label + " " + row.pct + "%")).toEqual(["Gemini · 5h 42%", "Codex pro 70%"]);
  expect(basepicks.map((row) => row.aria)).toEqual(["Gemini 5h 42%", "Codex pro weekly 70%"]);
  expect(h.pilllabel(shortonly.providers[1], shortonly.providers[1].buckets[0])).toBe("Codex pro");

  const twowins = [
    { id: "gem-7d", label: "Gemini · 7d", window: "7d", remaining_pct: 20, used_pct: 80 },
    { id: "gem-wk", label: "Gemini · Weekly", window: "weekly", remaining_pct: 30, used_pct: 70 },
  ];
  const colliding: Quotasnapshot = {
    refreshing: false,
    providers: [{ id: "antigravity", label: "Antigravity", status: "ok", updated_at: stamp, buckets: twowins }],
  };
  expect(h.pills(colliding).map((row) => row.label)).toEqual(["Gemini · 7d", "Gemini · weekly"]);

  const samewins = [
    { id: "poola", label: "Gemini · Weekly", window: "weekly", remaining_pct: 15, used_pct: 85 },
    { id: "poolb", label: "Gemini · Weekly", window: "weekly", remaining_pct: 45, used_pct: 55 },
  ];
  const identical: Quotasnapshot = {
    refreshing: false,
    providers: [{ id: "antigravity", label: "Antigravity", status: "ok", updated_at: stamp, buckets: samewins }],
  };
  expect(h.pills(identical).map((row) => row.label)).toEqual(["Gemini · poola", "Gemini · poolb"]);
});

it("formats reset countdowns", () => {
  const now = Date.parse("2026-12-17T10:00:00Z");
  expect(
    [null, "2026-12-17T09:00:00Z", "2026-12-17T10:30:00Z", "2026-12-17T13:15:00Z", "2026-12-19T12:00:00Z"].map((t) =>
      h.resetlabel(t, now),
    ),
  ).toEqual(["", "resetting now", "resets in 30m", "resets in 3h 15m", "resets in 2d 2h"]);
});

it("derives phase and progress for legacy and fine-grained tasks", () => {
  const { detail } = panel();
  const [first, second] = detail.tasks;
  expect(h.phaseof({ ...first, phase: undefined, status: "submitted" })).toBe("review");
  expect(h.phaseof({ ...first, phase: "verifying" })).toBe("verifying");
  expect(h.progressof({ ...first, progress: 140 })).toBe(100);
  expect(
    h.progressof({
      ...second,
      progress: null,
      steps: [
        { id: "a", label: "A", status: "done" },
        { id: "b", label: "B", status: "doing" },
      ],
    }),
  ).toBe(50);
  const rows = h.livetasks(detail.tasks, [detail.group]);
  expect(rows.every((row) => row.group.id === detail.group.id)).toBe(true);
});

it("renders the collapsed dock with group progress and quota pills without warnings", () => {
  const { store, detail } = panel();
  const html = render(Dockbar, { props: { store, detail, openagent: vi.fn() } }).body;
  has(html, ["Progress and quota", detail.group.title, "active", 'aria-expanded="false"']);
  expect(render(Dockbar, { props: { store, detail: { ...detail, tasks: [] } } }).body).toContain("Idle");
});

it("renders the expanded dock progress hierarchy and quota breakdown without Antigravity Claude buckets", () => {
  const { detail } = panel();
  has(render(Progresspane, { props: { detail, openagent: vi.fn() } }).body, ["Progress", "working"]);
  const quota = render(Quotapane, { props: { quota: demoquota(), refresh: vi.fn() } }).body;
  has(quota, ["Antigravity", "Codex", "Gemini weekly", "Codex weekly", "Codex 5h", "Refresh"]);
  expect(quota).not.toMatch(/claude/i);
  expect(quota).not.toContain("53.6k credits");
  expect(render(Quotapane, { props: { quota: { providers: [], refreshing: false } } }).body).not.toContain("danger");
});

it("returns demo quota offline and fails silently against old daemons", async () => {
  expect((await new Store().quota()).providers.length).toBeGreaterThan(0);
  const boom = async () => Promise.reject(new Error("fail"));
  const live = new Store(undefined, { getQuota: boom, refreshQuota: boom } as never);
  expect(await live.quota()).toEqual({ providers: [], refreshing: false });
  expect(await live.quota(true)).toEqual({ providers: [], refreshing: false });
});

it("surfaces billable and uncached usage with a derived fallback", () => {
  const { data } = panel();
  const usage = demodashboard(data).usage;
  const input = usage.total.input - usage.total.cached;
  expect(uncached({ ...usage, uncached_input: undefined })).toBe(Math.max(0, input));
  expect(billable({ ...usage, billable_tokens: undefined, uncached_input: undefined })).toBe(
    Math.max(0, input) + usage.total.output,
  );
  expect(billable({ ...usage, billable_tokens: 42 })).toBe(42);
  expect(windows.map((row) => row.label)).toEqual(["1h", "6h", "24h", "7d", "All"]);
});

it("renders the dashboard window selector, billable kpis and global active tasks", () => {
  const { data } = panel();
  const overview = render(Dashboard, {
    props: { data, dashboard: demodashboard(data), refresh: vi.fn(), openagent: vi.fn() },
  }).body;
  const wanted =
    "1h|6h|24h|7d|Time window|Internal Alerts &amp; Deputy Triage|Workstreams|Decisions|Queued &amp; Timers|Telemetry|Bots &amp; Channels".split(
      "|",
    );
  has(overview, wanted);
  expect(overview).not.toContain("Global Active Tasks");
  expect(overview).not.toContain("data-chart");
  const ops = render(Dashboard, {
    props: { data, dashboard: demodashboard(data), tab: "operations", refresh: vi.fn(), openagent: vi.fn() },
  }).body;
  expect(ops).toContain("Global Active Tasks");
});

it("renders task phase, progress and step checklist on the task card", () => {
  const { store, detail } = panel();
  const task = detail.tasks.find((row) => row.steps?.length)!;
  const html = render(Taskcard, { props: { store, detail, task } }).body;
  expect(html).toContain(task.phase ?? "working");
  expect(html).toContain("Progress");
  expect(html).toContain(task.steps![0].label);
});

it("mounts the dock globally and drops the store key that tore down the group view", () => {
  const app = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
  expect(app).toContain("<Dockbar");
  expect(app).not.toContain("{#key store}");
  expect(app).toContain("{#key detail.group.id}");
});

it("never keeps demo quota once a live store reports an empty warming snapshot", async () => {
  const warming: Quotasnapshot = { providers: [], refreshing: true };
  const fresh = new Store(undefined, { getQuota: async () => ({ quota: warming }) } as never);
  const empty = await fresh.quota();
  expect(empty).toEqual(warming);
  expect(settle({ providers: [], refreshing: false }, empty)).toBe(empty);
  expect(h.pills(empty)).toEqual([]);
  const live: Quotasnapshot = {
    refreshing: false,
    providers: [
      {
        id: "codex",
        label: "Codex",
        status: "ok",
        updated_at: "2026-12-19T06:00:00Z",
        buckets: [{ id: "5h", label: "Codex 5h", window: "5h", remaining_pct: 42, used_pct: 58 }],
      },
    ],
  };
  expect(settle(empty, live)).toBe(live);
  expect(h.pills(live).map((row) => row.label + " " + row.pct + "%")).toEqual(["Codex · 5h 42%"]);
  expect(JSON.stringify(live)).not.toMatch(/"remaining_pct":(7|10|64|98)\b/);
});

it("retries quickly only for live stores that are still warming up", () => {
  const warming: Quotasnapshot = { providers: [], refreshing: true };
  expect(again(true, warming, 0)).toBe(true);
  expect(again(true, warming, 4)).toBe(true);
  expect(again(true, warming, 5)).toBe(false);
  expect(again(false, warming, 0)).toBe(false);
  expect(again(true, { providers: [], refreshing: false }, 0)).toBe(false);
  expect(again(true, demoquota(), 0)).toBe(false);
});

const base = demointeractions()[0];

function row(
  id: string,
  priority: Interaction["priority"],
  expires: string,
  status: Interaction["status"] = "pending",
) {
  return { ...base, id, priority, expires_at: expires, status };
}

it("orders pending operator decisions by priority then expiry", () => {
  const list = h.pendingdecisions([
    row("a", "normal", "2026-12-19T10:00:00Z"),
    row("b", "critical", "2026-12-19T12:00:00Z"),
    row("c", "high", "2026-12-19T09:00:00Z"),
    row("d", "high", "2026-12-19T08:00:00Z", "held"),
    row("e", "critical", "2026-12-19T07:00:00Z", "resolved"),
    { ...row("f", "critical", "2026-12-19T07:00:00Z"), target: "leader" },
  ]);
  expect(list.map((item) => item.id)).toEqual(["b", "d", "c", "a"]);
});

it("formats countdowns with the timeout policy hint", () => {
  const now = Date.parse("2026-12-19T10:00:00Z");
  expect(h.countdown("2026-12-19T10:09:42Z", now, "adopt_default")).toBe("9m 42s · adopts default");
  expect(h.countdown("2026-12-19T10:03:10Z", now, "escalate")).toBe("3m 10s · escalates");
  expect(h.countdown("2026-12-19T10:02:00Z", now, "hold")).toBe("2m 00s · holds until human");
  expect(h.countdown("2026-12-19T09:59:00Z", now, "expire")).toBe("expired");
  expect(h.countdown("2026-12-19T09:59:00Z", now, "hold")).toBe("holds until human");
});

it("extracts schema defaults and group breadcrumbs", () => {
  expect(h.schemadefault(base.schema)).toEqual({ provider: "anthropic" });
  expect(h.schemadefault({ type: "object", properties: { key: { type: "string" } }, required: ["key"] })).toEqual({});
  const store = new Store();
  const child = { ...store.data.groups[1], id: "child", parent_group_id: store.data.groups[0].id };
  const groups = [...store.data.groups, child];
  expect(h.grouppath(groups, "child")).toBe(store.data.groups[0].title + " / " + child.title);
});

it("resolves demo decisions locally and redacts secrets", async () => {
  const store = new Store();
  const id = base.id;
  expect(store.data.interactions.some((item) => item.id === id)).toBe(true);
  await store.resolveinteraction(id, { provider: "openai", api_key: "sk-secret" });
  const done = store.data.interactions.find((item) => item.id === id);
  expect(done?.status).toBe("resolved");
  expect(done?.redacted_payload).toEqual({ provider: "openai", api_key: "[REDACTED]" });
});

it("decouples Decision and Status/Quota into 1-click mutually exclusive popovers without Segment tabs", () => {
  const store = new Store();
  const props = {
    store,
    detail: view(store.data, store.data.groups[0]),
    interactions: store.data.interactions,
    groups: store.data.groups,
  };
  const collapsed = render(Dockbar, { props }).body;
  expect(collapsed).toMatch(/1 decision · \d+m/);
  for (const text of ['role="tablist"', 'aria-label="Expand Progress and quota"'])
    expect(collapsed).not.toContain(text);
  const nodecisions = render(Dockbar, { props: { ...props, interactions: [] } }).body;
  for (const text of ["decision", 'role="tablist"']) expect(nodecisions).not.toContain(text);
  const decopen = render(Dockbar, { props: { ...props, open: true, pane: "decisions" } }).body;
  expect(decopen).toContain("Onboard a model provider");
  for (const text of ['role="tablist"', "Subscription Quota"]) expect(decopen).not.toContain(text);
  const statusopen = render(Dockbar, { props: { ...props, open: true, pane: "status" } }).body;
  for (const text of ["Subscription Quota", "Progress"]) expect(statusopen).toContain(text);
  for (const text of ["Onboard a model provider", 'role="tablist"']) expect(statusopen).not.toContain(text);
  expect([
    nextpane(null, "decisions", 1),
    nextpane("decisions", "decisions", 1),
    nextpane("decisions", "status", 1),
    nextpane("status", "decisions", 1),
    nextpane("status", "status", 1),
    nextpane(null, "decisions", 0),
  ]).toEqual(["decisions", null, "status", "decisions", null, null]);
  const docksrc = readFileSync(new URL("../src/dock/Dockbar.svelte", import.meta.url), "utf8");
  expect(docksrc).not.toContain("<Segment");
  for (const text of ["toggle={false}", "decisions.length === 0", "telemetryscope("]) expect(docksrc).toContain(text);
  const app = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
  for (const text of ["settelemetry(", "postTelemetry(", "telemetryscope("]) expect(app).toContain(text);
});

it("renders external API providers in Quotapane with host, wire_api, key hint, and blind test action", async () => {
  const store = new Store();
  const providers = [
    ...store.data.providers,
    {
      id: "prv-ds",
      name: "deepseek",
      harness: "pi" as const,
      base_url: "https://api.teamorouter.cn/v1",
      wire_api: "chat" as const,
      has_api_key: true,
      api_key_hint: "sk-…89ab",
      created_at: "2026-12-17T10:30:00Z",
      updated_at: "2026-12-17T10:30:00Z",
    },
  ];
  expect(h.providerhost("https://api.teamorouter.ai/v1")).toBe("api.teamorouter.ai");
  expect(h.providerhost("https://api.teamorouter.cn/v1")).toBe("api.teamorouter.cn");
  const probe = await store.testprovider(store.data.providers[0].id);
  expect(probe.ok).toBe(true);
  expect(h.probelabel(probe)).toBe("ok 200 · 142ms");
  expect(h.probelabel(h.failedprobe(providers[1], new Error("timeout")))).toBe("error · 0ms");

  const html = render(Quotapane, { props: { quota: demoquota(), providers, testprovider: vi.fn() } }).body;
  for (const text of ["External API Providers", "OpenRouter", "openrouter.ai", "responses", "Key sk-…demo"]) {
    expect(html).toContain(text);
  }
  for (const text of ["deepseek", "api.teamorouter.cn", "chat", "Key sk-…89ab", "Test"]) expect(html).toContain(text);
  expect(render(Quotapane, { props: { quota: demoquota() } }).body).not.toContain("External API Providers");
});

it("hydrates decision provenance, task title, secretary note, entity chips and group jump wiring", () => {
  const store = new Store();
  const root = store.data.groups[0];
  const scope = "唯一管辖 workshop 控制面与 Web 迭代。";
  const child = {
    ...store.data.groups[1],
    id: "grp-sub",
    title: "Workshop 自举迭代",
    parent_group_id: root.id,
    scope: scope + "第二句不进入摘要。",
  };
  const task = { ...store.data.tasks[0], id: "tsk-p52", group_id: child.id, title: "P-52 交互卡增强" };
  const uuid = "01a297f3-1234-7000-8000-abcdef012345";
  const card: Interaction = {
    ...base,
    id: "int-p52",
    source_group_id: child.id,
    task_id: task.id,
    route: "escalate",
    title: "放行 PLAT-8148",
    note: "秘书处复核：PR core/engine#2397 与 material: " + uuid + " 已核验",
    facts: ["【高危】生产迁移阻塞", "【已验绿】`pnpm guard` 通过"],
  };
  expect(h.scopesummary(child.scope)).toBe(scope);
  expect(h.pendingdecisions([card, { ...card, id: "int-h", target: "hanyuanxi#human" }]).length).toBe(2);
  expect([
    h.routelabel({ route: "direct", target: "hanyuanxi#human", note: null }),
    h.routelabel({ route: "escalate", target: "operator", note: null }),
  ]).toEqual([
    { label: "直通", reviewed: false },
    { label: "逐级上升", reviewed: false },
  ]);
  expect(h.provenanceof(card, [root, child], [task])).toEqual({
    group: child.title,
    groupid: child.id,
    path: root.title + " / " + child.title,
    scope,
    route: "逐级上升 · 秘书处已复核",
    reviewed: true,
    task: task.title,
  });
  const html = render(Interactpane, {
    props: { store, items: [card], groups: [root, child], tasks: [task], now: Date.now(), opengroup: vi.fn() },
  }).body;
  has(html, [
    '<button type="button" class="group',
    child.title,
    "↗",
    scope,
    "逐级上升 · 秘书处已复核",
    task.title,
    "PLAT-8148",
    "core/engine#2397",
    "mat · 01a297f3",
    "秘书处复核",
    'data-tone="danger">高危<',
    'data-tone="ok">已验绿<',
  ]);
  expect(html).toMatch(/<code[^>]*>pnpm guard<\/code>/);
  has(src("../src/dock/Dockbar.svelte"), ["function jumpgroup(", "closepane();"]);
  expect(src("../src/App.svelte")).toContain("opengroup={choose}");
  expect(html).toContain(`href="#/groups/${encodeURIComponent(child.id)}/materials/${uuid}"`);
  expect(parsehash("#/groups/g1/materials/m1")).toEqual({ surface: "group", group: "g1", agent: "", material: "m1" });
  expect(formathash({ surface: "group", group: "g1", agent: "", material: "m1" })).toBe("#/groups/g1/materials/m1");
});

it("defers a decision to the leader session, clears pending queue and wires material preview", async () => {
  const target = { group_id: "grp-lead", agent_id: "agt-lead" };
  const reply = { interaction: { ...base, id: base.id, status: "deferred_to_session" }, jump_target: target };
  const api = { deferInteraction: vi.fn().mockResolvedValue(reply) };
  const live = new Store(undefined, api as never);
  expect(await defer(live, base.id, "lets discuss")).toEqual(target);
  expect(api.deferInteraction).toHaveBeenCalledWith(base.id, "lets discuss");
  expect(h.pendingdecisions(live.data.interactions)).toEqual([]);
  expect(live.data.interactions.find((item) => item.id === base.id)?.status).toBe("deferred_to_session");
  const offline = new Store();
  expect((await defer(offline, base.id))?.group_id).toBe(offline.data.groups[0].id);
  expect(h.pendingdecisions(offline.data.interactions)).toEqual([]);
  const summary = { id: "mat-1", name: "summary.md", kind: "report", bytes: 4096 };
  const card: Interaction = {
    ...base,
    id: "int-discuss",
    discuss: true,
    material_id: "mat-1",
    material_summary: summary,
    facts: ["Line ".repeat(40), "short fact"],
  };
  const props = { store: offline, items: [card], groups: offline.data.groups, now: Date.now() };
  const html = render(Interactpane, { props: { ...props, oncontinue: vi.fn(), onmaterial: vi.fn() } }).body;
  has(html, ["summary.md", "report · 4.0 KB", 'data-clamped="true"', "Show more"]);
  expect(html.replace(/<!--.*?-->/g, "")).toMatch(/class="primary[^"]*"[^>]*>\s*↗ Continue in Leader Session</);
  expect(src("../src/lib/components/Materialmodal.svelte")).toContain(".getMaterial(matid, intid)");
  has(src("../src/App.svelte"), ["continueagent", "focuskey", "onmaterial={openmaterial}"]);
  expect(src("../src/views/Agentchat.svelte")).toContain("{focuskey}");
});
