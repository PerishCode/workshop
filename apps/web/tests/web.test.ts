import { readdirSync, readFileSync } from "node:fs";
import { render } from "svelte/server";
import { Batcher } from "@/recorder";
import { afterEach, expect, it, vi } from "vitest";
import { WorkshopClient, empty, type Daemonstatus } from "@workshop/client";
import App from "@/App.svelte";
import {
  active,
  clock,
  digest,
  duration,
  isleader,
  parsetags,
  path,
  percent,
  pulse,
  repo,
  rolelabel,
  systags,
  tokens,
  tone,
  turnms,
  usertags,
} from "@/lib/format";
import Header from "@/lib/components/Header.svelte";
import Materialmodal from "@/lib/components/Materialmodal.svelte";
import Rail from "@/lib/components/Rail.svelte";
import Rebind from "@/lib/components/Rebind.svelte";
import Tags from "@/lib/components/Tags.svelte";
import Create from "@/lib/components/Create.svelte";
import Dashboard from "@/views/Dashboard.svelte";
import Harnesses from "@/views/Harnesses.svelte";
import Templates from "@/views/Templates.svelte";
import Groupchat from "@/views/Groupchat.svelte";
import Agentchat from "@/views/Agentchat.svelte";
import { basename, placeholder, scope } from "@/chat/context";
import { Store, filter, load, options, view } from "@/lib/store";
import { formathash, parsehash } from "@/lib/route";
import { actions, demodashboard, demoharnesses, fixture, transition } from "@/lib/fixture";
afterEach(() => vi.unstubAllGlobals());

function panel() {
  const store = new Store();
  const data = store.data;
  const harnesses = demoharnesses(data);
  const dashboard = demodashboard(data);
  return { store, data, harnesses, dashboard, detail: view(data, data.groups[0]) };
}

it("renders the dark folio workbench, ChatGPT threads and centered material modal", () => {
  const props = panel();
  const select = vi.fn();
  const app = render(App).body;
  expect(app).toContain("Workshop");
  expect(app).toContain('data-tone="dark"');
  expect(app).toContain('data-system="folio"');
  expect(app).not.toContain("Group Inspector");

  const rail = render(Rail, {
    props: { data: props.data, select, create: vi.fn(), inspect: vi.fn() },
  }).body;
  for (const label of ["Groups", "Actions", "Release readiness", "Ada", "leader", "Dependency audit"])
    expect(rail).toContain(label);
  expect(rail).not.toContain("Archive");
  expect(rail).not.toContain("Lin");
  expect(rail).toContain('role="tree"');
  expect(rail).toContain("Filter groups");
  expect(rail).not.toContain("Spawn Agent");

  const dash = render(Dashboard, { props: { data: props.data, dashboard: props.dashboard, refresh: vi.fn() } }).body;
  for (const label of "Dashboard|Internal Alerts &amp; Deputy Triage|Pending Decisions &amp; Core Initiatives|Secretary Desk".split(
    "|",
  ))
    expect(dash).toContain(label);
  expect(dash).not.toContain("data-chart");
  const tel = render(Dashboard, {
    props: { data: props.data, dashboard: props.dashboard, tab: "telemetry", refresh: vi.fn() },
  }).body;
  for (const label of "Token Usage Mix|14.8K|Usage by Harness &amp; Model|Reliability &amp; Harness Success|Usage by Group|Efficiency &amp; Cost Governance|data-dashgrid|data-chart".split(
    "|",
  ))
    expect(tel).toContain(label);
  const ops = render(Dashboard, {
    props: { data: props.data, dashboard: props.dashboard, tab: "operations", refresh: vi.fn() },
  }).body;
  for (const label of "Parallelism &amp; Cycle Split|Delegation &amp; Context Pressure|Reliability &amp; Waste|Operation Streaks".split(
    "|",
  ))
    expect(ops).toContain(label);

  const harnesses = render(Harnesses, { props: { harnesses: props.harnesses, reprobe: vi.fn() } }).body;
  for (const label of ["Agent Harness CLI", "codex", "antigravity", "Available", "gpt-6.3-astra", "gemini-4-neon-high"])
    expect(harnesses).toContain(label);

  const templates = render(Templates, { props: { store: props.store, data: props.data } }).body;
  for (const label of ["Agent Templates", "agy-heavy", "agy-standard", "agy-light", "codex-heavy", "Built-in"])
    expect(templates).toContain(label);

  const groupchat = render(Groupchat, {
    props: {
      store: props.store,
      detail: props.detail,
      inspect: vi.fn(),
      add: vi.fn(),
    },
  }).body;
  for (const label of "Release readiness|Verify cache isolation and ship release|Status|Cache changes are ready for review.|@Lin|Woke Lin|Release checklist v2|Wake on @|Post".split(
    "|",
  ))
    expect(groupchat).toContain(label);
  expect(groupchat).not.toContain("Post &amp; Wake");
  expect(groupchat).not.toContain(">Inspect<");

  const agentchat = render(Agentchat, {
    props: {
      store: props.store,
      detail: props.detail,
      data: props.data,
      agent: props.detail.agents[0],
      inspect: vi.fn(),
      back: vi.fn(),
    },
  }).body;
  for (const label of "Release readiness|Ada|Update the cache key to include the target platform|The cache key now includes the target platform.|2 tools · read, shell|agy-heavy · gemini-4-neon-high|Interrupt|Steer|atlas|Steer Release readiness · Ada…".split(
    "|",
  ))
    expect(agentchat).toContain(label);
  expect(basename("/Users/dev/work/atlas///")).toBe("atlas");
  expect(basename("C:\\work\\workshop\\")).toBe("workshop");
  expect(basename("/")).toBe("");
  expect(scope({ repo_root: "/projects/atlas/", worktree_path: "/wt/a" })).toBe("atlas");
  expect(scope({ repo_root: null, worktree_path: "/wt/cache/" })).toBe("cache");
  expect(scope({ repo_root: null, worktree_path: null, cwd: null })).toBe("");
  expect(scope({ repo_root: "/projects/atlas" })).toBe("atlas");
  expect(placeholder("Release", "Ada")).toBe("Message Release · Ada");
  expect(placeholder("Release", "Ada", true)).toBe("Steer Release · Ada…");
  expect(placeholder("  ", "Ada")).toBe("Message Ada");
  expect(placeholder("Release", null)).toBe("Message Release");
  expect(placeholder(null, null)).toBe("Message…");
  expect(placeholder(null, null, true)).toBe("Steer or clarify the live turn…");
  expect(agentchat).not.toContain(">Rebind<");
  expect(agentchat).not.toContain(">Hide<");
  expect(agentchat).not.toContain(">Inspect<");

  const matmodal = render(Materialmodal, {
    props: { detail: props.detail, id: "brief2" },
  }).body;
  for (const label of ['data-size="lg"', "Release checklist", "v2", "v1", "Attach the integration report", "Close"])
    expect(matmodal).toContain(label);

  const diffdetail = {
    ...props.detail,
    materials: [
      ...props.detail.materials,
      {
        ...props.detail.materials[0],
        id: "diff1",
        name: "Patch diff",
        kind: "diff" as const,
        version: 1,
        content: "+const ok = true;",
      },
    ],
  };
  const diffmodal = render(Materialmodal, {
    props: { detail: diffdetail, id: "diff1" },
  }).body;
  expect(diffmodal).toContain("Patch diff · v1");
  expect(diffmodal).toContain("+const ok = true;");

  const missingmodal = render(Materialmodal, {
    props: { detail: props.detail, id: "unknown-mat" },
  }).body;
  expect(missingmodal).toContain("Material not found");

  const rebind = render(Rebind, {
    props: { store: props.store, agent: props.detail.agents[0], templates: props.data.templates, open: true },
  }).body;
  for (const label of ["Configure Ada", "Template", "agy-heavy", "codex-heavy", "Apply &amp; Restart"])
    expect(rebind).toContain(label);

  const tagmodal = render(Tags, { props: { store: props.store, agent: props.detail.agents[0], open: true } }).body;
  for (const label of ["Tags · Ada", "system:leader (read-only)", "Save Tags"]) expect(tagmodal).toContain(label);

  for (const modal of ["group", "agent"]) {
    const dialog = render(Create, { props: { ...props, select, modal } }).body;
    expect(dialog).toContain(modal === "agent" ? "Template" : "Leader template");
  }
});

it("keeps styles, native elements and foundation packages out of the web source", () => {
  const root = new URL("../src/", import.meta.url);
  for (const name of readdirSync(root, { recursive: true, encoding: "utf8" })) {
    expect(name).not.toMatch(/\.s?css$/);
    if (!/\.(ts|svelte)$/.test(name)) continue;
    const code = readFileSync(new URL(name, root), "utf8");
    expect(code).not.toMatch(/@workshop\/(?!components\b|client\b|chart\b)/);
    if (!name.endsWith(".svelte")) continue;
    const markup = code.replace(/<script[^>]*>[\s\S]*?<\/script>/g, "");
    expect(markup).not.toMatch(/<\/?[a-z]|\bstyle\s*[=:]|\{@html/);
  }
});

it("scopes counts, posts, cursors and supports google-like group queries", () => {
  const data = fixture();
  const archived = { ...data.groups[1], id: "legacy", title: "Legacy archive", status: "archived" as const };
  data.groups.push(archived);
  expect(options("active", "paused")[1]).toEqual({ label: "Paused", value: "paused" });
  expect(filter(data, "")).toEqual([data.groups[0], data.groups[1]]);
  expect(filter(data, "status:archived")).toEqual([archived]);
  expect(filter(data, "is:archived")).toEqual([archived]);
  expect(filter(data, "status:all")).toEqual([data.groups[0], data.groups[1], archived]);
  expect(filter(data, "status:active OR status:archived")).toEqual([data.groups[0], archived]);
  expect(filter(data, " RELEASE ")).toEqual([data.groups[0]]);
  expect(filter(data, '"release readiness"')).toEqual([data.groups[0]]);
  expect(filter(data, "atlas")).toEqual([data.groups[0]]);
  expect(filter(data, "licenses status:paused")).toEqual([data.groups[1]]);
  expect(filter(data, "-status:paused")).toEqual([data.groups[0]]);
  expect(filter(data, "is:running harness:agy model:neon tier:heavy")).toEqual([data.groups[0]]);
  expect(filter(data, "harness:codex tag:verifier agent:lin repo:atlas")).toEqual([data.groups[0]]);
  expect(filter(data, "leader:ada -tag:missing")).toEqual([data.groups[0]]);
  expect(filter(data, "is:empty")).toEqual([data.groups[1]]);
  expect(filter(data, "audit status:completed")).toEqual([]);
  data.posts.push({ ...data.posts[0], seq: 0, id: "earlier" });
  expect(view(data, data.groups[0]).posts.map((row) => row.seq)).toEqual([0, 1]);
  expect(data.posts[0].seq).toBe(1);
  expect(view(data, data.groups[1])).toMatchObject({
    agents: [],
    posts: [],
    cursors: [],
    materials: [],
    tasks: [],
  });
});

it("runs demo actions locally including persisted turn history, stop, ack, tags and templates", async () => {
  const { store, detail } = panel();
  const fetcher = vi.fn();
  vi.stubGlobal("fetch", fetcher);
  const agent = detail.agents[0];
  await store.prompt(agent, "Check this", true);
  expect(store.data.history.some((turn) => JSON.stringify(turn).includes("Check this"))).toBe(true);
  expect(fixture().history.some((turn) => JSON.stringify(turn).includes("Check this"))).toBe(false);
  await store.patch(detail.group, "paused");
  expect(store.data.groups[0].status).toBe("paused");
  await store.rebind(agent, { template_id: "tpl-codex-heavy" });
  expect(store.data.agents[0].template_id).toBe("tpl-codex-heavy");
  expect(store.data.agents[0].harness).toBe("codex");
  expect(store.data.agents[0].model).toBe("gpt-6.3-astra");
  await store.rebind(store.data.agents[0], { model: "gpt-6.2-sol", effort: "low" });
  expect(store.data.agents[0].model).toBe("gpt-6.2-sol");
  await store.tag(store.data.agents[0], ["backend", "release"]);
  expect(store.data.agents[0].tags).toEqual(["system:leader", "backend", "release"]);
  expect(await store.tag(store.data.agents[0], ["system:worker"])).toBe(false);
  expect(store.data.agents[0].tags).toEqual(["system:leader", "backend", "release"]);
  await store.stop(store.data.agents[0]);
  expect(store.data.agents[0].active_lease).toBeNull();
  await store.ack(detail.group.id, "lin", 1);
  expect(store.data.cursors.find((row) => row.agent_id === "lin")?.last_seq).toBe(1);
  await store.saveblueprint({ name: "qa", harness: "codex", model: "gpt-6.3-astra", context: "Check regressions" });
  const created = store.data.templates.find((row) => row.name === "qa");
  expect(created).toBeDefined();
  if (created) await store.removeblueprint(created);
  expect(store.data.templates.find((row) => row.name === "qa")).toBeUndefined();
  expect(fetcher).not.toHaveBeenCalled();

  const notify = vi.fn();
  const live = new Store(fixture(), new WorkshopClient(), vi.fn(), notify);
  fetcher.mockRejectedValue(new Error("offline"));
  expect(await live.prompt(agent, "Test", true)).toBe(false);
  expect(notify).toHaveBeenCalledWith("offline", true);
  expect(live.data).toEqual(fixture());
});

it("follows task transitions and enforces the repair budget", () => {
  const item = fixture().tasks[0];
  const rejected = transition({ ...item, repair_budget: 1 }, "reject");
  const repairing = transition(rejected, "repair");
  expect(repairing.repair_count).toBe(1);
  const submitted = transition(repairing, "submit");
  expect(() => transition(transition(submitted, "reject"), "repair")).toThrow();
  expect(actions(transition(transition(submitted, "verify"), "settle"))).toEqual([]);
  expect(actions(transition(item, "cancel"))).toEqual([]);
  expect(item.repair_count).toBe(0);
});

it("loads daemon, groups, templates, harnesses, dashboard, details and turn history", async () => {
  const data = fixture();
  const harnesses = demoharnesses(data);
  const dashboard = demodashboard(data);
  const daemon: Daemonstatus = {
    status: "ready",
    version: "0.1.0",
    host: "workshop.perish",
    harnesses: ["codex", "antigravity"],
    boot_id: "boot-1",
    pid: 4242,
    started_at: "2026-12-17T10:30:00Z",
    upgrade_available: false,
    binary_changed: false,
    web_changed: false,
    upgrade_state: "idle" as const,
    active_agents: 2,
    busy_agents: 1,
    busy_names: ["Ada"],
    upgrade_error: null,
    event_seq: 120,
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
    .mockResolvedValueOnce(Response.json({ preferences: { theme: "dark" } }))
    .mockResolvedValueOnce(Response.json({ dashboard }));
  for (const row of data.groups) fetcher.mockResolvedValueOnce(Response.json(view(data, row)));
  vi.stubGlobal("fetch", fetcher);
  const result = await load(new WorkshopClient("", undefined, 8000), { ...empty(), seq: 37 });
  expect(fetcher.mock.calls[0][1].signal).toBeInstanceOf(AbortSignal);
  expect(result.data).toMatchObject({ seq: 120, daemon });
  expect(result.data.history).toHaveLength(2);
  expect(result.data.output.build).toContain("target platform");
  expect(fetcher.mock.calls.map((call) => call[0])).toEqual([
    "/api/v1/health",
    "/api/v1/groups",
    "/api/v1/templates",
    "/api/v1/providers",
    "/api/v1/harnesses",
    "/api/v1/dashboard",
    "/api/v1/settings/hint",
    "/api/v1/preferences",
    "/api/v1/dashboard?group_id=release",
    "/api/v1/groups/release",
    "/api/v1/groups/audit?turns_limit=0&posts_limit=0",
    "/api/v1/settings/secretary",
    "/api/v1/interactions?limit=100",
    "/api/v1/charter",
  ]);
  expect(result.data).toMatchObject({
    agents: data.agents,
    groups: data.groups,
    templates: data.templates,
    providers: data.providers,
    preferences: { theme: "dark" },
  });
  expect(result.harnesses).toEqual(harnesses);
  expect(result.dashboard).toEqual(dashboard);
});

it("formats paths, tags, clocks, spans, digests, durations, percentages and states", () => {
  expect(path("/projects/atlas")).toBe("/projects/atlas");
  expect(path("/Users/me/projects/atlas/")).toBe("…/projects/atlas");
  expect(path("C:\\work\\atlas")).toBe("…/work/atlas");
  expect(repo("/Users/me/projects/atlas/")).toBe("atlas");
  expect(digest("0123456789abcdef")).toBe("01234567");
  const sample = new Date("2026-12-17T10:29:18Z");
  const expected = `${String(sample.getHours()).padStart(2, "0")}:${String(sample.getMinutes()).padStart(2, "0")}`;
  expect(clock("2026-12-17T10:29:18Z")).toBe(expected);
  expect(turnms({ started_at: "2026-12-17T10:29:18Z", ended_at: "2026-12-17T10:29:54Z" })).toBe(36000);
  expect([0, 420, 4200, 125000].map(duration)).toEqual(["0s", "420ms", "4.2s", "2m 5s"]);
  expect([0, 0.256, 1].map(percent)).toEqual(["0%", "26%", "100%"]);
  expect(active("streaming")).toBe(true);
  expect(active("completed")).toBe(false);
  expect(pulse("streaming")).toBe(true);
  expect(pulse("queued")).toBe(false);
  expect(isleader({ tags: ["system:leader", "qa"] })).toBe(true);
  expect(isleader({ tags: ["system:worker"] })).toBe(false);
  expect(systags(["system:leader", "qa"])).toEqual(["system:leader"]);
  expect(usertags(["system:leader", "qa"])).toEqual(["qa"]);
  expect(rolelabel({ tags: ["system:leader"] })).toBe("leader");
  expect(rolelabel({ tags: ["system:worker"] })).toBe("worker");
  expect(parsetags("qa, backend qa")).toEqual(["qa", "backend"]);
  expect([0, 998, 10300, 1250000].map(tokens)).toEqual(["0", "998", "10.3K", "1.3M"]);
  expect(["active", "limited", "failed", "queued", "unknown"].map(tone)).toEqual([
    "ok",
    "warn",
    "danger",
    "accent",
    "neutral",
  ]);
  const data = fixture();
  expect(filter(data, "status:other")).toEqual([data.groups[1]]);
});

it("renders header navigation and empty panels for an inactive group", () => {
  const header = render(Header, {
    props: { status: "Live", busy: false, surface: "dashboard", tone: "dark", navigate: vi.fn(), refresh: vi.fn() },
  }).body;
  for (const label of ["Live", "Workspace", "Dashboard", "Channels", "Light", "Settings"])
    expect(header).toContain(label);
  expect(header).toContain('aria-current="page"');
  expect(header).not.toContain("Harnesses");
  expect(header).not.toContain("Templates");
  expect(header).not.toContain("New Group");

  const { store, data } = panel();
  const emptygroup = view(data, data.groups[1]);
  const propset = {
    store,
    detail: emptygroup,
    inspect: vi.fn(),
    add: vi.fn(),
  };
  expect(render(Groupchat, { props: propset }).body).toContain("Start the group thread");
  expect(parsehash("#/groups/g1/agents/a1")).toEqual({ surface: "agent", group: "g1", agent: "a1" });
  expect(formathash({ surface: "agent", group: "g1", agent: "a1" })).toBe("#/groups/g1/agents/a1");
  expect(parsehash("#/groups/g1")).toEqual({ surface: "group", group: "g1", agent: "" });
  expect(parsehash("#/dashboard")).toEqual({ surface: "dashboard", group: "", agent: "" });
  expect(formathash({ surface: "templates", group: "g1", agent: "a1" })).toBe("#/templates");
  expect(parsehash("")).toEqual({ surface: "group", group: "", agent: "" });
});

it("coalesces burst stream events into one frame flush and resets seq on reboot", async () => {
  vi.useFakeTimers();
  const applied: number[] = [];
  const flushes: Array<{ count: number; bytes: number; parsems: number }> = [];
  const batch = new Batcher({
    delay: 16,
    apply: (events) => void applied.push(...events.map((e) => e.seq)),
    onflush: (count, elapsed, stats) => {
      void elapsed;
      flushes.push({ count, bytes: stats.bytes, parsems: stats.parsems });
    },
  });
  const base = {
    group_id: null,
    at: "2026-12-22T09:00:00Z",
    payload: {
      type: "wake_changed" as const,
      data: {
        id: "w",
        group_id: "g",
        agent_id: null,
        wake_at: "",
        note: "",
        status: "cancelled" as const,
        created_at: "",
        fired_at: null,
      },
    },
  };
  batch.push({ ...base, seq: 1 }, 100, 0.5);
  batch.push({ ...base, seq: 2 }, 200, 1.0);
  batch.push({ ...base, seq: 3 }, 300, 1.5);
  expect(applied).toEqual([]);
  vi.advanceTimersByTime(16);
  expect(applied).toEqual([1, 2, 3]);
  expect(flushes).toEqual([{ count: 3, bytes: 600, parsems: 3 }]);
  batch.push({ ...base, seq: 4 });
  batch.clear();
  vi.runAllTimers();
  expect(applied).toEqual([1, 2, 3]);
  vi.useRealTimers();

  const daemon = {
    status: "ready" as const,
    version: "0.1.0",
    host: "h",
    harnesses: [],
    boot_id: "boot-2",
    pid: 2,
    started_at: "",
    upgrade_available: false,
    binary_changed: false,
    web_changed: false,
    upgrade_state: "idle" as const,
    active_agents: 0,
    busy_agents: 0,
    busy_names: [],
    upgrade_error: null,
    event_seq: 5,
  };
  const fetcher = vi.fn(async (url: string) => {
    if (url.endsWith("/health")) return Response.json(daemon);
    if (url.endsWith("/groups")) return Response.json({ groups: [] });
    if (url.endsWith("/templates")) return Response.json({ templates: [] });
    if (url.endsWith("/providers")) return Response.json({ providers: [] });
    if (url.endsWith("/harnesses")) return Response.json({ harnesses: [] });
    if (url.includes("/dashboard"))
      return Response.json({ dashboard: { fleet: {}, usage: {}, efficiency: {}, quality: {} } });
    if (url.endsWith("/settings/hint")) return Response.json({ hint: null });
    if (url.endsWith("/preferences")) return Response.json({ preferences: null });
    if (url.endsWith("/settings/secretary"))
      return Response.json({ secretary: { group_id: null, alert_on_decide: true } });
    if (url.includes("/interactions")) return Response.json({ interactions: [] });
    if (url.endsWith("/charter")) return Response.json({ charter: null });
    return Response.json({});
  });
  vi.stubGlobal("fetch", fetcher);
  const prev = { ...empty(), seq: 99, daemon: { ...daemon, boot_id: "boot-1", event_seq: 99 } };
  const loaded = await load(new WorkshopClient("https://workshop.perish"), prev);
  expect(loaded.data.seq).toBe(5);
  vi.unstubAllGlobals();
});
