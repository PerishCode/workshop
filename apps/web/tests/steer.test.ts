import { readFileSync } from "node:fs";
import { render } from "svelte/server";
import { afterEach, expect, it, vi } from "vitest";
import { WorkshopClient, empty, type Turn, type Turnsteer } from "@workshop/client";
import Header from "@/lib/components/Header.svelte";
import Agentchat from "@/views/Agentchat.svelte";
import Groupchat from "@/views/Groupchat.svelte";
import Groupdash from "@/views/Groupdash.svelte";
import Interactpane from "@/dock/Interactpane.svelte";
import { previewtext, unwrap } from "@/chat/envelope";
import { pushsteer, queued, segments, splitprompt, steering } from "@/chat/steer";
import Dashboard from "@/views/Dashboard.svelte";
import { windowlabel } from "@/window/kpi";
import { agentrole } from "@/views/group/sub/metrics";
import { forget, key, recall, remember } from "@/window/swr";
import { demodashboard, fixture } from "@/lib/fixture";
import { load } from "@/lib/load";
import { Store, view } from "@/lib/store";

afterEach(() => vi.unstubAllGlobals());

const source = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

function chat(mutate?: (turn: Turn) => Turn) {
  const base = fixture();
  if (mutate) base.history = base.history.map((row) => (row.steers?.length ? mutate(row) : row));
  const store = new Store(base);
  const detail = view(base, base.groups[0]);
  const html = render(Agentchat, {
    props: {
      store,
      detail,
      data: base,
      agent: detail.agents[0],
      inspect: vi.fn(),
      back: vi.fn(),
    },
  }).body;
  return { html, base, store };
}

it("splits legacy concatenated steers out of the prompt", () => {
  const turn = {
    ...fixture().history[0],
    steers: undefined,
    prompt: "Ship it\n\n[Steer] Run lint\n\n[Steer] Then tests",
  };
  const split = splitprompt(turn);
  expect(split.prompt).toBe("Ship it");
  expect(split.steers.map((row) => row.text)).toEqual(["Run lint", "Then tests"]);
  expect(split.steers[0].id.startsWith("legacy-")).toBe(true);
  expect(splitprompt({ ...turn, prompt: "Plain prompt" })).toEqual({ prompt: "Plain prompt", steers: [] });
  const wire = { ...turn, steers: [{ ...split.steers[0], id: "s1" }] };
  expect(splitprompt(wire).steers).toHaveLength(1);
  expect(splitprompt(wire).prompt).toContain("[Steer]");
});

it("renders each steer as its own labelled bubble", () => {
  const { html } = chat();
  expect(html).toContain("STEER");
  expect(html).toContain("Also cover the Windows path separators before running the suite.");
});

it("renders legacy steer prompts as independent bubbles", () => {
  const { html } = chat((turn) => ({ ...turn, steers: undefined, prompt: "Base task\n\n[Steer] Legacy follow-up" }));
  expect(html).toContain("STEER");
  expect(html).toContain("Legacy follow-up");
  expect(html).not.toContain("[Steer]");
});

it("marks the latest pending steer while a turn is live", () => {
  const turn = fixture().history.find((row) => row.steers?.length)!;
  const steer = turn.steers![0];
  expect(steering({ ...turn, tools: [] }, [steer], true)).toBe(true);
  expect(steering(turn, [steer], false)).toBe(false);
  expect(queued({ ...steer, id: "pending-1" })).toBe(true);
  expect(queued(steer)).toBe(false);
});

it("pushes optimistic steers onto the open turn instead of concatenating the prompt", async () => {
  const store = new Store();
  const agent = store.data.agents.find((row) => row.active_lease && store.data.turns[row.active_lease])!;
  const turn = store.data.turns[agent.active_lease!];
  const before = turn.steers?.length ?? 0;
  await store.prompt(agent, "Switch to the release branch", true);
  const next = store.data.turns[agent.active_lease!];
  expect(next.prompt).toBe(turn.prompt);
  expect(next.prompt).not.toContain("[Steer]");
  expect(next.steers?.length).toBe(before + 1);
  expect(next.steers?.at(-1)?.text).toBe("Switch to the release branch");
});

it("keeps group metrics across refreshes instead of resetting them", () => {
  const dash = source("../src/views/Groupdash.svelte");
  expect(dash).not.toContain("livemetrics = null;\n  if (!store.api)");
  expect(dash).toContain("recall(target, range)");
  expect(dash).toContain("remember(target, range, next)");
  expect(dash).not.toContain("<Charts");
  const data = fixture();
  forget();
  expect(recall("release", "all")).toBeNull();
  remember("release", "all", demodashboard(data, "release"));
  expect(recall("release", "all")).not.toBeNull();
  expect(recall("release", "7d")).toBeNull();
  expect(key("release")).toBe("release|24h");
  expect(windowlabel()).toBe("24h");
  expect(windowlabel("1h")).toBe("1h");
  expect(windowlabel("6h")).toBe("6h");
  expect(windowlabel("all")).toBe("All");
});

it("renders 4-role attribution and suppresses zero-alert badges and canary card", () => {
  const data = fixture();
  const base = demodashboard(data);
  const roles = ["worker", "leader", "deputy", "chief"].map((role) => ({
    key: role,
    label: role,
    turns: 2,
    usage: { input: 100, output: 20, cached: 0, total: 120 },
    duration_ms: 5000,
  }));
  const dash = { ...base, usage: { ...base.usage, by_role: roles }, tier_overprovisioning_alerts: [] };
  const ops = render(Dashboard, { props: { data, dashboard: dash, tab: "operations", refresh: vi.fn() } }).body;
  const tel = render(Dashboard, { props: { data, dashboard: dash, tab: "telemetry", refresh: vi.fn() } }).body;
  const ov = render(Dashboard, { props: { data, dashboard: dash, tab: "overview", refresh: vi.fn() } }).body;
  for (const label of ["Chief", "Deputy", "Leader", "Worker"]) {
    expect(ops).toContain(label);
    expect(tel).toContain(label);
  }
  const section = ops.slice(ops.indexOf("By Role"));
  expect(section.indexOf("Chief")).toBeLessThan(section.indexOf("Deputy"));
  expect(section.indexOf("Deputy")).toBeLessThan(section.indexOf("Leader"));
  expect(section.indexOf("Leader")).toBeLessThan(section.indexOf("Worker"));
  expect(tel).not.toContain("Canary vs Control");
  expect(tel).not.toContain("Tier Overprovisioning Alerts");
  expect(ov).not.toContain("tier overprovisioning");
  expect(ov).toContain("Uncached input + output · 24h");
  const g2 = { group_id: "g2", group_title: "Hotfix", reason: "unescalated_blocker", idle_mins: 35, fingerprint: "f2" };
  const gprops = { data, dashboard: { ...dash, stalled_groups: [g2] }, tab: "governance" as const, refresh: vi.fn() };
  const gov = render(Dashboard, { props: { ...gprops, opengroup: vi.fn() } }).body;
  expect(gov).toMatch(/data-mark="danger"[\s\S]*Hotfix[\s\S]*Unescalated Blocker[\s\S]*35m idle[\s\S]*Open/);
  expect(source("../src/dashboard/Governance.svelte")).toContain("() => opengroup(row.group_id)");
  const sec = { ...data.agents[0], group_id: "sec", tags: ["system:leader"] };
  const dep = { ...data.agents[1], group_id: "sec", tags: ["system:worker", "secretary:deputy"] };
  expect(agentrole(sec, "sec")).toEqual(["chief", "Chief"]);
  expect(agentrole(dep, "sec")).toEqual(["deputy", "Deputy"]);
  expect(agentrole(data.agents[0], "sec")).toEqual(["leader", "Leader"]);
  expect(agentrole(data.agents[1], "sec")).toEqual(["worker", "Worker"]);
});

it("seeds the focused group dashboard in parallel with group details on load", async () => {
  const data = fixture();
  const dashboard = demodashboard(data);
  const calls: string[] = [];
  const fetcher = vi.fn(async (url: string) => {
    calls.push(url);
    if (url.endsWith("/health")) return Response.json({ status: "ready", version: "0.1.0", host: "h", harnesses: [] });
    if (url.endsWith("/groups")) return Response.json({ groups: [data.groups[0]] });
    if (url.endsWith("/templates")) return Response.json({ templates: data.templates });
    if (url.endsWith("/providers")) return Response.json({ providers: data.providers });
    if (url.endsWith("/harnesses")) return Response.json({ harnesses: [] });
    if (url.includes("/dashboard")) return Response.json({ dashboard });
    if (url.endsWith("/settings/hint")) return new Response("Not Found", { status: 404 });
    return Response.json(view(data, data.groups[0]));
  });
  vi.stubGlobal("fetch", fetcher);
  const loaded = await load(new WorkshopClient(), empty());
  expect(loaded.focus?.id).toBe(data.groups[0].id);
  expect(calls).toContain("/api/v1/dashboard?group_id=" + data.groups[0].id);
});

it("keeps the chart mount stable and removes the group view remount key", () => {
  expect(source("../src/App.svelte")).not.toContain("{#key store}");
  const chart = source("../../../packages/chart/src/Chart.svelte");
  expect(chart).toContain("forward");
});

const base = (): Turn => ({ ...fixture().history[0], steers: [], tools: [], error: null, output: "" });
const mark = (id: string, offset: number | null | undefined): Turnsteer => ({
  id,
  origin: "human",
  source_label: "Operator",
  source_ref: null,
  text: id,
  sent_at: "2026-12-17T10:29:36Z",
  tool_index: 0,
  output_offset: offset,
});
const shape = (turn: Turn, live = false) =>
  segments(turn, live).map((row) =>
    row.kind === "steer" ? "steer:" + row.steer.id : (row.tail ? "tail:" : "agent:") + row.text,
  );

it("renders a single tail bubble without steers", () => {
  const turn = { ...base(), output: "Done." };
  expect(shape(turn)).toEqual(["tail:Done."]);
  expect(shape(base(), true)).toEqual(["tail:"]);
});

it("interleaves a steer by UTF-16 output offset", () => {
  const ascii = { ...base(), output: "Part one. Part two.", steers: [mark("a", 9)] };
  expect(shape(ascii)).toEqual(["agent:Part one.", "steer:a", "tail: Part two."]);
  const head = "你好👍";
  const wide = { ...base(), output: head + "\n\nAfter", steers: [mark("w", head.length)] };
  expect(head.length).toBe(4);
  expect(shape(wide)).toEqual(["agent:" + head, "steer:w", "tail:\n\nAfter"]);
});

it("builds the exact timeline for multiple steers", () => {
  const turn = { ...base(), output: "AAA BBB CCC", steers: [mark("one", 3), mark("two", 7)] };
  expect(shape(turn)).toEqual(["agent:AAA", "steer:one", "agent: BBB", "steer:two", "tail: CCC"]);
  const clamped = { ...base(), output: "AAA", steers: [mark("x", 99), mark("y", 1)] };
  expect(shape(clamped)).toEqual(["agent:AAA", "steer:x", "steer:y"]);
});

it("keeps a live tail directly under the latest steer", () => {
  const turn = { ...base(), state: "streaming" as const, output: "Part one.", steers: [mark("a", 9)] };
  const rows = segments(turn, true);
  expect(shape(turn, true)).toEqual(["agent:Part one.", "steer:a", "tail:"]);
  const steer = rows[1];
  expect(steer.kind === "steer" && steer.pending).toBe(true);
  expect(shape({ ...turn, steers: [mark("a", 9)] })).toEqual(["agent:Part one.", "steer:a"]);
  expect(shape({ ...turn, error: "boom" })).toContain("tail:");
});

it("places legacy steers before the agent reply", () => {
  const omitted = { ...base(), output: "Answer", steers: [mark("old", undefined)] };
  expect(shape(omitted)).toEqual(["steer:old", "tail:Answer"]);
  const unset = { ...base(), output: "Answer", steers: [mark("old", null)] };
  expect(shape(unset)).toEqual(["steer:old", "tail:Answer"]);
  const prompt = { ...base(), output: "Answer", steers: undefined, prompt: "Go\\n\\n[Steer] Faster" };
  expect(shape(prompt).at(-1)).toBe("tail:Answer");
});

it("anchors optimistic steers at the current output length", () => {
  const turn = { ...base(), output: "你好👍 hi" };
  const next = pushsteer(turn, "more", "1");
  expect(next.steers?.at(-1)?.output_offset).toBe(turn.output.length);
});

it("unwraps nested board, system, task, channel, batch and legacy envelopes without leaking XML tags", () => {
  const data = fixture();
  const child = {
    ...data.groups[1],
    id: "child-mini",
    title: "legacybot 收敛评估",
    parent_group_id: data.groups[0].id,
  };
  const ctx = { groups: [...data.groups, child], agents: data.agents, group: data.groups[0] };

  const nested = unwrap(
    '<workshop-board seq="37" from="System"><workshop-system event="interaction_resolved" interaction_id="int-1234567890" group_id="child-mini">Decision approved. Inspect: workshop interact get int-1234567890 / workshop interact exec int-1234567890</workshop-system></workshop-board>',
    ctx,
  );
  expect(nested.body).toBe("Decision approved.");
  expect(nested.body).not.toContain("<workshop-");
  expect(nested.body).not.toContain("workshop interact");
  expect(nested.author).toBe("Child · legacybot 收敛评估");
  expect(nested.badge).toBe("Decision Resolved");
  expect(nested.tone).toBe("ok");
  expect(nested.icon).toBe("decision");
  expect(nested.chips.map((item) => item.label)).toEqual(["Interaction · int-1234", "Board #37"]);

  const pending = unwrap(
    '<workshop-system event="interaction_pending" interaction_id="int-abc" priority="high">Need approval. Inspect: workshop interact show int-abc; answer: workshop interact resolve int-abc --payload \'{"ok":true}\'</workshop-system>',
    ctx,
  );
  expect(pending.body).toBe("Need approval.");
  expect(pending.body).not.toContain("Inspect: workshop");
  expect(pending.badge).toBe("Pending Decision");
  expect(pending.tone).toBe("warn");
  expect(pending.icon).toBe("decision");
  expect(pending.chips.map((item) => item.label)).toContain("Interaction · int-abc");

  const batch = unwrap(
    '<workshop-board-batch count="2"><workshop-board seq="10" from="秘书处 · Leader" materials="m1 (Plan v1)">Ship &quot;Wave 2&quot;</workshop-board><workshop-board seq="11" from="patrol-auditor">All clear</workshop-board></workshop-board-batch>',
    ctx,
  );
  expect(batch.body).not.toContain("<workshop-");
  expect(batch.body).toContain('Ship "Wave 2"');
  expect(batch.body).toContain("All clear");
  expect(batch.badge).toBe("Board Batch · 2");
  expect(batch.materials).toEqual([{ id: "m1", label: "Plan v1" }]);

  const assigned = unwrap(
    '<workshop-task id="t-99" kind="implement" action="assigned" from="Leader" materials="m2 (Spec v1)">Build UI</workshop-task>',
    ctx,
  );
  expect(assigned.body).toBe("Build UI");
  expect(assigned.badge).toBe("Task Assigned");
  expect(assigned.tone).toBe("accent");
  expect(assigned.icon).toBe("task");
  expect(assigned.author).toBe("Leader");
  expect(assigned.materials).toEqual([{ id: "m2", label: "Spec v1" }]);

  const ingress = unwrap(
    '<workshop-channel event="ingress" channel_id="feishu-main" anchor="oc_123" sender="deputy" reply_rights="none">Check latency</workshop-channel>',
    ctx,
  );
  expect(ingress.body).toBe("Check latency");
  expect(ingress.author).toBe("Feishu · deputy");
  expect(ingress.icon).toBe("feishu");
  expect(ingress.badge).toBe("Channel Ingress");
  expect(ingress.chips.map((item) => item.label)).toEqual(["oc_123", "Read-only"]);

  const timer = unwrap('<workshop-system event="scheduled_wake">Check stalled builds</workshop-system>', ctx);
  expect(timer.author).toBe("System · Timer");
  expect(timer.icon).toBe("timer");
  expect(timer.badge).toBe("Scheduled Wake");

  const legacy = unwrap("[Board Inbox · 1 messages]\n[Board #12 · Ada] Check build [Materials: m3 (Report v2)]", ctx);
  expect(legacy.body).toBe("Check build");
  expect(legacy.author).toBe("Ada");
  expect(legacy.badge).toBe("Board #12");
  expect(legacy.materials).toEqual([{ id: "m3", label: "Report v2" }]);

  const stray = unwrap('<workshop-unknown x="1">Plain body</workshop-unknown>', ctx);
  expect(stray.body).toBe("Plain body");
  expect(previewtext('<workshop-board seq="5" from="Ada">Clean preview</workshop-board>')).toBe("Clean preview");
});

it("renders unwrapped messages with zero leaked XML tags across Agentchat, Groupchat and Groupdash", () => {
  const data = fixture();
  const xmlprompt =
    '<workshop-board seq="37" from="System"><workshop-system event="interaction_resolved" interaction_id="int-999">Approved deployment. Inspect: workshop interact get int-999 / workshop interact exec int-999</workshop-system></workshop-board>';
  const xmlpost =
    '<workshop-channel event="ingress" channel_id="feishu-1" sender="deputy" reply_rights="none">Feishu alert body</workshop-channel>';
  data.history.push({
    ...data.history[0],
    id: "turn-xml",
    agent_id: data.agents[0].id,
    origin: "board",
    source_label: "Board #37 · System",
    prompt: xmlprompt,
    output: "Acknowledged.",
  });
  data.posts.push({
    id: "post-xml",
    seq: 37,
    group_id: data.groups[0].id,
    author_agent_id: null,
    author_label: "System",
    origin: "system",
    body: xmlpost,
    mentions: [],
    woke_agent_ids: [],
    material_ids: [],
    created_at: "2026-12-20T10:00:00Z",
  });
  const store = new Store(data);
  const detail = view(data, data.groups[0]);

  const agenthtml = render(Agentchat, {
    props: {
      store,
      detail,
      data,
      agent: detail.agents[0],
      inspect: vi.fn(),
      back: vi.fn(),
    },
  }).body;
  expect(agenthtml).toContain("Approved deployment.");
  expect(agenthtml).toContain("Decision Resolved");
  expect(agenthtml).not.toContain("<workshop-");
  expect(agenthtml).not.toContain("&lt;workshop-");
  expect(agenthtml).not.toContain("workshop interact get");

  const boardhtml = render(Groupchat, {
    props: {
      store,
      detail,
      inspect: vi.fn(),
      add: vi.fn(),
    },
  }).body;
  expect(boardhtml).toContain("Feishu alert body");
  expect(boardhtml).toContain("Feishu · deputy");
  expect(boardhtml).not.toContain("<workshop-");
  expect(boardhtml).not.toContain("&lt;workshop-");

  const dashhtml = render(Groupdash, {
    props: {
      store,
      detail,
      data,
      inspect: vi.fn(),
      openagent: vi.fn(),
      add: vi.fn(),
    },
  }).body;
  expect(dashhtml).toContain("Feishu alert body");
  expect(dashhtml).not.toContain("<workshop-");
  expect(dashhtml).not.toContain("&lt;workshop-");
});

it("mounts global Loupe inspector in Header and removes all legacy local Feedback triggers across views", async () => {
  const data = fixture();
  const group = data.groups[0];
  const agent = data.agents.find((row) => row.group_id === group.id && row.active_lease)!;
  const notices: string[] = [];
  const store = new Store(data, undefined, undefined, (msg) => notices.push(msg));
  const detail = view(data, group);
  const task = detail.tasks[0];

  const headerhtml = render(Header, {
    props: {
      status: "Live",
      busy: false,
      surface: "dashboard",
      navigate: vi.fn(),
      refresh: vi.fn(),
      inspectctx: { surface: "dashboard", route: "#/dashboard" },
      feedbacktargets: [
        { id: "forge", label: "@forge", badge: "platform", icon: "anvil", default: true },
        { id: "atlas", label: "@atlas", badge: "infra", icon: "server" },
      ],
    },
  }).body;
  expect(headerhtml).toContain('data-ws-loupe="trigger"');
  expect(headerhtml).toContain('aria-label="Inspect UI element"');

  const views = [
    render(Agentchat, {
      props: {
        store,
        detail,
        data,
        agent,
        inspect: vi.fn(),
        back: vi.fn(),
      },
    }).body,
    render(Groupchat, {
      props: { store, detail, inspect: vi.fn(), add: vi.fn() },
    }).body,
    render(Groupdash, {
      props: {
        store,
        detail,
        data,
        inspect: vi.fn(),
        openagent: vi.fn(),
        add: vi.fn(),
      },
    }).body,
  ];
  for (const html of views) {
    expect(html).not.toContain('aria-label="Feedback:');
    expect(html).not.toContain('aria-haspopup="dialog"');
  }
  const viewfiles = [
    "../src/dock/Interactpane.svelte",
    "../src/views/Agentchat.svelte",
    "../src/views/Groupchat.svelte",
    "../src/views/Groupdash.svelte",
  ];
  for (const file of viewfiles) {
    const src = source(file);
    expect(src, file).not.toContain("<Feedback");
    expect(src, file).not.toContain("Feedbackanchor");
  }
  const item = {
    id: "01a29999-1111-7000-8000-000000000001",
    source_group_id: group.id,
    task_id: task.id,
    title: "Confirm",
    facts: [],
    note: null,
    priority: "normal" as const,
    route: "direct" as const,
    target: "operator" as const,
    status: "pending" as const,
    on_timeout: "hold" as const,
    ttl_secs: 3600,
    expires_at: "2026-12-31T00:00:00Z",
    schema: { type: "object" as const, properties: {} },
    created_at: "2026-12-20T00:00:00Z",
    updated_at: "2026-12-20T00:00:00Z",
  };
  const interacthtml = render(Interactpane, {
    props: { store, items: [item], groups: data.groups, tasks: detail.tasks, now: Date.parse("2026-12-20T00:00:00Z") },
  }).body;
  expect(interacthtml).not.toContain('aria-haspopup="dialog"');
  expect(interacthtml).not.toContain("01a29999");
  const anchor = {
    scope: "element" as const,
    group_id: null,
    group_title: "Global Workbench",
    route: "#/dashboard",
    selector: "header > nav",
    component: "header › nav",
  };
  expect(await store.sendFeedback(anchor, "Looks crisp")).toBe(true);
  expect(await store.sendFeedback(anchor, "Route to Lin", detail.agents[1].id)).toBe(true);
  expect(notices).toEqual(["已投递 @forge", "已投递 @Lin"]);
});
