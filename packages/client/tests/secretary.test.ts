import { afterEach, expect, it, vi } from "vitest";
import {
  applyEvent,
  empty,
  WorkshopClient,
  type Feedbackanchor,
  type Group,
  type Groupinspection,
  type Radargroup,
  type Radarseat,
} from "@/index";

afterEach(() => vi.unstubAllGlobals());
const base = "https://workshop.perish";
const client = new WorkshopClient(base + "/");
const id = "a/b";
const at = "2026-12-17T08:00:00Z";

it("serializes Secretary routes and unwraps responses", async () => {
  const secretary = { group_id: id, alert_on_decide: true };
  const radar = { secretary_group_id: id, groups: [], decisions: [], dispatches: [], alarms: [] };
  const dispatch = {
    id: "d",
    target_group_id: id,
    summary: "Ship",
    body: "Ship now",
    trigger: "immediate",
    deliver_after: null,
    auto_deliver: false,
    wake_target: true,
    status: "queued",
    note: null,
    delivered_post_id: null,
    created_at: at,
    updated_at: at,
    delivered_at: null,
  };
  const alarm = {
    id: "w",
    group_id: id,
    wake_at: at,
    note: "Review",
    status: "pending",
    created_at: at,
    fired_at: null,
  };
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockResolvedValueOnce(Response.json({ secretary }))
      .mockResolvedValueOnce(Response.json({ secretary }))
      .mockResolvedValueOnce(Response.json(radar))
      .mockResolvedValueOnce(Response.json({ dispatches: [dispatch] }))
      .mockResolvedValueOnce(Response.json({ dispatch }))
      .mockResolvedValueOnce(Response.json({ dispatch }))
      .mockResolvedValueOnce(Response.json({ alarms: [alarm] }))
      .mockResolvedValueOnce(Response.json({ alarm }))
      .mockResolvedValueOnce(Response.json({ alarm })),
  );
  await expect(client.getSecretaryConfig()).resolves.toEqual(secretary);
  await expect(client.patchSecretaryConfig(secretary)).resolves.toEqual(secretary);
  await expect(client.getSecretaryRadar()).resolves.toEqual(radar);
  await expect(client.listDispatches({ status: "queued", target_group_id: id, limit: 3 })).resolves.toEqual([dispatch]);
  await expect(client.createDispatch({ target_group_id: id, summary: "Ship", body: "Ship now" })).resolves.toEqual(
    dispatch,
  );
  await expect(client.patchDispatch(dispatch.id, { action: "deliver" })).resolves.toEqual(dispatch);
  await expect(client.listWakes(id, "pending")).resolves.toEqual([alarm]);
  await expect(client.createWake(id, { note: "Review" })).resolves.toEqual(alarm);
  await expect(client.cancelWake(id, alarm.id)).resolves.toEqual(alarm);
  const calls = vi.mocked(fetch).mock.calls.map(([url]) => url);
  expect(calls).toEqual([
    base + "/api/v1/settings/secretary",
    base + "/api/v1/settings/secretary",
    base + "/api/v1/secretary/radar",
    base + "/api/v1/secretary/dispatches?status=queued&target_group_id=a%2Fb&limit=3",
    base + "/api/v1/secretary/dispatches",
    base + "/api/v1/secretary/dispatches/d",
    base + "/api/v1/groups/a%2Fb/wakes?status=pending",
    base + "/api/v1/groups/a%2Fb/wakes",
    base + "/api/v1/groups/a%2Fb/wakes/w",
  ]);
});

it("preserves Radargroup active_seats metadata and Group last_human_at timestamps", async () => {
  const seat: Radarseat = {
    id: "ada",
    name: "Ada",
    harness: "antigravity",
    model: "gemini-4-neon-high",
    turn_state: "streaming",
  };
  const radargroup: Radargroup = {
    id: "grp-1",
    title: "Release",
    goal: "Ship P-41",
    scope: "apps/web and packages/client",
    bylaws_rev: 2,
    status: "active",
    leader_agent_id: "ada",
    leader_turn_state: "streaming",
    busy: true,
    has_open_work: true,
    last_activity_at: at,
    last_human_at: at,
    active_agents: 1,
    active_children: 0,
    queued_dispatches: 0,
    pending_decisions: 0,
    operator_mentions: 0,
    error_agents: 0,
    in_sync_leases: 1,
    stale_leases: 0,
    active_seats: [seat],
  };
  const group: Group = {
    id: "grp-1",
    title: "Release",
    goal: "Ship P-41",
    scope: "apps/web and packages/client",
    bylaws_rev: 2,
    leader_agent_id: "ada",
    status: "active",
    last_human_at: at,
    created_at: at,
    updated_at: at,
  };
  const radar = {
    secretary_group_id: id,
    groups: [radargroup],
    decisions: [],
    dispatches: [],
    alarms: [],
  };
  const detailres = {
    group,
    agents: [],
    leases: [],
    materials: [],
    tasks: [],
    posts: [],
    cursors: [],
    turns: [],
  };
  vi.stubGlobal(
    "fetch",
    vi.fn().mockResolvedValueOnce(Response.json(radar)).mockResolvedValueOnce(Response.json(detailres)),
  );
  const fetched = await client.getSecretaryRadar();
  expect(fetched.groups[0].active_seats).toEqual([seat]);
  expect(fetched.groups[0].scope).toBe("apps/web and packages/client");
  expect(fetched.groups[0].bylaws_rev).toBe(2);
  expect(fetched.groups[0].in_sync_leases).toBe(1);
  expect(fetched.groups[0].stale_leases).toBe(0);

  const detail = await client.getGroup("grp-1");
  expect(detail.group.last_human_at).toBe(at);

  const next = applyEvent(empty(), {
    seq: 1,
    group_id: group.id,
    at,
    payload: { type: "group_changed", data: group },
  });
  expect(next.groups[0].last_human_at).toBe(at);
});

it("serializes group labels filters, label patches, and secretary inspection endpoints", async () => {
  const labeled: Group = {
    id: "grp-res",
    title: "Infra",
    goal: "Keep infra healthy",
    leader_agent_id: "ada",
    status: "active",
    labels: ["inspect:auto", "resident"],
    created_at: at,
    updated_at: at,
  };
  const inspection: Groupinspection = {
    id: "insp-1",
    group_id: "grp-res",
    trigger: "manual",
    status: "running",
    inspector_agent_id: "inspector-1",
    material_id: null,
    summary: "Checking blindspots",
    started_at: at,
    ended_at: null,
  };
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockResolvedValueOnce(Response.json({ groups: [labeled] }))
      .mockResolvedValueOnce(Response.json({ group: labeled }))
      .mockResolvedValueOnce(Response.json({ inspections: [inspection] }))
      .mockResolvedValueOnce(Response.json({ inspection })),
  );
  await expect(client.listGroups("active", undefined, "resident")).resolves.toEqual({ groups: [labeled] });
  await expect(
    client.updateGroup("grp-res", { add_labels: ["resident"], remove_labels: ["ephemeral"] }),
  ).resolves.toEqual({ group: labeled });
  await expect(client.listInspections({ group_id: "grp-res", limit: 15 })).resolves.toEqual({
    inspections: [inspection],
  });
  await expect(client.triggerInspect({ group_id: "grp-res", force: true })).resolves.toEqual({ inspection });
  const calls = vi.mocked(fetch).mock.calls;
  expect(calls.map(([url]) => url)).toEqual([
    base + "/api/v1/groups?status=active&label=resident",
    base + "/api/v1/groups/grp-res",
    base + "/api/v1/secretary/inspections?group_id=grp-res&limit=15",
    base + "/api/v1/secretary/inspect",
  ]);
  expect(JSON.parse(String(calls[1][1]?.body))).toEqual({ add_labels: ["resident"], remove_labels: ["ephemeral"] });
  expect(JSON.parse(String(calls[3][1]?.body))).toEqual({ group_id: "grp-res", force: true });
});

it("posts structured element and global feedback anchors to secretary feedback endpoint", async () => {
  const anchor: Feedbackanchor = {
    scope: "element",
    group_id: null,
    group_title: "Global Workbench",
    excerpt: "Channels",
    route: "#/channels",
    selector: 'header > nav > button[aria-label="Channels"]',
    component: "header › nav › Channels",
    html: '<button aria-label="Channels">Channels</button>',
    bounds: "88x28 @ (320,12)",
    styles: "display:inline-flex; position:relative",
  };
  const reply = {
    task: { id: "tsk-1" },
    agent_id: "agt-forge",
    agent_name: "forge",
    secretary_group_id: "grp-sec",
  };
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockResolvedValueOnce(Response.json(reply))
      .mockResolvedValueOnce(Response.json({ ...reply, agent_id: "agt-atlas", agent_name: "atlas" })),
  );
  await expect(client.sendFeedback({ anchor, comment: "Tighten nav padding" })).resolves.toEqual(reply);
  await expect(
    client.sendFeedback({ anchor, comment: "Check KPI", target_agent_id: "agt-atlas" }),
  ).resolves.toMatchObject({ agent_id: "agt-atlas", agent_name: "atlas" });
  const [url, init] = vi.mocked(fetch).mock.calls[0];
  expect(url).toBe(base + "/api/v1/secretary/feedback");
  expect(init?.method).toBe("POST");
  expect(JSON.parse(String(init?.body))).toEqual({ anchor, comment: "Tighten nav padding" });
  expect(JSON.parse(String(vi.mocked(fetch).mock.calls[1][1]?.body))).toEqual({
    anchor,
    comment: "Check KPI",
    target_agent_id: "agt-atlas",
  });
});
