import { render } from "svelte/server";
import { afterEach, expect, it, vi } from "vitest";
import { WorkshopClient, empty, type Hintconfig } from "@workshop/client";
import Header from "@/lib/components/Header.svelte";
import Hintmodal from "@/lib/components/Hintmodal.svelte";
import Rail from "@/lib/components/Rail.svelte";
import Create from "@/lib/components/Create.svelte";
import { demodashboard, demoharnesses, fixture } from "@/lib/fixture";
import { cadencemins, effectivecadence, groupretired, hintstatus, liveness, snapcadence } from "@/lib/format";
import { load } from "@/lib/load";
import { querygroups } from "@/lib/query";
import { Store, view } from "@/lib/store";
import Agentchat from "@/views/Agentchat.svelte";
import Groupchat from "@/views/Groupchat.svelte";
import Groupdash from "@/views/Groupdash.svelte";
import Hintmenu from "@/views/group/Hintmenu.svelte";
import Telemetry from "@/dashboard/Telemetry.svelte";
import { formatcost, quotalegend, quotavalue, quotaweight } from "@/dashboard/quota";
import Project from "@/views/Project.svelte";
import Retiregroup from "@/views/group/Retiregroup.svelte";

afterEach(() => vi.unstubAllGlobals());

it("falls back when hint config fetch fails during load", async () => {
  const data = fixture();
  const dashboard = demodashboard(data);
  const harnesses = demoharnesses(data);
  const fetcher = vi
    .fn()
    .mockResolvedValueOnce(Response.json({ status: "ready", version: "0.1.0", host: "h", harnesses: [], event_seq: 1 }))
    .mockResolvedValueOnce(Response.json({ groups: [data.groups[0]] }))
    .mockResolvedValueOnce(Response.json({ templates: data.templates }))
    .mockResolvedValueOnce(Response.json({ providers: data.providers }))
    .mockResolvedValueOnce(Response.json({ harnesses }))
    .mockResolvedValueOnce(Response.json({ dashboard }))
    .mockResolvedValueOnce(new Response("Not Found", { status: 404 }))
    .mockResolvedValueOnce(new Response("Not Found", { status: 404 }))
    .mockResolvedValueOnce(Response.json({ dashboard }))
    .mockResolvedValueOnce(Response.json(view(data, data.groups[0])));
  vi.stubGlobal("fetch", fetcher);

  const result = await load(new WorkshopClient(), empty());
  expect(result.data.groups).toHaveLength(1);
  expect(result.data.hint).toBeUndefined();
  expect(result.data.preferences).toBeUndefined();
});

it("reorders, retires groups, and updates idle hints in demo and live store", async () => {
  const store = new Store(fixture());
  expect(store.data.groups.map((row) => row.id)).toEqual(["release", "audit"]);

  expect(await store.reorderGroups(["audit", "release"])).toBe(true);
  expect(store.data.groups.map((row) => row.id)).toEqual(["audit", "release"]);

  const target = store.data.groups.find((row) => row.id === "release")!;
  expect(await store.updateGroupHint(target, { action: "mute" })).toBe(true);
  expect(hintstatus(store.data.groups.find((row) => row.id === "release")!)).toBe("Muted");

  expect(
    await store.updateGroupHint(store.data.groups.find((row) => row.id === "release")!, {
      action: "snooze",
      until_human: true,
    }),
  ).toBe(true);
  expect(hintstatus(store.data.groups.find((row) => row.id === "release")!)).toBe("Snoozed until human");

  expect(
    await store.updateGroupHint(store.data.groups.find((row) => row.id === "release")!, {
      action: "snooze",
      snooze_mins: 120,
    }),
  ).toBe(true);
  expect(hintstatus(store.data.groups.find((row) => row.id === "release")!)).toMatch(/^Snoozed /);

  expect(
    await store.updateGroupHint(store.data.groups.find((row) => row.id === "release")!, { action: "unmute" }),
  ).toBe(true);
  expect(hintstatus(store.data.groups.find((row) => row.id === "release")!)).toBe("");

  const hint: Hintconfig = {
    enabled: false,
    interval_mins: 45,
    condition: "always",
    max_consecutive: 5,
    message: "Review open items",
  };
  expect(await store.updateHintConfig(hint)).toBe(true);
  expect(store.data.hint).toEqual(hint);

  expect(await store.retireGroup(store.data.groups.find((row) => row.id === "release")!, "Release shipped")).toBe(true);
  const retired = store.data.groups.find((row) => row.id === "release")!;
  expect(groupretired(retired)).toBe(true);
  expect(retired.retire_reason).toBe("Release shipped");
  expect(store.data.agents.filter((row) => row.group_id === "release").every((row) => !!row.retired_at)).toBe(true);

  const live = fixture();
  const spy = vi.fn().mockResolvedValueOnce(new Response("boom", { status: 500 }));
  vi.stubGlobal("fetch", spy);
  const clientstore = new Store(live, new WorkshopClient("https://workshop.perish"));
  expect(await clientstore.reorderGroups(["audit", "release"])).toBe(false);
  expect(clientstore.data.groups.map((row) => row.id)).toEqual(["release", "audit"]);
});

it("splits active and retired groups in Rail and queries retired groups when filtered", () => {
  const data = fixture();
  data.groups = [
    data.groups[0],
    data.groups[1],
    {
      ...data.groups[0],
      id: "legacy",
      title: "Legacy Release",
      status: "archived",
      retired_at: "2026-12-16T09:00:00Z",
      retire_reason: "Completed v1",
    },
  ];
  expect(querygroups(data, "").map((row) => row.id)).toEqual(["release", "audit"]);
  expect(querygroups(data, "status:retired").map((row) => row.id)).toEqual(["legacy"]);
  expect(querygroups(data, "is:retired").map((row) => row.id)).toEqual(["legacy"]);

  const body = render(Rail, {
    props: {
      data,
      active: "release",
      create: () => {},
      select: () => {},
      inspect: () => {},
      reorder: () => {},
    },
  }).body;
  expect(body).toContain(data.groups[0].title);
  expect(body).toContain("Dependency audit");
  expect(body).toContain("Retired Groups (1)");
  expect(body).toContain("Show");
  expect(body).not.toContain("Legacy Release");
  expect(body.match(/draggable="true"/g)).toHaveLength(2);
});

it("renders nested child groups and preserves top-level rail ordering", () => {
  const data = fixture();
  const parent = data.groups[0];
  const child = { ...parent, id: "child", title: "Child squad", parent_group_id: parent.id, sort_order: 9 };
  const retired = {
    ...child,
    id: "retired-child",
    title: "Retired squad",
    status: "archived" as const,
    retired_at: "2026-12-18T00:00:00Z",
  };
  data.groups = [...data.groups, child, retired];
  const body = render(Rail, {
    props: { data, active: child.id, create: () => {}, select: () => {}, inspect: () => {}, reorder: () => {} },
  }).body;
  expect(body).toContain("Child squad");
  expect(body).toContain("sub-group");
  expect(body).toContain("Retired Groups");
  expect(body.match(/draggable="true"/g)).toHaveLength(2);
});

it("pins the configured Secretary group and exposes compact actions", () => {
  const data = fixture();
  data.secretary = { group_id: "audit", alert_on_decide: true };
  const body = render(Rail, {
    props: { data, active: "audit", create: () => {}, select: () => {}, inspect: () => {}, reorder: () => {} },
  }).body;
  expect(body).toContain("Actions");
  expect(body).toContain("secretary");
  expect(body.indexOf("Dependency audit")).toBeLessThan(body.indexOf("Release readiness"));
});

it("hides empty sub-groups and renders the Secretary desk", () => {
  const data = fixture();
  data.secretary = { group_id: "release", alert_on_decide: true };
  const store = new Store(data);
  const common = {
    store,
    data,
    inspect: () => {},
    openagent: () => {},
    add: () => {},
    navigate: () => {},
  };
  const emptybody = render(Groupdash, { props: { ...common, detail: view(data, data.groups[0]) } }).body;
  expect(emptybody).not.toContain("Sub-Groups");
  expect(emptybody).toContain("More");
  expect(emptybody).toContain("Retire Group");
  expect(emptybody).not.toContain("Secretary Desk");
});

it("renders group creation parent and prompt fields", () => {
  const store = new Store(fixture());
  const body = render(Create, { props: { store, modal: "group", parentid: "release", select: () => {} } }).body;
  expect(body).toContain("Parent group");
  expect(body).toContain("None (Top-level)");
  expect(body).toContain("Initial prompt");
  expect(body).toContain('value="release"');
});

it("renders sub-groups on parents and a parent link on children", () => {
  const data = fixture();
  const parent = data.groups[0];
  const child = { ...parent, id: "child-view", title: "Child view", parent_group_id: parent.id };
  data.groups = [...data.groups, child];
  const store = new Store(data);
  const common = {
    store,
    data,
    inspect: () => {},
    openagent: () => {},
    add: () => {},
    navigate: () => {},
  };
  const parentbody = render(Groupdash, { props: { ...common, detail: view(data, parent) } }).body;
  expect(parentbody).toContain("Sub-Groups");
  expect(parentbody).toContain("More");
  const childbody = render(Groupdash, { props: { ...common, detail: view(data, child) } }).body;
  expect(childbody).toContain("Sub-group of");
  expect(childbody).toContain(parent.title);
});

it("renders active idle hint controls and read-only retired views across group surfaces", () => {
  const active = new Store(fixture());
  const mutedgroup = { ...active.data.groups[0], hint_muted: true };
  active.change({ type: "group_changed", data: mutedgroup });
  const activedetail = view(active.data, mutedgroup);

  const dashactive = render(Groupdash, {
    props: {
      store: active,
      detail: activedetail,
      data: active.data,
      add: () => {},
      openagent: () => {},
      inspect: () => {},
    },
  }).body;
  expect(dashactive).toContain("Retire Group");
  expect(dashactive).toContain("Idle Hints");
  expect(dashactive).toContain("off");

  const idlestore = new Store(fixture());
  for (const agent of idlestore.data.agents) {
    idlestore.change({ type: "agent_changed", data: { ...agent, turn_state: "completed" } });
  }
  const mutedmenu = render(Hintmenu, {
    props: { group: { ...idlestore.data.groups[0], hint_muted: true }, store: idlestore },
  }).body;
  expect(mutedmenu).toContain("off");
  const fastmenu = render(Hintmenu, {
    props: { group: { ...idlestore.data.groups[0], hint_interval_mins: 15 }, store: idlestore },
  }).body;
  expect(fastmenu).toContain("15m");
  const waitmenu = render(Hintmenu, {
    props: { group: { ...idlestore.data.groups[0], hint_until_human: true }, store: idlestore },
  }).body;
  expect(waitmenu).toContain("wait");

  const head = render(Header, {
    props: {
      status: "Live",
      busy: false,
      navigate: () => {},
      refresh: () => {},
      hints: () => {},
      tone: "dark",
    },
  }).body;
  expect(head).toContain("Settings");

  const modalbody = render(Hintmodal, {
    props: { store: active, hint: active.data.hint, open: true },
  }).body;
  expect(modalbody).toContain("Idle Hint Settings");
  expect(modalbody).toContain("Cadence");
  expect(modalbody).toContain('value="15m"');
  expect(modalbody).toContain('value="24h"');
  expect(modalbody).not.toContain("Interval (minutes)");

  const confirmbody = render(Retiregroup, {
    props: { store: active, group: mutedgroup, open: true },
  }).body;
  expect(confirmbody).toContain("Retire Group");
  expect(confirmbody).toContain("Reason (optional)");

  const retireddata = fixture();
  const retiredgroup = {
    ...retireddata.groups[0],
    status: "archived" as const,
    retired_at: "2026-12-17T10:30:00Z",
    retire_reason: "Done and archived",
  };
  retireddata.groups = [retiredgroup];
  const retiredstore = new Store(retireddata);
  const retireddetail = view(retireddata, retiredgroup);

  const dash = render(Groupdash, {
    props: {
      store: retiredstore,
      detail: retireddetail,
      data: retireddata,
      add: () => {},
      openagent: () => {},
      inspect: () => {},
    },
  }).body;
  expect(dash).toContain("Read-only group");
  expect(dash).toContain("Done and archived");
  expect(dash).not.toContain("Retire Group");
  expect(dash).not.toContain("Idle Hints");
  expect(dash).not.toContain(">Spawn<");
  expect(dash).not.toContain("Verdict note");

  const chat = render(Groupchat, {
    props: {
      store: retiredstore,
      detail: retireddetail,
      inspect: () => {},
      add: () => {},
    },
  }).body;
  expect(chat).toContain("Read-only group");
  expect(chat).toContain("Done and archived");
  expect(chat).not.toContain("Message the group");
  expect(chat).not.toContain("Post &amp; Wake");

  const proj = render(Project, {
    props: {
      store: retiredstore,
      detail: retireddetail,
      add: () => {},
    },
  }).body;
  expect(proj).toContain("Read-only group");
  expect(proj).not.toContain("New Item");
  expect(proj).not.toContain("Edit Project");
  expect(proj).not.toContain("Add Repo");
  expect(proj).not.toContain("Open Checkout");
  expect(proj).not.toContain("Confirm Integration");

  const agent = retireddetail.agents[0];
  const agentchat = render(Agentchat, {
    props: {
      store: retiredstore,
      detail: retireddetail,
      data: retireddata,
      agent,
      inspect: () => {},
      back: () => {},
    },
  }).body;
  expect(agentchat).toContain("Group Retired");
  expect(agentchat).toContain("Read-only group");
  expect(agentchat).not.toContain("Message " + agent.name + "…");
});

it("snaps hint cadence tiers and renders liveness x cadence matrix on rail and store", async () => {
  expect(snapcadence(5)).toBe("15m");
  expect(snapcadence(22)).toBe("15m");
  expect(snapcadence(23)).toBe("30m");
  expect(snapcadence(45)).toBe("30m");
  expect(snapcadence(50)).toBe("1h");
  expect(snapcadence(90)).toBe("1h");
  expect(snapcadence(100)).toBe("2h");
  expect(snapcadence(300)).toBe("6h");
  expect(snapcadence(1440)).toBe("24h");
  expect(snapcadence(3000)).toBe("24h");
  expect(cadencemins("6h")).toBe(360);
  expect(cadencemins("off")).toBeNull();
  expect(cadencemins("until_human")).toBeNull();

  const data = fixture();
  const basegroup = { ...data.groups[0], hint_muted: false, hint_until_human: false, hint_snoozed_until: null };
  const baseleader = { ...data.agents[0], tags: ["system:leader"], turn_state: "completed" as const };

  expect(effectivecadence({ ...basegroup, hint_interval_mins: 50 }, 30)).toBe("1h");
  expect(effectivecadence({ ...basegroup, hint_until_human: true }, 30)).toBe("until_human");
  expect(effectivecadence({ ...basegroup, hint_muted: true }, 30)).toBe("off");

  const tight = liveness({ ...basegroup, hint_interval_mins: 30 }, baseleader, [baseleader], 30);
  expect(tight.signal).toBe("heartbeat");
  expect(tight.tone).toBe("ok");
  expect(tight.badge).toBe("30m");
  expect(tight.badgetone).toBe("ok");

  const slow = liveness({ ...basegroup, hint_interval_mins: 360 }, baseleader, [baseleader], 30);
  expect(slow.signal).toBe("clock");
  expect(slow.tone).toBe("neutral");
  expect(slow.badge).toBe("6h");

  const waited = liveness({ ...basegroup, hint_until_human: true }, baseleader, [baseleader], 30);
  expect(waited.signal).toBe("pause");
  expect(waited.tone).toBe("warn");
  expect(waited.badge).toBe("wait");

  const now = Date.parse("2026-12-19T00:00:00Z");
  const snoozed = liveness(
    { ...basegroup, hint_snoozed_until: "2026-12-19T00:45:00Z" },
    baseleader,
    [baseleader],
    30,
    now,
  );
  expect(snoozed.signal).toBe("pause");
  expect(snoozed.tone).toBe("warn");
  expect(snoozed.badge).toBe("45m");

  const muted = liveness({ ...basegroup, hint_muted: true }, baseleader, [baseleader], 30);
  expect(muted.signal).toBe("off");
  expect(muted.tone).toBe("neutral");
  expect(muted.badge).toBe("off");

  const live = liveness(
    { ...basegroup, hint_interval_mins: 15 },
    { ...baseleader, turn_state: "streaming" },
    [{ ...baseleader, turn_state: "streaming" }],
    30,
  );
  expect(live.dot).toBe(true);
  expect(live.pulse).toBe(true);
  expect(live.tone).toBe("ok");
  expect(live.badge).toBe("15m");

  const failed = liveness(
    { ...basegroup, hint_interval_mins: 15 },
    { ...baseleader, turn_state: "auth" },
    [{ ...baseleader, turn_state: "auth" }],
    30,
  );
  expect(failed.signal).toBe("alert");
  expect(failed.solid).toBe(true);
  expect(failed.tone).toBe("danger");
  expect(failed.badge).toBe("15m");

  const store = new Store(data);
  const group = store.data.groups[0];
  expect(await store.updateGroupHint(group, { cadence: "6h" })).toBe(true);
  expect(store.data.groups[0].hint_interval_mins).toBe(360);
  expect(store.data.groups[0].hint_muted).toBe(false);

  const rail = render(Rail, {
    props: {
      data: store.data,
      active: group.id,
      create: () => {},
      select: () => {},
      inspect: () => {},
      reorder: () => {},
    },
  }).body;
  expect(rail).toContain("6h");
  expect(rail).toContain('data-badge="neutral"');
  expect(rail).toContain("title=");
});

it("moves group summaries to a subtitle and drops duplicate liveness on leader rows", () => {
  const data = fixture();
  const body = render(Rail, {
    props: { data, active: data.groups[0].id, create: () => {}, select: () => {}, inspect: () => {} },
  }).body;
  expect(body).toMatch(/class="sub[ "]/);
  expect(body).toMatch(/\d+ agents?/);
  const tree = body.slice(body.indexOf('role="tree"'));
  const agents = tree.match(/data-node="agent:[^"]*"/g) ?? [];
  expect(agents.length).toBeGreaterThan(0);
  const groups = tree.match(/data-node="group:[^"]*"/g) ?? [];
  expect((tree.match(/class="badge[ "]/g) ?? []).length).toBeLessThanOrEqual(groups.length);
  expect((tree.match(/class="signal[ "]/g) ?? []).length).toBeLessThanOrEqual(groups.length + agents.length);
});

it("maps quota weights and converts usage totals", () => {
  const cases: [Parameters<typeof quotaweight>[0], number][] = [
    [{ harness: "pi", model: "deepseek-flash" }, 1],
    [{ key: "pi:deepseek-flash" }, 1],
    [{ key: "pi-light" }, 1],
    [{ model: "deepseek-chat", tier: "light" }, 1],
    [{ key: "codex:gpt-6.2-sol" }, 3],
    [{ model: "codex-light" }, 3],
    [{ key: "antigravity:gemini-helium-medium" }, 3],
    [{ model: "agy-light" }, 3],
    [{ key: "antigravity:gemini-helium-high" }, 8],
    [{ model: "agy-standard" }, 8],
    [{ key: "codex:gpt-6.3-astra" }, 25],
    [{ model: "codex-standard" }, 25],
    [{ key: "antigravity:gemini-4-neon-high" }, 25],
    [{ model: "agy-neon-standard" }, 25],
    [{ model: "gemini-4-carbon-high" }, 25],
    [{ model: "carbon-high" }, 25],
    [{ model: "custom", tier: "heavy" }, 25],
    [{ model: "custom", tier: "light" }, 3],
    [{ model: "custom", tier: "standard" }, 8],
    [{ key: "antigravity:custom-api-model" }, 8],
  ];
  for (const [input, expected] of cases) expect(quotaweight(input)).toBe(expected);
  expect([quotavalue(200, 25), quotavalue(-5, 8)]).toEqual([5000, 0]);
  expect([formatcost(1500, "tokens"), formatcost(1500, "quota")]).toEqual(["1.5K", "1.5Ku"]);
  expect(quotalegend).toContain("1x micro (Lathe light/check)");
  expect(Telemetry).toBeTruthy();
});
