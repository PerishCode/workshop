import { render } from "svelte/server";
import { afterEach, expect, it, vi } from "vitest";
import { WorkshopClient, type Secretaryradar } from "@workshop/client";
import Create from "@/lib/components/Create.svelte";
import Header from "@/lib/components/Header.svelte";
import Rail from "@/lib/components/Rail.svelte";
import Tags from "@/lib/components/Tags.svelte";
import { unpackpost, unwrap } from "@/chat/envelope";
import { tagsign } from "@/lib/format";
import {
  addrepo,
  createitem,
  finishcheckout,
  integrateitem,
  loadproject,
  opencheckout,
  removeitem,
  removerepo,
  saveproject,
  updateitem,
  verifyitem,
} from "@/lib/project";
import { harnesscost, quotaratio, weightedmix } from "@/dashboard/quota";
import { demodashboard, demoharnesses, fixture } from "@/lib/fixture";
import { groupoption, spendoption, tokenoption } from "@/views/group/charts";
import { formathash, parsehash } from "@/lib/route";
import { Store, view } from "@/lib/store";
import Groupchat from "@/views/Groupchat.svelte";
import Project from "@/views/Project.svelte";
import Templates from "@/views/Templates.svelte";
import Crew from "@/views/group/Crew.svelte";
import Labels from "@/views/group/sub/Labels.svelte";
import Secretarydesk from "@/views/group/sub/Secretarydesk.svelte";
import Modals from "@/views/project/Modals.svelte";
import Inspectionspanel from "@/window/Inspectionspanel.svelte";

afterEach(() => vi.unstubAllGlobals());

function setup() {
  const store = new Store();
  const data = store.data;
  const detail = view(data, data.groups[0]);
  return { store, data, detail };
}

it("renders dual-dimension Board and Project switcher, multi-repo Project view, and Template split", () => {
  const { store, data, detail } = setup();

  const chat = render(Groupchat, {
    props: {
      store,
      detail,
      inspect: vi.fn(),
      add: vi.fn(),
      mode: vi.fn(),
    },
  }).body;
  for (const label of ["Overview", "Board", "Project", "Release readiness"]) expect(chat).toContain(label);

  const project = render(Project, {
    props: {
      store,
      detail,
      add: vi.fn(),
      mode: vi.fn(),
    },
  }).body;
  for (const label of [
    "Overview",
    "Board",
    "Project",
    "2 repos",
    "atlas · main",
    "docs · main",
    "Add Repo",
    "Edit Project",
    "Backlog",
    "Ready",
    "In Progress",
    "In Review",
    "Done",
    "P-1",
    "P0",
    "W3",
    "ISSUE-42",
    "Verify cold cache isolation",
    "release/cache",
    "verified",
    "abc1234",
    "Lin",
    "pnpm test:cold",
    "Verified",
    "P-2",
    "DOCS-19",
    "P-3",
    "Integrated",
    "99aa11bb",
    "Confirm Integration",
    "Open Checkout",
    "Finish Checkout",
  ]) {
    expect(project).toContain(label);
  }

  const empty = render(Project, {
    props: {
      store,
      detail: view(data, data.groups[1]),
      add: vi.fn(),
    },
  }).body;
  expect(empty).toContain("No project items yet");

  const header = render(Header, {
    props: {
      status: "Live",
      busy: false,
      surface: "project",
      tone: "dark",
      navigate: vi.fn(),
      refresh: vi.fn(),
    },
  }).body;
  expect(header).toContain("Workspace");

  const rail = render(Rail, {
    props: {
      data,
      surface: "project",
      active: "release",
      select: vi.fn(),
      create: vi.fn(),
      inspect: vi.fn(),
    },
  }).body;
  expect(rail).toContain("Release readiness");

  const custom = {
    ...data.templates[0],
    id: "tpl-custom",
    name: "custom",
    builtin: false,
    description: "Custom summary",
    context: "System instruction",
  };
  const templates = render(Templates, {
    props: { store, data: { ...data, templates: [...data.templates, custom] } },
  }).body;
  expect(templates).toContain("Heavy Antigravity preset for group leaders");
  expect(templates).toContain("Custom summary");
  expect(templates).toContain("Prompt Context");
  expect(templates).toContain("System instruction");

  const spawn = render(Create, {
    props: { store, modal: "agent", id: "release", select: vi.fn() },
  }).body;
  for (const label of [
    "Project item (optional)",
    "Checkout (optional)",
    "P-1 · Verify cold cache isolation",
    "release/cache",
  ]) {
    expect(spawn).toContain(label);
  }

  const item = detail.items[0];
  const checkout = detail.checkouts[0];
  for (const dialog of [
    { kind: "project" as const },
    { kind: "repo" as const },
    { kind: "item" as const },
    { kind: "checkout" as const, item },
    { kind: "finish" as const, item, checkout },
    { kind: "verify" as const, item },
    { kind: "integrate" as const, item },
  ]) {
    const html = render(Modals, { props: { store, project: detail.project!, detail, dialog } }).body;
    expect(html).toContain("<dialog");
  }
});

it("parses and formats project hash routes", () => {
  expect(parsehash("#/groups/g1/project")).toEqual({ surface: "project", group: "g1", agent: "" });
  expect(formathash({ surface: "project", group: "g1", agent: "" })).toBe("#/groups/g1/project");
  expect(parsehash("#/groups/g1/board")).toEqual({ surface: "board", group: "g1", agent: "" });
  expect(formathash({ surface: "board", group: "g1", agent: "" })).toBe("#/groups/g1/board");
});

it("executes project, item, checkout, verification and integration flows in demo and live modes", async () => {
  const store = new Store();
  const project = view(store.data, store.data.groups[0]).project!;

  expect(await saveproject(store, project, { title: "Updated Release" })).toBe(true);
  expect(store.data.projects.find((row) => row.id === project.id)?.title).toBe("Updated Release");

  expect(
    await addrepo(store, store.data.projects[0], { alias: "web", repo_root: "/projects/web", default_branch: "main" }),
  ).toBe(true);
  expect(store.data.projects[0].repos).toHaveLength(3);
  expect(await removerepo(store, store.data.projects[0], "/projects/web")).toBe(true);
  expect(store.data.projects[0].repos).toHaveLength(2);

  expect(await createitem(store, store.data.projects[0], { title: "New task", priority: "p0", lane: "ready" })).toBe(
    true,
  );
  const created = store.data.items.find((row) => row.key === "P-4");
  expect(created).toBeDefined();
  if (!created) return;

  expect(await updateitem(store, created, { lane: "in_progress" })).toBe(true);
  expect(store.data.items.find((row) => row.id === created.id)?.lane).toBe("in_progress");

  expect(
    await opencheckout(store, store.data.items.find((row) => row.id === created.id)!, { target: "feat/p-4" }),
  ).toBe(true);
  const linked = store.data.items.find((row) => row.id === created.id)!;
  expect(linked.checkout_id).toBeTruthy();
  const checkout = store.data.checkouts.find((row) => row.id === linked.checkout_id)!;
  expect(checkout.branch).toBe("feat/p-4");

  expect(await verifyitem(store, linked, { command: "pnpm test", passed: true, head_sha: "deadbeef" })).toBe(true);
  expect(store.data.items.find((row) => row.id === created.id)?.verifications).toHaveLength(1);

  expect(await finishcheckout(store, checkout, { dry_run: true })).toBe(true);
  expect(
    await integrateitem(store, store.data.items.find((row) => row.id === created.id)!, {
      target_branch: "main",
      merge_sha: "cafebabe",
    }),
  ).toBe(true);
  expect(store.data.items.find((row) => row.id === created.id)?.lane).toBe("done");
  expect(store.data.checkouts.find((row) => row.id === checkout.id)?.state).toBe("integrated");

  expect(await removeitem(store, store.data.items.find((row) => row.id === created.id)!)).toBe(true);
  expect(store.data.items.find((row) => row.id === created.id)).toBeUndefined();

  const createdprovider = await store.saveprovider({
    name: "Moonshot",
    base_url: "https://api.moonshot.ai/v1",
    wire_api: "chat",
    api_key: "sk-moon9876",
  });
  expect(createdprovider).toBe(true);
  const provider = store.data.providers.find((row) => row.name === "Moonshot");
  expect(provider?.api_key_hint).toBe("sk-…9876");
  expect(provider?.wire_api).toBe("chat");
  if (!provider) return;

  await store.saveprovider({ name: "Moonshot AI", base_url: provider.base_url, wire_api: "responses" }, provider);
  const patchedprovider = store.data.providers.find((row) => row.id === provider.id);
  expect(patchedprovider?.name).toBe("Moonshot AI");
  expect(patchedprovider?.api_key_hint).toBe("sk-…9876");
  expect(patchedprovider?.wire_api).toBe("responses");

  await store.saveblueprint({
    name: "custom",
    harness: "codex",
    model: "gpt-6.3-astra",
    description: "Human summary",
    context: "System instruction",
    provider_id: provider.id,
  });
  const saved = store.data.templates.find((row) => row.name === "custom");
  expect(saved?.description).toBe("Human summary");
  expect(saved?.context).toBe("System instruction");
  expect(saved?.provider_id).toBe(provider.id);
  if (!saved) return;

  expect(await store.removeprovider(patchedprovider!)).toBe(false);
  expect(store.data.providers.some((row) => row.id === provider.id)).toBe(true);

  await store.saveblueprint(
    {
      name: saved.name,
      harness: saved.harness,
      model: saved.model,
      description: saved.description,
      context: saved.context,
      provider_id: null,
      clear_provider: true,
    },
    saved,
  );
  expect(store.data.templates.find((row) => row.id === saved.id)?.provider_id).toBeNull();
  expect(await store.removeprovider(patchedprovider!)).toBe(true);
  expect(store.data.providers.some((row) => row.id === provider.id)).toBe(false);

  const fetcher = vi.fn().mockResolvedValueOnce(
    Response.json({
      project,
      items: [],
      checkouts: [],
    }),
  );
  vi.stubGlobal("fetch", fetcher);
  const live = new Store(store.data, new WorkshopClient("https://workshop.perish"));
  expect(await loadproject(live, "release")).toBe(true);
  expect(await loadproject(live, "release")).toBe(true);
  expect(fetcher).toHaveBeenCalledTimes(1);
});

it("renders model override controls in the group creation modal", () => {
  const { store, data } = setup();
  const groupmodal = render(Create, {
    props: { store, harnesses: demoharnesses(data), modal: "group", parentid: "release", select: vi.fn() },
  }).body;
  for (const label of [
    "Leader template",
    "Harness",
    "Tier",
    "Effort",
    "Model preset",
    "Model",
    "Provider",
    "gpt-6.3-astra",
  ]) {
    expect(groupmodal).toContain(label);
  }
});

it("renders leaf L1 groups flush without caret spacers and nests L2 child groups inside a guide rail", () => {
  const { data } = setup();
  const base = data.groups[0];
  const next = {
    ...data,
    groups: [
      { ...base, id: "l1-parent", title: "Parent Engineering Stream", parent_group_id: null },
      { ...base, id: "l2-child", title: "Nested Child Group Title", parent_group_id: "l1-parent" },
      { ...base, id: "l1-leaf", title: "Standalone Leaf Group", parent_group_id: null },
    ],
    agents: [],
  };
  const body = render(Rail, {
    props: { data: next, active: "l1-parent", create: vi.fn(), select: vi.fn(), inspect: vi.fn() },
  }).body;
  const tree = body.slice(body.indexOf('role="tree"'));
  expect(tree).not.toContain('class="spacer');
  expect(tree).toContain('aria-label="Collapse Parent Engineering Stream"');
  expect(tree).not.toContain('Standalone Leaf Group"');
  expect(tree.match(/class="toggle[ "]/g)).toHaveLength(1);
  expect(tree.match(/class="[^"]*\bleaf\b/g)).toHaveLength(2);
  expect(tree).toContain('role="group" class="children');
  expect(tree).toContain("Nested Child Group Title");
  expect(tree).toContain("Standalone Leaf Group");
});

it("iconizes builtin group labels and agent tags with text fallback and renders wake alarm targets", () => {
  expect(tagsign("resident")).toBe("anchor");
  expect(tagsign("ephemeral")).toBe("hourglass");
  expect(tagsign("core-business")).toBe("shield");
  expect(tagsign("routing:light-canary")).toBe("feather");
  expect(tagsign("inspect:auto")).toBe("radar");
  expect(tagsign("system:leader")).toBe("leader");
  expect(tagsign("system:worker")).toBe("worker");
  expect(tagsign("secretary:feedback-triage")).toBe("feedback");
  expect(tagsign("secretary:chief")).toBe("secretary");
  expect(tagsign("domain:platform")).toBe("anvil");
  expect(tagsign("domain:warehouse")).toBe("database");
  expect(tagsign("domain:infra")).toBe("server");
  expect(tagsign("domain:delivery")).toBe("compass");
  expect(tagsign("domain:od")).toBe("compass");
  expect(tagsign("ops:patrol")).toBe("heartbeat");
  expect(tagsign("repo:hygiene")).toBe("heartbeat");
  expect(tagsign("cli-audit")).toBe("terminal");
  expect(tagsign("custom-label")).toBeNull();

  const { store, data, detail } = setup();
  const group = { ...detail.group, labels: ["resident", "routing:light-canary", "custom-cohort"] };
  const labelshtml = render(Labels, { props: { store, group } }).body;
  expect(labelshtml).toContain('role="img"');
  expect(labelshtml).toContain('aria-label="resident"');
  expect(labelshtml).toContain('aria-label="routing:light-canary"');
  expect(labelshtml).toContain('aria-label="Remove label resident"');
  expect(labelshtml).toContain(">custom-cohort<");

  const work = { ...detail.agents[1], turn_state: "streaming" as const };
  const taggedagent = { ...work, tags: ["system:worker", "domain:infra", "cli-audit", "verifier"] };
  const tagshtml = render(Tags, { props: { store, agent: taggedagent, open: true } }).body;
  expect(tagshtml).toContain('aria-label="system:worker (read-only)"');
  expect(tagshtml).not.toContain(">system:worker (read-only)<");
  expect(tagshtml).toContain('aria-label="domain:infra"');
  expect(tagshtml).toContain('aria-label="cli-audit"');
  expect(tagshtml).toContain(">verifier<");
  const crewdetail = { ...detail, group, agents: [detail.agents[0], taggedagent] };
  const crewhtml = render(Crew, {
    props: { store, detail: crewdetail, snap: data, openagent: vi.fn(), add: vi.fn() },
  }).body;
  expect(crewhtml).toContain('aria-label="system:leader"');
  expect(crewhtml).toContain('aria-label="domain:infra"');
  expect(crewhtml).toContain(">verifier<");

  const projecthtml = render(Project, {
    props: { store, detail: crewdetail, add: vi.fn() },
  }).body;
  expect(projecthtml).toContain('aria-label="resident"');
  expect(projecthtml).toContain(">custom-cohort<");

  const insp = render(Inspectionspanel, {
    props: {
      data: { ...data, groups: [{ ...group, labels: ["resident", "inspect:auto"] }] },
      initial: [],
    },
  }).body;
  expect(insp).toContain('aria-label="resident"');
  expect(insp).toContain('aria-label="inspect:auto"');

  const alarms: Secretaryradar["alarms"] = [
    {
      id: "w1",
      group_id: group.id,
      agent_id: "lin",
      wake_at: "2026-12-22T09:00:00Z",
      note: "Targeted wake",
      status: "pending",
      created_at: "2026-12-22T07:00:00Z",
      fired_at: null,
    } as Secretaryradar["alarms"][number],
    {
      id: "w2",
      group_id: group.id,
      wake_at: "2026-12-22T10:00:00Z",
      note: "Default wake",
      status: "pending",
      created_at: "2026-12-22T07:00:00Z",
      fired_at: null,
    },
  ];
  const initial: Secretaryradar = {
    secretary_group_id: group.id,
    groups: [],
    decisions: [],
    dispatches: [],
    alarms,
  };
  const desk = render(Secretarydesk, { props: { snap: data, initial } }).body;
  expect(desk).toContain("@Lin");
  expect(desk).toContain("Wake target: Lin");
  expect(desk).toContain("Default wake");

  const renamed = { ...detail.agents[1], name: "atlas", tags: ["system:worker", "secretary:deputy", "domain:infra"] };
  const oldpost = {
    ...detail.posts[0],
    seq: 99,
    author_agent_id: renamed.id,
    author_label: "infra-sec",
    body: "Ready to roll",
  };
  expect(unpackpost(oldpost, data.groups, [detail.agents[0], renamed], group).author).toBe("atlas");
  const wake = unwrap('<workshop-board seq="99" from="infra-sec">Ready to roll</workshop-board>', {
    agents: [detail.agents[0], renamed],
    posts: [oldpost],
  });
  expect(wake.author).toBe("atlas");
  expect(tagsign("domain:od-cloud")).toBe("compass");
  expect(tagsign("domain:efficiency")).toBe("timer");
  expect(tagsign("inspector")).toBe("radar");

  const plain = { ...work, id: "plain", name: "plain", tags: ["system:worker"] };
  const raildata = { ...data, secretary: { group_id: group.id, alert_on_decide: true } };
  const agents = [detail.agents[0], renamed, plain];
  const railhtml = render(Rail, {
    props: { data: { ...raildata, agents }, active: group.id, create: vi.fn(), select: vi.fn(), inspect: vi.fn() },
  }).body;
  for (const ok of [">atlas<", ">plain<"]) expect(railhtml).toContain(ok);
  for (const no of [">secretary:deputy<", ">secretary<", ">leader<"]) expect(railhtml).not.toContain(no);
  const oppost = { ...detail.posts[0], author_agent_id: null, author_label: "Operator", origin: "human" as const };
  const expected = { author: "hanyuanxi", icon: "operator" };
  expect(unpackpost(oppost, data.groups, agents, group)).toMatchObject(expected);
  expect(unwrap("hi", { origin: "human", author: "hanyuanxi#human" })).toMatchObject(expected);
  expect([tagsign("secretary:deputy"), tagsign("secretary:patrol"), tagsign("scout")]).toEqual([
    "deputy",
    "heartbeat",
    "feather",
  ]);
});

it("weights quota mix, harness tags, and chart options", () => {
  const b = (k: string, t = 1, n = 100) => {
    const usage = { input: n, cached: 0, output: 0, total: n };
    return { key: k, label: k, turns: t, usage, duration_ms: 1000 };
  };
  const base = demodashboard(fixture());
  const keys = "pi:deepseek-flash|antigravity:agy-light|antigravity:agy-standard|codex:gpt-6.3-astra";
  const models = keys.split("|").map((k) => b(k));
  const harnesses = [b("pi"), b("antigravity", 2, 200), b("codex")];
  const usage = { ...base.usage, turns: 4, total: b("t", 4, 400).usage, by_model: models, by_harness: harnesses };
  const dash = { ...base, usage };
  expect([weightedmix(dash).total, quotaratio(dash)]).toEqual([3700, 9.25]);
  expect(harnesscost(dash, harnesses[1], "quota")).toEqual({ total: 1100, weight: "3x/8x" });
  expect((tokenoption(dash, "quota") as { title: object }).title).toMatchObject({
    text: "3.7Ku",
    subtext: "est. quota units",
  });
  const bars = spendoption(dash, "quota") as { series: { data: number[] }[] };
  expect(bars.series[0].data).toEqual([2500, 800, 300, 100]);
  expect((groupoption(dash, "quota") as { series: unknown[] }).series).toHaveLength(3);
});
